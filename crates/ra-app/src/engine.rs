use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use ra_core::{
    build_pulse, format_unix_utc, group_processes_detailed, AppHistory, GroupedAppSnapshot,
    HistoryPoint, HistoryRange, PlatformError, ProcessSource, Pulse, SystemSnapshot,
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

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("sampler initialization failed: {0}")]
    Platform(#[from] PlatformError),
    #[error("storage initialization failed: {0}")]
    Store(#[from] StoreError),
    #[error("background thread startup failed: {0}")]
    Thread(String),
}

struct LatestSnapshotState {
    last_ts_unix_s: i64,
    pulse: Pulse,
    high_water_commit: u64,
    pending_batches: VecDeque<SnapshotBatch>,
}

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

fn snapshot_to_pulse_and_batch(
    snapshot: &SystemSnapshot,
    prev_high_water: u64,
) -> (Pulse, u64, SnapshotBatch) {
    let (pulse, high_water) = build_pulse(snapshot, prev_high_water, MAX_TOP_LIMIT);
    let detailed: Vec<GroupedAppSnapshot> = group_processes_detailed(&snapshot.processes);
    let batch = SnapshotBatch {
        ts_unix_s: snapshot.ts_unix_s,
        system: pulse.system,
        apps: detailed,
    };
    (pulse, high_water, batch)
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
        let mut writer_store = Store::open(db_path)?;
        let reader_store = Store::open(db_path)?;
        let db_high_water = writer_store.latest_high_water_commit(0)?;

        let initial_snapshot = source.sample()?;
        let (initial_pulse, high_water_commit, initial_batch) =
            snapshot_to_pulse_and_batch(&initial_snapshot, db_high_water);

        writer_store.record_batches(std::slice::from_ref(&initial_batch))?;
        let _ = writer_store.apply_retention(initial_snapshot.ts_unix_s, DEFAULT_RETENTION_DAYS)?;

        let latest = Arc::new(RwLock::new(LatestSnapshotState {
            last_ts_unix_s: initial_snapshot.ts_unix_s,
            pulse: initial_pulse,
            high_water_commit,
            pending_batches: VecDeque::new(),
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

    fn run_sampler_loop<S: ProcessSource>(
        mut source: S,
        mut writer_store: Store,
        latest: Arc<RwLock<LatestSnapshotState>>,
        shutdown: Arc<(Mutex<bool>, Condvar)>,
        sample_interval: Duration,
        flush_every_ticks: u32,
        mut last_retention_ts: i64,
    ) {
        let (lock, cvar) = &*shutdown;
        let mut tick_count: u32 = 0;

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

            let prev_hw = latest
                .read()
                .map(|guard| guard.high_water_commit)
                .unwrap_or(0);
            let (pulse, next_hw, batch) = snapshot_to_pulse_and_batch(&snapshot, prev_hw);

            if let Ok(mut guard) = latest.write() {
                guard.last_ts_unix_s = snapshot.ts_unix_s;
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

    pub fn history(&self, app_key: &str, range: HistoryRange) -> Result<AppHistory, String> {
        let (now_unix_s, pending_points): (i64, Vec<HistoryPoint>) = {
            let guard = self
                .latest
                .read()
                .map_err(|_| "memory sampler state is temporarily unavailable".to_string())?;

            let now = guard.last_ts_unix_s;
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
