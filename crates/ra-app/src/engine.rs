use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ra_core::{
    build_pulse_with_analysis, evaluate_app_series, format_unix_utc, group_processes_detailed,
    AccessLevel, AppBaseline, AppHistory, AppSettings, AppTrend, GroupedAppSnapshot, HistoryPoint,
    HistoryRange, LeakAlert, LeakSample, PlatformError, ProcessSource, Pulse, RuleError, RuleSet,
    Sensitivity, SnoozeMode, SnoozedApp, StartupEntry, StartupImpact, SuppressionContext,
    SystemHistory, SystemHistoryPoint, SystemSnapshot,
};
use ra_platform::{
    is_quiet_or_fullscreen, PowerSessionHandle, PowerSessionMonitor, WindowsProcessSource,
};
use ra_store::{SnapshotBatch, Store, StoreError};
use thiserror::Error;

pub const DEFAULT_TOP_LIMIT: usize = 50;
pub const MAX_TOP_LIMIT: usize = 500;
const SAMPLE_INTERVAL: Duration = Duration::from_secs(10);
const FLUSH_EVERY_TICKS: u32 = 6;
const MAX_PENDING_BATCHES: usize = 12;
const RETENTION_INTERVAL_SECS: i64 = 86_400;
const BASELINE_MIN_SPAN_SECS: i64 = 3_600;
const MAX_FG_TRACKED_APPS: usize = 2048;
const MAX_SPARKLINE_POINTS: usize = 12;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("sampler initialization failed: {0}")]
    Platform(#[from] PlatformError),
    #[error("storage initialization failed: {0}")]
    Store(#[from] StoreError),
    #[error("rules initialization failed: {0}")]
    Rules(#[from] RuleError),
    #[error("background thread startup failed: {0}")]
    Thread(String),
}

struct LatestSnapshotState {
    last_snapshot: SystemSnapshot,
    pulse: Pulse,
    high_water_commit: u64,
    pending_batches: VecDeque<SnapshotBatch>,
    trends: HashMap<String, AppTrend>,
    active_alerts: Vec<LeakAlert>,
    has_baseline: bool,
}

type ForegroundHistory = HashMap<String, VecDeque<(i64, bool)>>;
type SparklineHistory = HashMap<String, VecDeque<u64>>;

fn record_sparkline_observations(sparklines: &mut SparklineHistory, batch: &SnapshotBatch) {
    for item in &batch.apps {
        let queue = sparklines.entry(item.group.key.clone()).or_default();
        if queue.len() >= MAX_SPARKLINE_POINTS {
            queue.pop_front();
        }
        queue.push_back(item.group.commit_bytes);
    }

    if sparklines.len() > MAX_FG_TRACKED_APPS {
        let current_keys: HashSet<&str> = batch
            .apps
            .iter()
            .map(|item| item.group.key.as_str())
            .collect();
        sparklines.retain(|key, _| current_keys.contains(key.as_str()));
    }
}

fn attach_derived_metrics(
    pulse: &mut Pulse,
    sparklines: &SparklineHistory,
    baselines_1h: &HashMap<String, u64>,
) {
    for group in &mut pulse.top {
        if let Some(points) = sparklines.get(&group.key) {
            group.sparkline = points.iter().copied().collect();
        }
        if group.access == AccessLevel::Full {
            group.delta_1h_bytes = baselines_1h.get(&group.key).map(|&base| {
                let current = i64::try_from(group.commit_bytes).unwrap_or(i64::MAX);
                let prev = i64::try_from(base).unwrap_or(i64::MAX);
                current.saturating_sub(prev)
            });
        } else {
            group.delta_1h_bytes = None;
        }
    }
}

fn load_baselines_1h(store: &Store, now_unix_s: i64) -> HashMap<String, u64> {
    store
        .get_app_commit_baselines_1h(
            now_unix_s.saturating_sub(3_600),
            now_unix_s.saturating_sub(600),
        )
        .unwrap_or_default()
}

fn seed_sparklines_from_store(
    store: &Store,
    now_unix_s: i64,
    batch: &SnapshotBatch,
) -> SparklineHistory {
    let since_unix_s = now_unix_s.saturating_sub(3_600);
    let mut map = SparklineHistory::new();
    for item in &batch.apps {
        let mut queue = VecDeque::with_capacity(MAX_SPARKLINE_POINTS);
        if let Ok(points) = store.get_app_history(&item.group.key, since_unix_s, now_unix_s) {
            let start = points.len().saturating_sub(MAX_SPARKLINE_POINTS);
            for pt in &points[start..] {
                queue.push_back(pt.commit_bytes);
            }
        }
        if queue.is_empty() {
            queue.push_back(item.group.commit_bytes);
        }
        map.insert(item.group.key.clone(), queue);
    }
    map
}

pub trait EventSink: Send + Sync {
    fn emit_pulse(&self, pulse: &Pulse);
    fn emit_alert(&self, alert: &LeakAlert);
    fn emit_paused(&self, paused: bool);
}

#[cfg(test)]
pub struct NoopEventSink;

#[cfg(test)]
impl EventSink for NoopEventSink {
    fn emit_pulse(&self, _pulse: &Pulse) {}
    fn emit_alert(&self, _alert: &LeakAlert) {}
    fn emit_paused(&self, _paused: bool) {}
}

#[derive(Default)]
struct PauseState {
    paused: bool,
    until: Option<Instant>,
}

impl PauseState {
    fn check_paused(&mut self) -> (bool, bool) {
        if !self.paused {
            return (false, false);
        }
        if let Some(deadline) = self.until {
            if Instant::now() >= deadline {
                self.paused = false;
                self.until = None;
                return (false, true);
            }
        }
        (true, false)
    }
}

pub struct Engine {
    latest: Arc<RwLock<LatestSnapshotState>>,
    reader_store: Mutex<Store>,
    writer_gate: Arc<Mutex<()>>,
    wipe_epoch: Arc<AtomicU64>,
    shutdown: Arc<(Mutex<bool>, Condvar)>,
    pause_state: Arc<Mutex<PauseState>>,
    settings_state: Arc<RwLock<AppSettings>>,
    base_rules: Arc<RuleSet>,
    fg_history: Arc<Mutex<ForegroundHistory>>,
    sparklines: Arc<Mutex<SparklineHistory>>,
    baselines_1h: Arc<Mutex<HashMap<String, u64>>>,
    _power_monitor: Option<PowerSessionMonitor>,
    sampler_thread: Mutex<Option<JoinHandle<()>>>,
}

pub fn resolve_db_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Tidemark").join("data.db")
}

fn load_rules_for_db(db_path: &Path) -> Result<RuleSet, RuleError> {
    if let Some(rules_path) = db_path.parent().map(|parent| parent.join("rules.json")) {
        if rules_path.exists() {
            if let Ok(loaded) = RuleSet::load_from_path(&rules_path) {
                return Ok(loaded);
            }
        }
    }
    RuleSet::default_embedded()
}

fn snapshot_to_batch(snapshot: &SystemSnapshot) -> SnapshotBatch {
    let detailed: Vec<GroupedAppSnapshot> = group_processes_detailed(&snapshot.processes);
    SnapshotBatch {
        ts_unix_s: snapshot.ts_unix_s,
        system: snapshot.system,
        apps: detailed,
    }
}

fn record_foreground_observations(
    fg_history: &mut ForegroundHistory,
    batch: &SnapshotBatch,
    cutoff_unix_s: i64,
) {
    for item in &batch.apps {
        let queue = fg_history.entry(item.group.key.clone()).or_default();
        queue.push_back((batch.ts_unix_s, item.group.is_foreground));
    }

    fg_history.retain(|_, queue| {
        while let Some((ts, _)) = queue.front() {
            if *ts < cutoff_unix_s {
                queue.pop_front();
            } else {
                break;
            }
        }
        !queue.is_empty()
    });

    if fg_history.len() > MAX_FG_TRACKED_APPS {
        let current_keys: HashSet<&str> = batch
            .apps
            .iter()
            .map(|item| item.group.key.as_str())
            .collect();
        fg_history.retain(|key, _| current_keys.contains(key.as_str()));
    }
}

fn evaluate_and_persist_rules(
    now_unix_s: i64,
    current_apps: &[GroupedAppSnapshot],
    fg_history: &ForegroundHistory,
    writer_store: &mut Store,
    rules: &RuleSet,
) -> (HashMap<String, AppTrend>, Vec<LeakAlert>, bool) {
    let window_secs = i64::from(rules.default_rule.window_minutes).saturating_mul(60);
    let lookback_since = now_unix_s.saturating_sub(window_secs.saturating_mul(2));
    let mut trends = HashMap::new();
    let mut fresh_alerts: HashMap<String, LeakAlert> = HashMap::new();

    let has_baseline = writer_store
        .earliest_system_sample_ts()
        .ok()
        .flatten()
        .map(|first_ts| now_unix_s.saturating_sub(first_ts) >= BASELINE_MIN_SPAN_SECS)
        .unwrap_or(false);

    let mut alerts_last_24h = writer_store
        .count_alerts_since(now_unix_s.saturating_sub(86_400))
        .unwrap_or(0);

    for item in current_apps {
        if item.group.protected {
            trends.insert(item.group.key.clone(), AppTrend::Steady);
            continue;
        }

        let Ok(history) = writer_store.get_app_history(&item.group.key, lookback_since, now_unix_s)
        else {
            continue;
        };
        if history.is_empty() {
            continue;
        }

        let fg_lookup: HashMap<i64, bool> = fg_history
            .get(&item.group.key)
            .map(|entries| entries.iter().copied().collect())
            .unwrap_or_default();

        let samples: Vec<LeakSample> = history
            .into_iter()
            .map(|pt| LeakSample {
                ts_unix_s: pt.ts_unix_s,
                commit_bytes: pt.commit_bytes,
                private_ws_bytes: pt.private_ws_bytes,
                is_foreground: fg_lookup.get(&pt.ts_unix_s).copied().unwrap_or(false),
            })
            .collect();

        let snooze_row = writer_store
            .get_snooze_for_app(&item.group.key)
            .ok()
            .flatten();
        let (snooze_until, ignored) = match snooze_row {
            Some((_, SnoozeMode::Ignored)) => (None, true),
            Some((until, SnoozeMode::Snoozed)) => (Some(until), false),
            None => (None, false),
        };
        let last_alert_ts = writer_store
            .last_alert_time_for_app(&item.group.key)
            .ok()
            .flatten();

        let suppression = SuppressionContext {
            now_unix_s,
            snooze_until,
            ignored,
            last_alert_ts,
            alerts_last_24h,
        };

        let eval = evaluate_app_series(
            &item.group.key,
            &item.group.name,
            &samples,
            rules,
            Some(&suppression),
        );
        trends.insert(item.group.key.clone(), eval.trend);

        if let Some(alert) = eval.alert {
            if writer_store
                .upsert_alert(&alert, now_unix_s, "active")
                .is_ok()
            {
                alerts_last_24h = alerts_last_24h.saturating_add(1);
                fresh_alerts.insert(alert.id.clone(), alert);
            }
        }
    }

    let running_keys: HashSet<&str> = current_apps
        .iter()
        .map(|item| item.group.key.as_str())
        .collect();
    if let Ok(existing_active) = writer_store.list_active_alerts() {
        for prev in existing_active {
            let still_running = running_keys.contains(prev.app_key.as_str());
            let recovered = trends
                .get(&prev.app_key)
                .is_some_and(|trend| matches!(trend, AppTrend::Steady | AppTrend::Falling));
            if !still_running || recovered {
                let _ = writer_store.resolve_alerts_for_app(&prev.app_key, now_unix_s);
            }
        }
    }

    let mut active_alerts = writer_store.list_active_alerts().unwrap_or_default();
    for alert in &mut active_alerts {
        if let Some(fresh) = fresh_alerts.get(&alert.id) {
            *alert = fresh.clone();
        }
    }

    (trends, active_alerts, has_baseline)
}

fn flush_pending_batches(
    latest: &Arc<RwLock<LatestSnapshotState>>,
    writer_store: &mut Store,
) -> Result<(), String> {
    let batches: Vec<SnapshotBatch> = {
        let guard = latest
            .read()
            .map_err(|_| "latest snapshot lock poisoned".to_string())?;
        guard.pending_batches.iter().cloned().collect()
    };

    if batches.is_empty() {
        return Ok(());
    }

    let last_flushed_ts = batches
        .last()
        .map(|batch| batch.ts_unix_s)
        .unwrap_or(i64::MIN);

    writer_store
        .record_batches(&batches)
        .map_err(|err| err.to_string())?;

    let mut guard = latest
        .write()
        .map_err(|_| "latest snapshot lock poisoned".to_string())?;
    while let Some(front) = guard.pending_batches.front() {
        if front.ts_unix_s <= last_flushed_ts {
            guard.pending_batches.pop_front();
        } else {
            break;
        }
    }

    Ok(())
}

fn rules_for_sensitivity(base: &RuleSet, sensitivity: Sensitivity) -> RuleSet {
    let mut scaled = base.clone();
    let factor = match sensitivity {
        Sensitivity::Calm => 1.5_f64,
        Sensitivity::Balanced => 1.0_f64,
        Sensitivity::Sensitive => 0.7_f64,
    };
    if (factor - 1.0).abs() > f64::EPSILON {
        scaled.default_rule.min_slope_bytes_per_hour =
            ((scaled.default_rule.min_slope_bytes_per_hour as f64) * factor).round() as u64;
        scaled.default_rule.min_growth_bytes =
            ((scaled.default_rule.min_growth_bytes as f64) * factor).round() as u64;
        for profile in &mut scaled.profiles {
            if let Some(value) = profile.min_slope_bytes_per_hour {
                profile.min_slope_bytes_per_hour = Some(((value as f64) * factor).round() as u64);
            }
            if let Some(value) = profile.min_growth_bytes {
                profile.min_growth_bytes = Some(((value as f64) * factor).round() as u64);
            }
        }
    }
    scaled
}

impl Engine {
    pub fn start_with_sink(db_path: &Path, sink: Arc<dyn EventSink>) -> Result<Self, EngineError> {
        let source = WindowsProcessSource::new()?;
        let power_monitor = PowerSessionMonitor::start().ok();
        let power_handle = power_monitor.as_ref().map(PowerSessionMonitor::handle);
        Self::start_with_source_sink_and_power(
            source,
            db_path,
            SAMPLE_INTERVAL,
            FLUSH_EVERY_TICKS,
            sink,
            power_monitor,
            power_handle,
        )
    }

    #[cfg(test)]
    pub fn start_with_source<S: ProcessSource + Send + 'static>(
        source: S,
        db_path: &Path,
        sample_interval: Duration,
        flush_every_ticks: u32,
    ) -> Result<Self, EngineError> {
        Self::start_with_source_and_sink(
            source,
            db_path,
            sample_interval,
            flush_every_ticks,
            Arc::new(NoopEventSink),
        )
    }

    #[cfg(test)]
    pub fn start_with_source_and_sink<S: ProcessSource + Send + 'static>(
        source: S,
        db_path: &Path,
        sample_interval: Duration,
        flush_every_ticks: u32,
        sink: Arc<dyn EventSink>,
    ) -> Result<Self, EngineError> {
        Self::start_with_source_sink_and_power(
            source,
            db_path,
            sample_interval,
            flush_every_ticks,
            sink,
            None,
            None,
        )
    }

    fn start_with_source_sink_and_power<S: ProcessSource + Send + 'static>(
        mut source: S,
        db_path: &Path,
        sample_interval: Duration,
        flush_every_ticks: u32,
        sink: Arc<dyn EventSink>,
        power_monitor: Option<PowerSessionMonitor>,
        power_handle: Option<PowerSessionHandle>,
    ) -> Result<Self, EngineError> {
        let base_rules = Arc::new(load_rules_for_db(db_path)?);
        let mut writer_store = Store::open(db_path)?;
        let reader_store = Store::open(db_path)?;
        let initial_settings = writer_store.get_settings()?;
        let effective_rules = rules_for_sensitivity(&base_rules, initial_settings.sensitivity);
        let db_high_water = writer_store.latest_high_water_commit(0)?;

        let initial_snapshot = source.sample()?;
        let initial_batch = snapshot_to_batch(&initial_snapshot);

        writer_store.record_batches(std::slice::from_ref(&initial_batch))?;
        let _ = writer_store
            .apply_retention(initial_snapshot.ts_unix_s, initial_settings.retention_days)?;

        let mut initial_fg_history = ForegroundHistory::new();
        let cutoff = initial_snapshot.ts_unix_s.saturating_sub(
            i64::from(effective_rules.default_rule.window_minutes)
                .saturating_mul(60)
                .saturating_mul(2),
        );
        record_foreground_observations(&mut initial_fg_history, &initial_batch, cutoff);
        let initial_sparklines =
            seed_sparklines_from_store(&writer_store, initial_snapshot.ts_unix_s, &initial_batch);
        let initial_baselines_1h = load_baselines_1h(&writer_store, initial_snapshot.ts_unix_s);

        let (trends, active_alerts, has_baseline) = evaluate_and_persist_rules(
            initial_snapshot.ts_unix_s,
            &initial_batch.apps,
            &initial_fg_history,
            &mut writer_store,
            &effective_rules,
        );
        let known_alert_ids: HashSet<String> =
            active_alerts.iter().map(|alert| alert.id.clone()).collect();

        let (mut initial_pulse, high_water_commit) = build_pulse_with_analysis(
            &initial_snapshot,
            db_high_water,
            MAX_TOP_LIMIT,
            &trends,
            &active_alerts,
            has_baseline,
        );
        attach_derived_metrics(
            &mut initial_pulse,
            &initial_sparklines,
            &initial_baselines_1h,
        );

        let latest = Arc::new(RwLock::new(LatestSnapshotState {
            last_snapshot: initial_snapshot.clone(),
            pulse: initial_pulse,
            high_water_commit,
            pending_batches: VecDeque::new(),
            trends,
            active_alerts,
            has_baseline,
        }));

        let writer_gate = Arc::new(Mutex::new(()));
        let wipe_epoch = Arc::new(AtomicU64::new(0));
        let shutdown = Arc::new((Mutex::new(false), Condvar::new()));
        let pause_state = Arc::new(Mutex::new(PauseState::default()));
        let settings_state = Arc::new(RwLock::new(initial_settings));
        let fg_history = Arc::new(Mutex::new(initial_fg_history));
        let sparklines = Arc::new(Mutex::new(initial_sparklines));
        let baselines_1h = Arc::new(Mutex::new(initial_baselines_1h));

        let thread_latest = Arc::clone(&latest);
        let thread_gate = Arc::clone(&writer_gate);
        let thread_wipe_epoch = Arc::clone(&wipe_epoch);
        let thread_shutdown = Arc::clone(&shutdown);
        let thread_pause = Arc::clone(&pause_state);
        let thread_settings = Arc::clone(&settings_state);
        let thread_rules = Arc::clone(&base_rules);
        let thread_fg_history = Arc::clone(&fg_history);
        let thread_sparklines = Arc::clone(&sparklines);
        let thread_baselines_1h = Arc::clone(&baselines_1h);
        let initial_ts = initial_snapshot.ts_unix_s;
        let flush_threshold = flush_every_ticks.max(1);

        let handle = thread::Builder::new()
            .name("tidemark-sampler".to_string())
            .spawn(move || {
                Self::run_sampler_loop(
                    source,
                    writer_store,
                    thread_rules,
                    thread_fg_history,
                    thread_sparklines,
                    thread_baselines_1h,
                    thread_latest,
                    thread_gate,
                    thread_wipe_epoch,
                    thread_shutdown,
                    thread_pause,
                    thread_settings,
                    sink,
                    power_handle,
                    known_alert_ids,
                    sample_interval,
                    flush_threshold,
                    initial_ts,
                );
            })
            .map_err(|err| EngineError::Thread(err.to_string()))?;

        Ok(Self {
            latest,
            reader_store: Mutex::new(reader_store),
            writer_gate,
            wipe_epoch,
            shutdown,
            pause_state,
            settings_state,
            base_rules,
            fg_history,
            sparklines,
            baselines_1h,
            _power_monitor: power_monitor,
            sampler_thread: Mutex::new(Some(handle)),
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn run_sampler_loop<S: ProcessSource>(
        mut source: S,
        mut writer_store: Store,
        base_rules: Arc<RuleSet>,
        fg_history: Arc<Mutex<ForegroundHistory>>,
        sparklines: Arc<Mutex<SparklineHistory>>,
        baselines_1h: Arc<Mutex<HashMap<String, u64>>>,
        latest: Arc<RwLock<LatestSnapshotState>>,
        writer_gate: Arc<Mutex<()>>,
        wipe_epoch: Arc<AtomicU64>,
        shutdown: Arc<(Mutex<bool>, Condvar)>,
        pause_state: Arc<Mutex<PauseState>>,
        settings_state: Arc<RwLock<AppSettings>>,
        sink: Arc<dyn EventSink>,
        power_handle: Option<PowerSessionHandle>,
        mut known_alert_ids: HashSet<String>,
        sample_interval: Duration,
        flush_every_ticks: u32,
        mut last_retention_ts: i64,
    ) {
        let (lock, cvar) = &*shutdown;
        let mut tick_count: u32 = 0;
        let mut seen_wipe_epoch = wipe_epoch.load(Ordering::Acquire);

        loop {
            let stop_requested = match lock.lock() {
                Ok(guard) => {
                    if *guard {
                        true
                    } else {
                        match cvar.wait_timeout(guard, sample_interval) {
                            Ok((after_guard, _)) => *after_guard,
                            Err(_) => true,
                        }
                    }
                }
                Err(_) => true,
            };

            if stop_requested {
                break;
            }

            let (paused, just_expired) = pause_state
                .lock()
                .map(|mut state| state.check_paused())
                .unwrap_or((false, false));
            if just_expired {
                sink.emit_paused(false);
            }
            if paused {
                continue;
            }

            if let Some(ref power) = power_handle {
                if power.is_suspended_or_locked() {
                    continue;
                }
            }

            let pre_sample_epoch = wipe_epoch.load(Ordering::Acquire);
            if pre_sample_epoch != seen_wipe_epoch {
                if let Ok(mut fg) = fg_history.lock() {
                    fg.clear();
                }
                if let Ok(mut sp) = sparklines.lock() {
                    sp.clear();
                }
                if let Ok(mut b1h) = baselines_1h.lock() {
                    b1h.clear();
                }
                known_alert_ids.clear();
                tick_count = 0;
                seen_wipe_epoch = pre_sample_epoch;
            }

            let Ok(snapshot) = source.sample() else {
                continue;
            };

            if let Some(ref power) = power_handle {
                if power.consume_warmup_drop() {
                    continue;
                }
            }

            let Ok(_gate) = writer_gate.lock() else {
                break;
            };
            let post_gate_epoch = wipe_epoch.load(Ordering::Acquire);
            if post_gate_epoch != seen_wipe_epoch {
                if let Ok(mut fg) = fg_history.lock() {
                    fg.clear();
                }
                if let Ok(mut sp) = sparklines.lock() {
                    sp.clear();
                }
                if let Ok(mut b1h) = baselines_1h.lock() {
                    b1h.clear();
                }
                known_alert_ids.clear();
                tick_count = 0;
                seen_wipe_epoch = post_gate_epoch;
                continue;
            }

            let settings = settings_state
                .read()
                .map(|guard| guard.clone())
                .unwrap_or_default();
            let rules = rules_for_sensitivity(&base_rules, settings.sensitivity);
            let lookback_secs = i64::from(rules.default_rule.window_minutes)
                .saturating_mul(60)
                .saturating_mul(2);

            let batch = snapshot_to_batch(&snapshot);
            if let Ok(mut fg) = fg_history.lock() {
                record_foreground_observations(
                    &mut fg,
                    &batch,
                    snapshot.ts_unix_s.saturating_sub(lookback_secs),
                );
            }
            if let Ok(mut sp) = sparklines.lock() {
                record_sparkline_observations(&mut sp, &batch);
            }
            let current_apps = batch.apps.clone();

            let mut emitted_pulse = None;
            if let Ok(mut guard) = latest.write() {
                let (mut pulse, next_hw) = build_pulse_with_analysis(
                    &snapshot,
                    guard.high_water_commit,
                    MAX_TOP_LIMIT,
                    &guard.trends,
                    &guard.active_alerts,
                    guard.has_baseline,
                );
                if let (Ok(sp), Ok(b1h)) = (sparklines.lock(), baselines_1h.lock()) {
                    attach_derived_metrics(&mut pulse, &sp, &b1h);
                }
                guard.last_snapshot = snapshot.clone();
                guard.pulse = pulse.clone();
                guard.high_water_commit = next_hw;
                if guard.pending_batches.len() >= MAX_PENDING_BATCHES {
                    guard.pending_batches.pop_front();
                }
                guard.pending_batches.push_back(batch);
                emitted_pulse = Some(pulse);
            }

            let mut newly_raised_alerts = Vec::new();
            tick_count = tick_count.saturating_add(1);
            if tick_count >= flush_every_ticks {
                if flush_pending_batches(&latest, &mut writer_store).is_ok() {
                    tick_count = 0;

                    let fresh_b1h = load_baselines_1h(&writer_store, snapshot.ts_unix_s);
                    if let Ok(mut b1h) = baselines_1h.lock() {
                        *b1h = fresh_b1h;
                    }

                    let (trends, active_alerts, has_baseline) = {
                        let fg_snapshot = fg_history
                            .lock()
                            .map(|guard| guard.clone())
                            .unwrap_or_default();
                        evaluate_and_persist_rules(
                            snapshot.ts_unix_s,
                            &current_apps,
                            &fg_snapshot,
                            &mut writer_store,
                            &rules,
                        )
                    };

                    for alert in &active_alerts {
                        if !known_alert_ids.contains(&alert.id) {
                            newly_raised_alerts.push(alert.clone());
                        }
                    }
                    known_alert_ids = active_alerts.iter().map(|alert| alert.id.clone()).collect();

                    if let Ok(mut guard) = latest.write() {
                        let (mut pulse, next_hw) = build_pulse_with_analysis(
                            &guard.last_snapshot,
                            guard.high_water_commit,
                            MAX_TOP_LIMIT,
                            &trends,
                            &active_alerts,
                            has_baseline,
                        );
                        if let (Ok(sp), Ok(b1h)) = (sparklines.lock(), baselines_1h.lock()) {
                            attach_derived_metrics(&mut pulse, &sp, &b1h);
                        }
                        guard.trends = trends;
                        guard.active_alerts = active_alerts;
                        guard.has_baseline = has_baseline;
                        guard.pulse = pulse.clone();
                        guard.high_water_commit = next_hw;
                        emitted_pulse = Some(pulse);
                    }
                }
                if snapshot.ts_unix_s.saturating_sub(last_retention_ts) >= RETENTION_INTERVAL_SECS
                    && writer_store
                        .apply_retention(snapshot.ts_unix_s, settings.retention_days)
                        .is_ok()
                {
                    last_retention_ts = snapshot.ts_unix_s;
                }
            }

            if let Some(mut pulse) = emitted_pulse {
                pulse.top.truncate(DEFAULT_TOP_LIMIT);
                sink.emit_pulse(&pulse);
            }
            if !newly_raised_alerts.is_empty() && !is_quiet_or_fullscreen() {
                for alert in &newly_raised_alerts {
                    sink.emit_alert(alert);
                }
            }
        }

        let _ = flush_pending_batches(&latest, &mut writer_store);
    }

    pub fn pulse(&self, limit: usize) -> Result<Pulse, String> {
        let guard = self
            .latest
            .read()
            .map_err(|_| "memory sampler state is temporarily unavailable".to_string())?;
        let mut pulse = guard.pulse.clone();
        pulse.top.truncate(limit);
        Ok(pulse)
    }

    pub fn list_alerts(&self) -> Result<Vec<LeakAlert>, String> {
        let guard = self
            .latest
            .read()
            .map_err(|_| "memory sampler state is temporarily unavailable".to_string())?;
        Ok(guard.active_alerts.clone())
    }

    pub fn snooze(&self, app_key: &str, minutes: u32) -> Result<(), String> {
        let _gate = self
            .writer_gate
            .lock()
            .map_err(|_| "memory sampler is temporarily unavailable".to_string())?;
        let now_unix_s = {
            let guard = self
                .latest
                .read()
                .map_err(|_| "memory sampler state is temporarily unavailable".to_string())?;
            guard.last_snapshot.ts_unix_s
        };
        let until_unix_s = now_unix_s.saturating_add(i64::from(minutes).saturating_mul(60));

        {
            let mut store = self
                .reader_store
                .lock()
                .map_err(|_| "history database is temporarily unavailable".to_string())?;
            store
                .set_snooze(app_key, until_unix_s, SnoozeMode::Snoozed)
                .map_err(|err| err.to_string())?;
        }

        self.drop_active_alerts_for(app_key)
    }

    pub fn ignore(&self, app_key: &str) -> Result<(), String> {
        let _gate = self
            .writer_gate
            .lock()
            .map_err(|_| "memory sampler is temporarily unavailable".to_string())?;
        {
            let mut store = self
                .reader_store
                .lock()
                .map_err(|_| "history database is temporarily unavailable".to_string())?;
            store
                .set_snooze(app_key, i64::MAX, SnoozeMode::Ignored)
                .map_err(|err| err.to_string())?;
        }

        self.drop_active_alerts_for(app_key)
    }

    fn drop_active_alerts_for(&self, app_key: &str) -> Result<(), String> {
        let mut guard = self
            .latest
            .write()
            .map_err(|_| "memory sampler state is temporarily unavailable".to_string())?;
        guard.active_alerts.retain(|alert| alert.app_key != app_key);
        let (mut pulse, next_hw) = build_pulse_with_analysis(
            &guard.last_snapshot,
            guard.high_water_commit,
            MAX_TOP_LIMIT,
            &guard.trends,
            &guard.active_alerts,
            guard.has_baseline,
        );
        if let (Ok(sp), Ok(b1h)) = (self.sparklines.lock(), self.baselines_1h.lock()) {
            attach_derived_metrics(&mut pulse, &sp, &b1h);
        }
        guard.pulse = pulse;
        guard.high_water_commit = next_hw;
        Ok(())
    }

    pub fn history(&self, app_key: &str, range: HistoryRange) -> Result<AppHistory, String> {
        let (now_unix_s, pending_points): (i64, Vec<HistoryPoint>) = {
            let guard = self
                .latest
                .read()
                .map_err(|_| "memory sampler state is temporarily unavailable".to_string())?;

            let now = guard.last_snapshot.ts_unix_s;
            let since = now.saturating_sub(range.duration_secs());

            let pending = guard
                .pending_batches
                .iter()
                .filter(|batch| batch.ts_unix_s >= since && batch.ts_unix_s <= now)
                .filter_map(|batch| {
                    batch
                        .apps
                        .iter()
                        .find(|item| item.group.key == app_key)
                        .map(|item| HistoryPoint {
                            ts: format_unix_utc(batch.ts_unix_s),
                            ts_unix_s: batch.ts_unix_s,
                            procs: item.group.proc_count,
                            commit_bytes: item.group.commit_bytes,
                            private_ws_bytes: item.group.private_ws_bytes,
                        })
                })
                .collect();

            (now, pending)
        };

        let since_unix_s = now_unix_s.saturating_sub(range.duration_secs());
        let stored_points = {
            let store = self
                .reader_store
                .lock()
                .map_err(|_| "history database is temporarily unavailable".to_string())?;
            store
                .get_app_history(app_key, since_unix_s, now_unix_s)
                .map_err(|err| err.to_string())?
        };

        let mut merged: BTreeMap<i64, HistoryPoint> = BTreeMap::new();
        for point in stored_points {
            merged.insert(point.ts_unix_s, point);
        }
        for point in pending_points {
            merged.insert(point.ts_unix_s, point);
        }

        Ok(AppHistory {
            app_key: app_key.to_string(),
            range,
            points: merged.into_values().collect(),
        })
    }

    pub fn system_history(&self, range: HistoryRange) -> Result<SystemHistory, String> {
        let (now_unix_s, pending_points): (i64, Vec<SystemHistoryPoint>) = {
            let guard = self
                .latest
                .read()
                .map_err(|_| "memory sampler state is temporarily unavailable".to_string())?;

            let now = guard.last_snapshot.ts_unix_s;
            let since = now.saturating_sub(range.duration_secs());

            let pending = guard
                .pending_batches
                .iter()
                .filter(|batch| batch.ts_unix_s >= since && batch.ts_unix_s <= now)
                .map(|batch| SystemHistoryPoint {
                    ts: format_unix_utc(batch.ts_unix_s),
                    ts_unix_s: batch.ts_unix_s,
                    commit_total: batch.system.commit_total,
                    commit_limit: batch.system.commit_limit,
                    phys_total: batch.system.phys_total,
                    phys_avail: batch.system.phys_avail,
                })
                .collect();

            (now, pending)
        };

        let since_unix_s = now_unix_s.saturating_sub(range.duration_secs());
        let stored_points = {
            let store = self
                .reader_store
                .lock()
                .map_err(|_| "history database is temporarily unavailable".to_string())?;
            store
                .get_system_history(since_unix_s, now_unix_s)
                .map_err(|err| err.to_string())?
        };

        let mut merged: BTreeMap<i64, SystemHistoryPoint> = BTreeMap::new();
        for point in stored_points {
            merged.insert(point.ts_unix_s, point);
        }
        for point in pending_points {
            merged.insert(point.ts_unix_s, point);
        }

        Ok(SystemHistory {
            range,
            points: merged.into_values().collect(),
        })
    }

    pub fn list_snoozes(&self) -> Result<Vec<SnoozedApp>, String> {
        let store = self
            .reader_store
            .lock()
            .map_err(|_| "history database is temporarily unavailable".to_string())?;
        store.list_snoozes().map_err(|err| err.to_string())
    }

    pub fn clear_snooze(&self, app_key: &str) -> Result<(), String> {
        let mut store = self
            .reader_store
            .lock()
            .map_err(|_| "history database is temporarily unavailable".to_string())?;
        store.clear_snooze(app_key).map_err(|err| err.to_string())
    }

    pub fn get_settings(&self) -> Result<AppSettings, String> {
        let store = self
            .reader_store
            .lock()
            .map_err(|_| "history database is temporarily unavailable".to_string())?;
        store.get_settings().map_err(|err| err.to_string())
    }

    pub fn set_settings(&self, settings: AppSettings) -> Result<(), String> {
        let _gate = self
            .writer_gate
            .lock()
            .map_err(|_| "memory sampler is temporarily unavailable".to_string())?;

        let (now_unix_s, current_apps) = {
            let guard = self
                .latest
                .read()
                .map_err(|_| "memory sampler state is temporarily unavailable".to_string())?;
            let apps = group_processes_detailed(&guard.last_snapshot.processes);
            (guard.last_snapshot.ts_unix_s, apps)
        };

        let (previous, reeval_result) = {
            let mut store = self
                .reader_store
                .lock()
                .map_err(|_| "history database is temporarily unavailable".to_string())?;
            let previous = store.get_settings().map_err(|err| err.to_string())?;
            store
                .set_settings(&settings)
                .map_err(|err| err.to_string())?;

            if settings.retention_days < previous.retention_days {
                let _ = store.apply_retention(now_unix_s, settings.retention_days);
            }

            let reeval = if settings.sensitivity != previous.sensitivity {
                let effective_rules = rules_for_sensitivity(&self.base_rules, settings.sensitivity);
                let fg_snapshot = self
                    .fg_history
                    .lock()
                    .map(|guard| guard.clone())
                    .unwrap_or_default();
                Some(evaluate_and_persist_rules(
                    now_unix_s,
                    &current_apps,
                    &fg_snapshot,
                    &mut store,
                    &effective_rules,
                ))
            } else {
                None
            };

            (previous, reeval)
        };

        if let Ok(mut guard) = self.settings_state.write() {
            *guard = settings.clone();
        }

        if let Some((trends, active_alerts, has_baseline)) = reeval_result {
            let mut guard = self
                .latest
                .write()
                .map_err(|_| "memory sampler state is temporarily unavailable".to_string())?;
            let (mut pulse, next_hw) = build_pulse_with_analysis(
                &guard.last_snapshot,
                guard.high_water_commit,
                MAX_TOP_LIMIT,
                &trends,
                &active_alerts,
                has_baseline,
            );
            if let (Ok(sp), Ok(b1h)) = (self.sparklines.lock(), self.baselines_1h.lock()) {
                attach_derived_metrics(&mut pulse, &sp, &b1h);
            }
            guard.trends = trends;
            guard.active_alerts = active_alerts;
            guard.has_baseline = has_baseline;
            guard.pulse = pulse;
            guard.high_water_commit = next_hw;
        }

        let _ = previous;
        Ok(())
    }

    pub fn app_baseline(&self, app_key: &str) -> Result<Option<AppBaseline>, String> {
        let now_unix_s = self
            .latest
            .read()
            .map_err(|_| "memory sampler state is temporarily unavailable".to_string())?
            .last_snapshot
            .ts_unix_s;
        let since_unix_s = now_unix_s.saturating_sub(14 * 86_400);
        let store = self
            .reader_store
            .lock()
            .map_err(|_| "history database is temporarily unavailable".to_string())?;
        store
            .get_app_baseline(app_key, since_unix_s, now_unix_s)
            .map_err(|err| err.to_string())
    }

    pub fn startup_impact(&self) -> Result<StartupImpact, String> {
        let raw_entries = ra_platform::list_user_startup_apps();
        let top = self
            .latest
            .read()
            .map_err(|_| "memory sampler state is temporarily unavailable".to_string())?
            .pulse
            .top
            .clone();

        let mut entries = Vec::with_capacity(raw_entries.len());
        let mut running_count = 0_u32;
        let mut total_commit_bytes = 0_u64;
        let mut total_private_ws_bytes = 0_u64;

        for (name, exe_name, source) in raw_entries {
            let exe_lower = exe_name.to_ascii_lowercase();
            let exe_stem = exe_lower.strip_suffix(".exe").unwrap_or(&exe_lower);
            let matched = top.iter().find(|group| {
                let g_lower = group.name.to_ascii_lowercase();
                let g_stem = g_lower.strip_suffix(".exe").unwrap_or(&g_lower);
                g_lower == exe_lower || g_stem == exe_stem
            });

            if let Some(group) = matched {
                running_count = running_count.saturating_add(1);
                total_commit_bytes = total_commit_bytes.saturating_add(group.commit_bytes);
                total_private_ws_bytes =
                    total_private_ws_bytes.saturating_add(group.private_ws_bytes);
                entries.push(StartupEntry {
                    name,
                    exe_name,
                    source,
                    running: true,
                    commit_bytes: group.commit_bytes,
                    private_ws_bytes: group.private_ws_bytes,
                    app_key: Some(group.key.clone()),
                });
            } else {
                entries.push(StartupEntry {
                    name,
                    exe_name,
                    source,
                    running: false,
                    commit_bytes: 0,
                    private_ws_bytes: 0,
                    app_key: None,
                });
            }
        }

        entries.sort_by(|a, b| {
            b.running
                .cmp(&a.running)
                .then_with(|| b.commit_bytes.cmp(&a.commit_bytes))
                .then_with(|| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                })
        });

        Ok(StartupImpact {
            entries,
            running_count,
            total_commit_bytes,
            total_private_ws_bytes,
        })
    }

    pub fn check_weekly_digest(&self) -> Result<Option<(u64, usize)>, String> {
        let enabled = self
            .settings_state
            .read()
            .map(|guard| guard.weekly_digest)
            .unwrap_or(false);
        if !enabled {
            return Ok(None);
        }

        let now_unix_s = self
            .latest
            .read()
            .map_err(|_| "memory sampler state is temporarily unavailable".to_string())?
            .last_snapshot
            .ts_unix_s;
        let week_secs = 7 * 86_400_i64;
        let _gate = self
            .writer_gate
            .lock()
            .map_err(|_| "memory sampler is temporarily unavailable".to_string())?;
        let mut store = self
            .reader_store
            .lock()
            .map_err(|_| "history database is temporarily unavailable".to_string())?;

        let Some(first_ts) = store
            .earliest_system_sample_ts()
            .map_err(|err| err.to_string())?
        else {
            return Ok(None);
        };
        if now_unix_s.saturating_sub(first_ts) < week_secs {
            return Ok(None);
        }
        if let Some(last_ts) = store
            .get_setting_i64("last_weekly_digest_ts")
            .map_err(|err| err.to_string())?
        {
            if now_unix_s.saturating_sub(last_ts) < week_secs {
                return Ok(None);
            }
        }

        let since = now_unix_s.saturating_sub(week_secs);
        let peak_7d = store
            .latest_high_water_commit(since)
            .map_err(|err| err.to_string())?;
        let alerts_7d = store
            .count_alerts_since(since)
            .map_err(|err| err.to_string())?;
        store
            .set_setting_i64("last_weekly_digest_ts", now_unix_s)
            .map_err(|err| err.to_string())?;

        Ok(Some((peak_7d, alerts_7d)))
    }

    pub fn export_csv(&self) -> Result<String, String> {
        let store = self
            .reader_store
            .lock()
            .map_err(|_| "history database is temporarily unavailable".to_string())?;
        store.export_csv().map_err(|err| err.to_string())
    }

    pub fn wipe_data(&self) -> Result<(), String> {
        let _gate = self
            .writer_gate
            .lock()
            .map_err(|_| "memory sampler is temporarily unavailable".to_string())?;
        self.wipe_epoch.fetch_add(1, Ordering::AcqRel);
        {
            let mut store = self
                .reader_store
                .lock()
                .map_err(|_| "history database is temporarily unavailable".to_string())?;
            store.wipe_all().map_err(|err| err.to_string())?;
        }

        if let Ok(mut guard) = self.settings_state.write() {
            *guard = AppSettings::default();
        }
        if let Ok(mut fg) = self.fg_history.lock() {
            fg.clear();
        }
        if let Ok(mut sp) = self.sparklines.lock() {
            sp.clear();
        }
        if let Ok(mut b1h) = self.baselines_1h.lock() {
            b1h.clear();
        }

        let mut guard = self
            .latest
            .write()
            .map_err(|_| "memory sampler state is temporarily unavailable".to_string())?;
        guard.pending_batches.clear();
        guard.trends.clear();
        guard.active_alerts.clear();
        guard.has_baseline = false;
        let (pulse, next_hw) = build_pulse_with_analysis(
            &guard.last_snapshot,
            0,
            MAX_TOP_LIMIT,
            &guard.trends,
            &guard.active_alerts,
            false,
        );
        guard.pulse = pulse;
        guard.high_water_commit = next_hw;
        Ok(())
    }

    pub fn set_paused(&self, paused: bool) -> Result<(), String> {
        let mut guard = self
            .pause_state
            .lock()
            .map_err(|_| "pause state is temporarily unavailable".to_string())?;
        guard.paused = paused;
        guard.until = None;
        Ok(())
    }

    pub fn pause_for(&self, duration: Duration) -> Result<(), String> {
        let deadline = Instant::now()
            .checked_add(duration)
            .ok_or_else(|| "pause duration exceeds clock range".to_string())?;
        let mut guard = self
            .pause_state
            .lock()
            .map_err(|_| "pause state is temporarily unavailable".to_string())?;
        guard.paused = true;
        guard.until = Some(deadline);
        Ok(())
    }

    pub fn is_paused(&self) -> Result<bool, String> {
        let mut guard = self
            .pause_state
            .lock()
            .map_err(|_| "pause state is temporarily unavailable".to_string())?;
        Ok(guard.check_paused().0)
    }

    pub fn shutdown(&self) {
        let (lock, cvar) = &*self.shutdown;
        if let Ok(mut guard) = lock.lock() {
            *guard = true;
            cvar.notify_all();
        }
        if let Ok(mut thread_guard) = self.sampler_thread.lock() {
            if let Some(handle) = thread_guard.take() {
                let _ = handle.join();
            }
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}
