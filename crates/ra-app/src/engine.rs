use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use ra_core::{
    build_pulse_with_analysis, evaluate_app_series, format_unix_utc, group_processes_detailed,
    AppHistory, AppTrend, GroupedAppSnapshot, HistoryPoint, HistoryRange, LeakAlert, LeakSample,
    PlatformError, ProcessSource, Pulse, RuleError, RuleSet, SuppressionContext, SystemSnapshot,
};
use ra_platform::WindowsProcessSource;
use ra_store::{SnapshotBatch, Store, StoreError, DEFAULT_RETENTION_DAYS};
use thiserror::Error;

pub const DEFAULT_TOP_LIMIT: usize = 50;
pub const MAX_TOP_LIMIT: usize = 500;
const SAMPLE_INTERVAL: Duration = Duration::from_secs(10);
const FLUSH_EVERY_TICKS: u32 = 6;
const MAX_PENDING_BATCHES: usize = 12;
const RETENTION_INTERVAL_SECS: i64 = 86_400;
const BASELINE_MIN_SPAN_SECS: i64 = 3_600;
const MAX_FG_TRACKED_APPS: usize = 2048;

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

pub struct Engine {
    latest: Arc<RwLock<LatestSnapshotState>>,
    reader_store: Mutex<Store>,
    shutdown: Arc<(Mutex<bool>, Condvar)>,
    sampler_thread: Option<JoinHandle<()>>,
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
    if fg_history.len() > MAX_FG_TRACKED_APPS {
        fg_history.clear();
    }

    for item in &batch.apps {
        let queue = fg_history.entry(item.group.key.clone()).or_default();
        queue.push_back((batch.ts_unix_s, item.group.is_foreground));
        while let Some((ts, _)) = queue.front() {
            if *ts < cutoff_unix_s {
                queue.pop_front();
            } else {
                break;
            }
        }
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
        .get_system_history(0, now_unix_s)
        .ok()
        .and_then(|pts| {
            pts.first()
                .map(|first| now_unix_s.saturating_sub(first.ts_unix_s) >= BASELINE_MIN_SPAN_SECS)
        })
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
            Some((_, ref mode)) if mode == "ignore" => (None, true),
            Some((until, _)) => (Some(until), false),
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

impl Engine {
    pub fn start(db_path: &Path) -> Result<Self, EngineError> {
        let source = WindowsProcessSource::new()?;
        Self::start_with_source(source, db_path, SAMPLE_INTERVAL, FLUSH_EVERY_TICKS)
    }

    pub fn start_with_source<S: ProcessSource + Send + 'static>(
        mut source: S,
        db_path: &Path,
        sample_interval: Duration,
        flush_every_ticks: u32,
    ) -> Result<Self, EngineError> {
        let rules = load_rules_for_db(db_path)?;
        let mut writer_store = Store::open(db_path)?;
        let reader_store = Store::open(db_path)?;
        let db_high_water = writer_store.latest_high_water_commit(0)?;

        let initial_snapshot = source.sample()?;
        let initial_batch = snapshot_to_batch(&initial_snapshot);

        writer_store.record_batches(std::slice::from_ref(&initial_batch))?;
        let _ = writer_store.apply_retention(initial_snapshot.ts_unix_s, DEFAULT_RETENTION_DAYS)?;

        let mut fg_history = ForegroundHistory::new();
        let cutoff = initial_snapshot.ts_unix_s.saturating_sub(
            i64::from(rules.default_rule.window_minutes)
                .saturating_mul(60)
                .saturating_mul(2),
        );
        record_foreground_observations(&mut fg_history, &initial_batch, cutoff);

        let (trends, active_alerts, has_baseline) = evaluate_and_persist_rules(
            initial_snapshot.ts_unix_s,
            &initial_batch.apps,
            &fg_history,
            &mut writer_store,
            &rules,
        );

        let (initial_pulse, high_water_commit) = build_pulse_with_analysis(
            &initial_snapshot,
            db_high_water,
            MAX_TOP_LIMIT,
            &trends,
            &active_alerts,
            has_baseline,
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

        let shutdown = Arc::new((Mutex::new(false), Condvar::new()));

        let thread_latest = Arc::clone(&latest);
        let thread_shutdown = Arc::clone(&shutdown);
        let initial_ts = initial_snapshot.ts_unix_s;
        let flush_threshold = flush_every_ticks.max(1);

        let handle = thread::Builder::new()
            .name("tidemark-sampler".to_string())
            .spawn(move || {
                Self::run_sampler_loop(
                    source,
                    writer_store,
                    rules,
                    fg_history,
                    thread_latest,
                    thread_shutdown,
                    sample_interval,
                    flush_threshold,
                    initial_ts,
                );
            })
            .map_err(|err| EngineError::Thread(err.to_string()))?;

        Ok(Self {
            latest,
            reader_store: Mutex::new(reader_store),
            shutdown,
            sampler_thread: Some(handle),
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn run_sampler_loop<S: ProcessSource>(
        mut source: S,
        mut writer_store: Store,
        rules: RuleSet,
        mut fg_history: ForegroundHistory,
        latest: Arc<RwLock<LatestSnapshotState>>,
        shutdown: Arc<(Mutex<bool>, Condvar)>,
        sample_interval: Duration,
        flush_every_ticks: u32,
        mut last_retention_ts: i64,
    ) {
        let (lock, cvar) = &*shutdown;
        let mut tick_count: u32 = 0;
        let lookback_secs = i64::from(rules.default_rule.window_minutes)
            .saturating_mul(60)
            .saturating_mul(2);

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

            let Ok(snapshot) = source.sample() else {
                continue;
            };

            let batch = snapshot_to_batch(&snapshot);
            record_foreground_observations(
                &mut fg_history,
                &batch,
                snapshot.ts_unix_s.saturating_sub(lookback_secs),
            );
            let current_apps = batch.apps.clone();

            if let Ok(mut guard) = latest.write() {
                let (pulse, next_hw) = build_pulse_with_analysis(
                    &snapshot,
                    guard.high_water_commit,
                    MAX_TOP_LIMIT,
                    &guard.trends,
                    &guard.active_alerts,
                    guard.has_baseline,
                );
                guard.last_snapshot = snapshot.clone();
                guard.pulse = pulse;
                guard.high_water_commit = next_hw;
                if guard.pending_batches.len() >= MAX_PENDING_BATCHES {
                    guard.pending_batches.pop_front();
                }
                guard.pending_batches.push_back(batch);
            }

            tick_count = tick_count.saturating_add(1);
            if tick_count >= flush_every_ticks {
                if flush_pending_batches(&latest, &mut writer_store).is_ok() {
                    tick_count = 0;

                    let (trends, active_alerts, has_baseline) = evaluate_and_persist_rules(
                        snapshot.ts_unix_s,
                        &current_apps,
                        &fg_history,
                        &mut writer_store,
                        &rules,
                    );

                    if let Ok(mut guard) = latest.write() {
                        let (pulse, next_hw) = build_pulse_with_analysis(
                            &guard.last_snapshot,
                            guard.high_water_commit,
                            MAX_TOP_LIMIT,
                            &trends,
                            &active_alerts,
                            has_baseline,
                        );
                        guard.trends = trends;
                        guard.active_alerts = active_alerts;
                        guard.has_baseline = has_baseline;
                        guard.pulse = pulse;
                        guard.high_water_commit = next_hw;
                    }
                }
                if snapshot.ts_unix_s.saturating_sub(last_retention_ts) >= RETENTION_INTERVAL_SECS
                    && writer_store
                        .apply_retention(snapshot.ts_unix_s, DEFAULT_RETENTION_DAYS)
                        .is_ok()
                {
                    last_retention_ts = snapshot.ts_unix_s;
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
                .set_snooze(app_key, until_unix_s, "snooze")
                .map_err(|err| err.to_string())?;
        }

        self.drop_active_alerts_for(app_key)
    }

    pub fn ignore(&self, app_key: &str) -> Result<(), String> {
        {
            let mut store = self
                .reader_store
                .lock()
                .map_err(|_| "history database is temporarily unavailable".to_string())?;
            store
                .set_snooze(app_key, i64::MAX, "ignore")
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
        let (pulse, next_hw) = build_pulse_with_analysis(
            &guard.last_snapshot,
            guard.high_water_commit,
            MAX_TOP_LIMIT,
            &guard.trends,
            &guard.active_alerts,
            guard.has_baseline,
        );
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
}

impl Drop for Engine {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.shutdown;
        if let Ok(mut guard) = lock.lock() {
            *guard = true;
            cvar.notify_all();
        }
        if let Some(handle) = self.sampler_thread.take() {
            let _ = handle.join();
        }
    }
}
