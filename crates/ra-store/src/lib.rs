use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use ra_core::{
    extract_app_name_from_key, format_unix_utc, AppBaseline, AppSettings, Confidence,
    GroupedAppSnapshot, HistoryPoint, LeakAlert, SnoozeMode, SnoozedApp, SystemHistoryPoint,
    SystemMemory,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use thiserror::Error;

pub const SCHEMA_VERSION: u32 = 2;
pub const DEFAULT_RETENTION_DAYS: u32 = 14;
const ONE_MINUTE_TIER_SECS: i64 = 3_600;
const FIVE_MINUTE_TIER_SECS: i64 = 86_400;

pub const SCHEMA_SQL: &str = r#"
PRAGMA journal_mode=WAL;
PRAGMA synchronous=NORMAL;
PRAGMA user_version=2;

CREATE TABLE IF NOT EXISTS app(
    id INTEGER PRIMARY KEY,
    key TEXT UNIQUE,
    name TEXT,
    exe_path TEXT,
    publisher TEXT,
    first_seen INTEGER
);

CREATE TABLE IF NOT EXISTS sample(
    app_id INTEGER,
    ts INTEGER,
    procs INTEGER,
    commit_b INTEGER,
    ws_b INTEGER,
    PRIMARY KEY(app_id, ts)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS idx_sample_ts ON sample(ts);

CREATE TABLE IF NOT EXISTS sys_sample(
    ts INTEGER PRIMARY KEY,
    commit_total INTEGER,
    commit_limit INTEGER,
    phys_total INTEGER,
    phys_avail INTEGER
);

CREATE TABLE IF NOT EXISTS alert(
    id TEXT PRIMARY KEY,
    app_id INTEGER,
    rule_id TEXT,
    raised_at INTEGER,
    resolved_at INTEGER,
    slope_bph REAL,
    confidence TEXT,
    state TEXT,
    since_ts INTEGER NOT NULL DEFAULT 0,
    growth_bytes INTEGER NOT NULL DEFAULT 0,
    window_minutes INTEGER NOT NULL DEFAULT 180
);

CREATE INDEX IF NOT EXISTS idx_alert_state ON alert(state, app_id, raised_at);

CREATE TABLE IF NOT EXISTS snooze(
    app_id INTEGER PRIMARY KEY,
    until INTEGER,
    mode TEXT
);

CREATE TABLE IF NOT EXISTS setting(
    key TEXT PRIMARY KEY,
    value TEXT
);
"#;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("database initialization failed: {0}")]
    Init(String),
    #[error("unsupported database schema version {found} (supported: {supported})")]
    UnsupportedVersion { found: u32, supported: u32 },
    #[error("query failed: {0}")]
    Query(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotBatch {
    pub ts_unix_s: i64,
    pub system: SystemMemory,
    pub apps: Vec<GroupedAppSnapshot>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RetentionReport {
    pub samples_rolled_1m: usize,
    pub samples_rolled_5m: usize,
    pub samples_deleted: usize,
    pub sys_samples_deleted: usize,
}

pub struct Store {
    conn: Connection,
}

fn init_err(err: impl std::fmt::Display) -> StoreError {
    StoreError::Init(err.to_string())
}

fn query_err(err: impl std::fmt::Display) -> StoreError {
    StoreError::Query(err.to_string())
}

fn u64_to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn i64_to_u64(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

fn i64_to_u32(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(0)
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(init_err)?;
            }
        }
        let conn = Connection::open(path).map_err(init_err)?;
        Self::from_connection(conn)
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory().map_err(init_err)?;
        Self::from_connection(conn)
    }

    fn from_connection(mut conn: Connection) -> Result<Self, StoreError> {
        conn.execute_batch(
            "PRAGMA busy_timeout=5000;
             PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             PRAGMA foreign_keys=ON;
             PRAGMA journal_size_limit=16777216;",
        )
        .map_err(init_err)?;

        let version: u32 = conn
            .query_row("PRAGMA user_version;", [], |row| row.get(0))
            .map_err(init_err)?;

        match version {
            0 => {
                conn.execute_batch(SCHEMA_SQL).map_err(init_err)?;
            }
            1 => {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(init_err)?;
                tx.execute_batch(
                    "ALTER TABLE alert ADD COLUMN since_ts INTEGER NOT NULL DEFAULT 0;
                     ALTER TABLE alert ADD COLUMN growth_bytes INTEGER NOT NULL DEFAULT 0;
                     ALTER TABLE alert ADD COLUMN window_minutes INTEGER NOT NULL DEFAULT 180;
                     CREATE INDEX IF NOT EXISTS idx_sample_ts ON sample(ts);
                     CREATE INDEX IF NOT EXISTS idx_alert_state ON alert(state, app_id, raised_at);
                     PRAGMA user_version=2;",
                )
                .map_err(init_err)?;
                tx.commit().map_err(init_err)?;
            }
            SCHEMA_VERSION => {}
            found => {
                return Err(StoreError::UnsupportedVersion {
                    found,
                    supported: SCHEMA_VERSION,
                });
            }
        }

        Ok(Self { conn })
    }

    pub fn journal_mode(&self) -> Result<String, StoreError> {
        self.conn
            .query_row("PRAGMA journal_mode;", [], |row| row.get(0))
            .map_err(query_err)
    }

    pub fn user_version(&self) -> Result<u32, StoreError> {
        self.conn
            .query_row("PRAGMA user_version;", [], |row| row.get(0))
            .map_err(query_err)
    }

    pub fn record_batches(&mut self, batches: &[SnapshotBatch]) -> Result<(), StoreError> {
        if batches.is_empty() {
            return Ok(());
        }

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(query_err)?;
        {
            let mut upsert_app = tx
                .prepare_cached(
                    "INSERT INTO app(key, name, exe_path, publisher, first_seen)
                     VALUES(?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(key) DO UPDATE SET
                         name = excluded.name,
                         exe_path = COALESCE(excluded.exe_path, app.exe_path),
                         publisher = COALESCE(excluded.publisher, app.publisher)
                     RETURNING id",
                )
                .map_err(query_err)?;

            let mut insert_sample = tx
                .prepare_cached(
                    "INSERT OR REPLACE INTO sample(app_id, ts, procs, commit_b, ws_b)
                     VALUES(?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(query_err)?;

            let mut insert_sys = tx
                .prepare_cached(
                    "INSERT OR REPLACE INTO sys_sample(ts, commit_total, commit_limit, phys_total, phys_avail)
                     VALUES(?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(query_err)?;

            for batch in batches {
                insert_sys
                    .execute(params![
                        batch.ts_unix_s,
                        u64_to_i64(batch.system.commit_total),
                        u64_to_i64(batch.system.commit_limit),
                        u64_to_i64(batch.system.phys_total),
                        u64_to_i64(batch.system.phys_avail),
                    ])
                    .map_err(query_err)?;

                for item in &batch.apps {
                    let app_id: i64 = upsert_app
                        .query_row(
                            params![
                                item.group.key,
                                item.group.name,
                                item.exe_path,
                                item.publisher,
                                batch.ts_unix_s,
                            ],
                            |row| row.get(0),
                        )
                        .map_err(query_err)?;

                    insert_sample
                        .execute(params![
                            app_id,
                            batch.ts_unix_s,
                            i64::from(item.group.proc_count),
                            u64_to_i64(item.group.commit_bytes),
                            u64_to_i64(item.group.private_ws_bytes),
                        ])
                        .map_err(query_err)?;
                }
            }
        }
        tx.commit().map_err(query_err)
    }

    pub fn get_app_history(
        &self,
        app_key: &str,
        since_unix_s: i64,
        until_unix_s: i64,
    ) -> Result<Vec<HistoryPoint>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT s.ts, s.procs, s.commit_b, s.ws_b
                 FROM sample s
                 INNER JOIN app a ON a.id = s.app_id
                 WHERE a.key = ?1 AND s.ts >= ?2 AND s.ts <= ?3
                 ORDER BY s.ts ASC",
            )
            .map_err(query_err)?;

        let rows = stmt
            .query_map(params![app_key, since_unix_s, until_unix_s], |row| {
                let ts_unix_s: i64 = row.get(0)?;
                let procs: i64 = row.get(1)?;
                let commit_b: i64 = row.get(2)?;
                let ws_b: i64 = row.get(3)?;
                Ok(HistoryPoint {
                    ts: format_unix_utc(ts_unix_s),
                    ts_unix_s,
                    procs: i64_to_u32(procs),
                    commit_bytes: i64_to_u64(commit_b),
                    private_ws_bytes: i64_to_u64(ws_b),
                })
            })
            .map_err(query_err)?;

        let mut points = Vec::new();
        for row in rows {
            points.push(row.map_err(query_err)?);
        }
        Ok(points)
    }

    pub fn get_system_history(
        &self,
        since_unix_s: i64,
        until_unix_s: i64,
    ) -> Result<Vec<SystemHistoryPoint>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT ts, commit_total, commit_limit, phys_total, phys_avail
                 FROM sys_sample
                 WHERE ts >= ?1 AND ts <= ?2
                 ORDER BY ts ASC",
            )
            .map_err(query_err)?;

        let rows = stmt
            .query_map(params![since_unix_s, until_unix_s], |row| {
                let ts_unix_s: i64 = row.get(0)?;
                let commit_total: i64 = row.get(1)?;
                let commit_limit: i64 = row.get(2)?;
                let phys_total: i64 = row.get(3)?;
                let phys_avail: i64 = row.get(4)?;
                Ok(SystemHistoryPoint {
                    ts: format_unix_utc(ts_unix_s),
                    ts_unix_s,
                    commit_total: i64_to_u64(commit_total),
                    commit_limit: i64_to_u64(commit_limit),
                    phys_total: i64_to_u64(phys_total),
                    phys_avail: i64_to_u64(phys_avail),
                })
            })
            .map_err(query_err)?;

        let mut points = Vec::new();
        for row in rows {
            points.push(row.map_err(query_err)?);
        }
        Ok(points)
    }

    pub fn latest_high_water_commit(&self, since_unix_s: i64) -> Result<u64, StoreError> {
        let high: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(commit_total), 0) FROM sys_sample WHERE ts >= ?1",
                params![since_unix_s],
                |row| row.get(0),
            )
            .map_err(query_err)?;
        Ok(i64_to_u64(high))
    }

    pub fn earliest_system_sample_ts(&self) -> Result<Option<i64>, StoreError> {
        let ts: Option<i64> = self
            .conn
            .query_row("SELECT MIN(ts) FROM sys_sample", [], |row| row.get(0))
            .map_err(query_err)?;
        Ok(ts)
    }

    pub fn get_app_commit_baselines_1h(
        &self,
        since_unix_s: i64,
        max_ts_unix_s: i64,
    ) -> Result<HashMap<String, u64>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT a.key, s.commit_b
                 FROM sample s
                 INNER JOIN app a ON a.id = s.app_id
                 WHERE s.ts >= ?1 AND s.ts <= ?2
                 ORDER BY s.ts ASC",
            )
            .map_err(query_err)?;

        let rows = stmt
            .query_map(params![since_unix_s, max_ts_unix_s], |row| {
                let key: String = row.get(0)?;
                let commit_b: i64 = row.get(1)?;
                Ok((key, i64_to_u64(commit_b)))
            })
            .map_err(query_err)?;

        let mut baselines = HashMap::new();
        for row in rows {
            let (key, commit_bytes) = row.map_err(query_err)?;
            baselines.entry(key).or_insert(commit_bytes);
        }
        Ok(baselines)
    }

    pub fn get_app_baseline(
        &self,
        app_key: &str,
        since_unix_s: i64,
        until_unix_s: i64,
    ) -> Result<Option<AppBaseline>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT s.ts, s.commit_b
                 FROM sample s
                 INNER JOIN app a ON a.id = s.app_id
                 WHERE a.key = ?1 AND s.ts >= ?2 AND s.ts <= ?3
                 ORDER BY s.ts ASC",
            )
            .map_err(query_err)?;

        let rows = stmt
            .query_map(params![app_key, since_unix_s, until_unix_s], |row| {
                let ts: i64 = row.get(0)?;
                let commit_b: i64 = row.get(1)?;
                Ok((ts, i64_to_u64(commit_b)))
            })
            .map_err(query_err)?;

        let mut min_ts = i64::MAX;
        let mut max_ts = i64::MIN;
        let mut values = Vec::new();
        for row in rows {
            let (ts, commit_bytes) = row.map_err(query_err)?;
            if ts < min_ts {
                min_ts = ts;
            }
            if ts > max_ts {
                max_ts = ts;
            }
            values.push(commit_bytes);
        }

        if values.len() < 20 || max_ts.saturating_sub(min_ts) < 3 * FIVE_MINUTE_TIER_SECS {
            return Ok(None);
        }

        values.sort_unstable();
        let mid = values.len() / 2;
        let median = if values.len() % 2 == 1 {
            values[mid]
        } else {
            values[mid - 1].saturating_add(values[mid]) / 2
        };
        let span_days = (max_ts.saturating_sub(min_ts) / FIVE_MINUTE_TIER_SECS).max(3);

        Ok(Some(AppBaseline {
            app_key: app_key.to_string(),
            typical_commit_bytes: median,
            sample_days: u32::try_from(span_days).unwrap_or(u32::MAX),
            sample_count: u32::try_from(values.len()).unwrap_or(u32::MAX),
        }))
    }

    pub fn get_setting_i64(&self, key: &str) -> Result<Option<i64>, StoreError> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM setting WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(query_err)?;
        Ok(raw.and_then(|s| s.trim().parse::<i64>().ok()))
    }

    pub fn set_setting_i64(&mut self, key: &str, value: i64) -> Result<(), StoreError> {
        self.conn
            .execute(
                "INSERT INTO setting(key, value)
                 VALUES(?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value.to_string()],
            )
            .map_err(query_err)?;
        Ok(())
    }

    pub fn apply_retention(
        &mut self,
        now_unix_s: i64,
        retention_days: u32,
    ) -> Result<RetentionReport, StoreError> {
        let days = i64::from(retention_days.max(1));
        let cutoff = now_unix_s
            .saturating_sub(days.saturating_mul(FIVE_MINUTE_TIER_SECS))
            .div_euclid(300)
            .saturating_mul(300);
        let cutoff_5m = now_unix_s
            .saturating_sub(FIVE_MINUTE_TIER_SECS)
            .div_euclid(300)
            .saturating_mul(300)
            .max(cutoff);
        let cutoff_1m = now_unix_s
            .saturating_sub(ONE_MINUTE_TIER_SECS)
            .div_euclid(60)
            .saturating_mul(60)
            .max(cutoff_5m);

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(query_err)?;

        let samples_deleted = tx
            .execute("DELETE FROM sample WHERE ts < ?1", params![cutoff])
            .map_err(query_err)?;
        let sys_samples_deleted = tx
            .execute("DELETE FROM sys_sample WHERE ts < ?1", params![cutoff])
            .map_err(query_err)?;

        let samples_rolled_1m = rollup_sample_tier(&tx, cutoff_5m, cutoff_1m, 60)?;
        rollup_sys_tier(&tx, cutoff_5m, cutoff_1m, 60)?;

        let samples_rolled_5m = rollup_sample_tier(&tx, cutoff, cutoff_5m, 300)?;
        rollup_sys_tier(&tx, cutoff, cutoff_5m, 300)?;

        tx.execute(
            "DELETE FROM alert
             WHERE state != 'active'
               AND COALESCE(resolved_at, raised_at) < ?1",
            params![cutoff],
        )
        .map_err(query_err)?;
        tx.execute(
            "DELETE FROM app
             WHERE NOT EXISTS (SELECT 1 FROM sample s WHERE s.app_id = app.id)
               AND NOT EXISTS (SELECT 1 FROM alert al WHERE al.app_id = app.id)
               AND NOT EXISTS (SELECT 1 FROM snooze sn WHERE sn.app_id = app.id)",
            [],
        )
        .map_err(query_err)?;

        tx.commit().map_err(query_err)?;

        Ok(RetentionReport {
            samples_rolled_1m,
            samples_rolled_5m,
            samples_deleted,
            sys_samples_deleted,
        })
    }

    pub fn wipe_all(&mut self) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(query_err)?;
        tx.execute_batch(
            "DELETE FROM sample;
             DELETE FROM sys_sample;
             DELETE FROM alert;
             DELETE FROM snooze;
             DELETE FROM app;
             DELETE FROM setting;",
        )
        .map_err(query_err)?;
        tx.commit().map_err(query_err)?;
        self.conn
            .execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(query_err)?;
        Ok(())
    }

    pub fn upsert_alert(
        &mut self,
        alert: &LeakAlert,
        raised_at: i64,
        state: &str,
    ) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(query_err)?;
        let app_id = ensure_app_id(&tx, &alert.app_key, raised_at)?;
        let conf_str = confidence_to_str(alert.confidence);
        let since_ts = parse_unix_utc(&alert.since).unwrap_or(raised_at);
        let growth_bytes = u64_to_i64(alert.growth_bytes);
        let window_minutes = i64::from(alert.window_minutes.max(1));
        tx.execute(
            "INSERT INTO alert(
                 id, app_id, rule_id, raised_at, resolved_at, slope_bph, confidence, state,
                 since_ts, growth_bytes, window_minutes
             )
             VALUES(?1, ?2, ?3, ?4, NULL, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
                 raised_at = excluded.raised_at,
                 resolved_at = NULL,
                 slope_bph = excluded.slope_bph,
                 confidence = excluded.confidence,
                 state = excluded.state,
                 since_ts = excluded.since_ts,
                 growth_bytes = excluded.growth_bytes,
                 window_minutes = excluded.window_minutes",
            params![
                alert.id,
                app_id,
                alert.rule_id,
                raised_at,
                alert.slope_bytes_per_hour,
                conf_str,
                state,
                since_ts,
                growth_bytes,
                window_minutes,
            ],
        )
        .map_err(query_err)?;
        tx.commit().map_err(query_err)
    }

    pub fn list_active_alerts(&self) -> Result<Vec<LeakAlert>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT al.id, a.key, al.rule_id, al.raised_at, al.slope_bph, al.confidence,
                        al.since_ts, al.growth_bytes, al.window_minutes
                 FROM alert al
                 INNER JOIN app a ON a.id = al.app_id
                 WHERE al.state = 'active'
                 ORDER BY al.raised_at DESC",
            )
            .map_err(query_err)?;

        let rows = stmt
            .query_map([], |row| {
                let id: String = row.get(0)?;
                let app_key: String = row.get(1)?;
                let rule_id: String = row.get(2)?;
                let raised_at: i64 = row.get(3)?;
                let slope_bph: f64 = row.get(4)?;
                let confidence_raw: String = row.get(5)?;
                let stored_since_ts: i64 = row.get(6)?;
                let stored_growth_bytes: i64 = row.get(7)?;
                let stored_window_minutes: i64 = row.get(8)?;

                let since_ts = if stored_since_ts > 0 {
                    stored_since_ts
                } else {
                    raised_at
                };
                let window_minutes = if stored_window_minutes > 0 {
                    i64_to_u32(stored_window_minutes)
                } else {
                    180
                };
                let growth_bytes = if stored_growth_bytes > 0 {
                    i64_to_u64(stored_growth_bytes)
                } else {
                    let estimated_growth =
                        (slope_bph.max(0.0) * (f64::from(window_minutes) / 60.0)).round();
                    if estimated_growth.is_finite() && estimated_growth >= 0.0 {
                        estimated_growth as u64
                    } else {
                        0
                    }
                };
                Ok(LeakAlert {
                    id,
                    app_key,
                    since: format_unix_utc(since_ts),
                    slope_bytes_per_hour: slope_bph,
                    growth_bytes,
                    window_minutes,
                    confidence: str_to_confidence(&confidence_raw),
                    rule_id,
                })
            })
            .map_err(query_err)?;

        let mut alerts = Vec::new();
        for row in rows {
            alerts.push(row.map_err(query_err)?);
        }
        Ok(alerts)
    }

    pub fn resolve_alerts_for_app(
        &mut self,
        app_key: &str,
        resolved_at: i64,
    ) -> Result<usize, StoreError> {
        self.conn
            .execute(
                "UPDATE alert
                 SET state = 'resolved', resolved_at = ?2
                 WHERE state = 'active'
                   AND app_id = (SELECT id FROM app WHERE key = ?1)",
                params![app_key, resolved_at],
            )
            .map_err(query_err)
    }

    pub fn count_alerts_since(&self, since_unix_s: i64) -> Result<usize, StoreError> {
        let count: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM alert WHERE raised_at >= ?1",
                params![since_unix_s],
                |row| row.get(0),
            )
            .map_err(query_err)?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    pub fn last_alert_time_for_app(&self, app_key: &str) -> Result<Option<i64>, StoreError> {
        let ts: Option<i64> = self
            .conn
            .query_row(
                "SELECT MAX(al.raised_at)
                 FROM alert al
                 INNER JOIN app a ON a.id = al.app_id
                 WHERE a.key = ?1",
                params![app_key],
                |row| row.get(0),
            )
            .map_err(query_err)?;
        Ok(ts)
    }

    pub fn set_snooze(
        &mut self,
        app_key: &str,
        until_unix_s: i64,
        mode: SnoozeMode,
    ) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(query_err)?;
        let now_unix_s = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
            .unwrap_or(0);
        let app_id = ensure_app_id(&tx, app_key, now_unix_s)?;
        let mode_str = snooze_mode_to_str(mode);
        tx.execute(
            "INSERT INTO snooze(app_id, until, mode)
             VALUES(?1, ?2, ?3)
             ON CONFLICT(app_id) DO UPDATE SET
                 until = excluded.until,
                 mode = excluded.mode",
            params![app_id, until_unix_s, mode_str],
        )
        .map_err(query_err)?;
        tx.execute(
            "UPDATE alert SET state = 'suppressed' WHERE app_id = ?1 AND state = 'active'",
            params![app_id],
        )
        .map_err(query_err)?;
        tx.commit().map_err(query_err)
    }

    pub fn get_snooze_for_app(
        &self,
        app_key: &str,
    ) -> Result<Option<(i64, SnoozeMode)>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT s.until, s.mode
                 FROM snooze s
                 INNER JOIN app a ON a.id = s.app_id
                 WHERE a.key = ?1",
            )
            .map_err(query_err)?;
        let mut rows = stmt.query(params![app_key]).map_err(query_err)?;
        if let Some(row) = rows.next().map_err(query_err)? {
            let until: i64 = row.get(0).map_err(query_err)?;
            let raw_mode: String = row.get(1).map_err(query_err)?;
            Ok(Some((until, str_to_snooze_mode(&raw_mode))))
        } else {
            Ok(None)
        }
    }

    pub fn get_settings(&self) -> Result<AppSettings, StoreError> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM setting WHERE key = 'app_settings'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(query_err)?;

        match raw {
            Some(json) => serde_json::from_str(&json).map_err(query_err),
            None => Ok(AppSettings::default()),
        }
    }

    pub fn set_settings(&mut self, settings: &AppSettings) -> Result<(), StoreError> {
        let json = serde_json::to_string(settings).map_err(query_err)?;
        self.conn
            .execute(
                "INSERT INTO setting(key, value)
                 VALUES('app_settings', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![json],
            )
            .map_err(query_err)?;
        Ok(())
    }

    pub fn list_snoozes(&self) -> Result<Vec<SnoozedApp>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT a.key, a.name, s.until, s.mode
                 FROM snooze s
                 INNER JOIN app a ON a.id = s.app_id
                 ORDER BY a.name ASC, a.key ASC",
            )
            .map_err(query_err)?;

        let rows = stmt
            .query_map([], |row| {
                let app_key: String = row.get(0)?;
                let raw_name: String = row.get(1)?;
                let until: i64 = row.get(2)?;
                let raw_mode: String = row.get(3)?;
                let mode = str_to_snooze_mode(&raw_mode);
                let app_name = if raw_name.trim().is_empty() {
                    extract_app_name_from_key(&app_key).to_string()
                } else {
                    raw_name
                };
                let until_ts = if mode == SnoozeMode::Ignored || until == i64::MAX {
                    None
                } else {
                    Some(format_unix_utc(until))
                };
                Ok(SnoozedApp {
                    app_key,
                    app_name,
                    until_ts,
                    mode,
                })
            })
            .map_err(query_err)?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row.map_err(query_err)?);
        }
        Ok(items)
    }

    pub fn clear_snooze(&mut self, app_key: &str) -> Result<(), StoreError> {
        self.conn
            .execute(
                "DELETE FROM snooze
                 WHERE app_id IN (SELECT id FROM app WHERE key = ?1)",
                params![app_key],
            )
            .map_err(query_err)?;
        Ok(())
    }

    pub fn export_csv(&self) -> Result<String, StoreError> {
        use std::fmt::Write as _;

        let mut out = String::from(
            "kind,ts,ts_unix_s,app_key,app_name,procs,commit_bytes,private_ws_bytes,commit_total,commit_limit,phys_total,phys_avail\n",
        );

        let mut sys_stmt = self
            .conn
            .prepare_cached(
                "SELECT ts, commit_total, commit_limit, phys_total, phys_avail
                 FROM (
                     SELECT ts, commit_total, commit_limit, phys_total, phys_avail
                     FROM sys_sample
                     ORDER BY ts DESC
                     LIMIT 5000
                 )
                 ORDER BY ts ASC",
            )
            .map_err(query_err)?;
        let sys_rows = sys_stmt
            .query_map([], |row| {
                let ts_unix_s: i64 = row.get(0)?;
                let commit_total: i64 = row.get(1)?;
                let commit_limit: i64 = row.get(2)?;
                let phys_total: i64 = row.get(3)?;
                let phys_avail: i64 = row.get(4)?;
                Ok((
                    ts_unix_s,
                    commit_total,
                    commit_limit,
                    phys_total,
                    phys_avail,
                ))
            })
            .map_err(query_err)?;

        for row in sys_rows {
            let (ts_unix_s, commit_total, commit_limit, phys_total, phys_avail) =
                row.map_err(query_err)?;
            let ts = format_unix_utc(ts_unix_s);
            let _ = writeln!(
                out,
                "system,{},{ts_unix_s},,,,,,{},{},{},{}",
                csv_escape(&ts),
                i64_to_u64(commit_total),
                i64_to_u64(commit_limit),
                i64_to_u64(phys_total),
                i64_to_u64(phys_avail),
            );
        }

        let mut app_stmt = self
            .conn
            .prepare_cached(
                "SELECT ts, key, name, procs, commit_b, ws_b
                 FROM (
                     SELECT s.ts, a.key, a.name, s.procs, s.commit_b, s.ws_b
                     FROM sample s
                     INNER JOIN app a ON a.id = s.app_id
                     ORDER BY s.ts DESC, a.key ASC
                     LIMIT 20000
                 )
                 ORDER BY ts ASC, key ASC",
            )
            .map_err(query_err)?;
        let app_rows = app_stmt
            .query_map([], |row| {
                let ts_unix_s: i64 = row.get(0)?;
                let key: String = row.get(1)?;
                let name: String = row.get(2)?;
                let procs: i64 = row.get(3)?;
                let commit_b: i64 = row.get(4)?;
                let ws_b: i64 = row.get(5)?;
                Ok((ts_unix_s, key, name, procs, commit_b, ws_b))
            })
            .map_err(query_err)?;

        for row in app_rows {
            let (ts_unix_s, key, name, procs, commit_b, ws_b) = row.map_err(query_err)?;
            let ts = format_unix_utc(ts_unix_s);
            let _ = writeln!(
                out,
                "app,{},{ts_unix_s},{},{},{},{},{},,,,",
                csv_escape(&ts),
                csv_escape(&key),
                csv_escape(&name),
                i64_to_u32(procs),
                i64_to_u64(commit_b),
                i64_to_u64(ws_b),
            );
        }

        Ok(out)
    }
}

fn csv_escape(value: &str) -> String {
    let safe = if value.starts_with(['=', '+', '-', '@', '\t']) {
        format!("'{value}")
    } else {
        value.to_string()
    };
    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

fn snooze_mode_to_str(mode: SnoozeMode) -> &'static str {
    match mode {
        SnoozeMode::Snoozed => "snoozed",
        SnoozeMode::Ignored => "ignored",
    }
}

fn str_to_snooze_mode(raw: &str) -> SnoozeMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "ignore" | "ignored" => SnoozeMode::Ignored,
        _ => SnoozeMode::Snoozed,
    }
}

fn parse_unix_utc(stamp: &str) -> Option<i64> {
    let bytes = stamp.as_bytes();
    if bytes.len() != 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
        || bytes[19] != b'Z'
    {
        return None;
    }

    let year: i64 = stamp[0..4].parse().ok()?;
    let month: i64 = stamp[5..7].parse().ok()?;
    let day: i64 = stamp[8..10].parse().ok()?;
    let hour: i64 = stamp[11..13].parse().ok()?;
    let minute: i64 = stamp[14..16].parse().ok()?;
    let second: i64 = stamp[17..19].parse().ok()?;

    let y = year - if month <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m_adj = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m_adj + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;

    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

fn ensure_app_id(tx: &Transaction<'_>, app_key: &str, first_seen: i64) -> Result<i64, StoreError> {
    if let Ok(id) = tx.query_row(
        "SELECT id FROM app WHERE key = ?1",
        params![app_key],
        |row| row.get(0),
    ) {
        return Ok(id);
    }

    let name = extract_app_name_from_key(app_key);
    tx.query_row(
        "INSERT INTO app(key, name, exe_path, publisher, first_seen)
         VALUES(?1, ?2, NULL, NULL, ?3)
         ON CONFLICT(key) DO UPDATE SET name = app.name
         RETURNING id",
        params![app_key, name, first_seen],
        |row| row.get(0),
    )
    .map_err(query_err)
}

fn confidence_to_str(confidence: Confidence) -> &'static str {
    match confidence {
        Confidence::Low => "low",
        Confidence::Medium => "medium",
        Confidence::High => "high",
    }
}

fn str_to_confidence(raw: &str) -> Confidence {
    match raw.trim().to_ascii_lowercase().as_str() {
        "high" => Confidence::High,
        "medium" => Confidence::Medium,
        _ => Confidence::Low,
    }
}

fn rollup_sample_tier(
    tx: &Transaction<'_>,
    start_inclusive: i64,
    end_exclusive: i64,
    bucket_secs: i64,
) -> Result<usize, StoreError> {
    if start_inclusive >= end_exclusive || bucket_secs <= 1 {
        return Ok(0);
    }

    tx.execute_batch(
        "DROP TABLE IF EXISTS temp._rollup_sample;
         CREATE TEMP TABLE _rollup_sample(
             app_id INTEGER NOT NULL,
             ts INTEGER NOT NULL,
             procs INTEGER NOT NULL,
             commit_b INTEGER NOT NULL,
             ws_b INTEGER NOT NULL
         );",
    )
    .map_err(query_err)?;

    tx.execute(
        "INSERT INTO _rollup_sample(app_id, ts, procs, commit_b, ws_b)
         SELECT app_id,
                (ts / ?3) * ?3,
                MAX(procs),
                CAST(ROUND(AVG(commit_b)) AS INTEGER),
                CAST(ROUND(AVG(ws_b)) AS INTEGER)
         FROM sample
         WHERE ts >= ?1 AND ts < ?2
         GROUP BY app_id, (ts / ?3) * ?3
         HAVING COUNT(*) > 1 OR MAX(ts % ?3) != 0",
        params![start_inclusive, end_exclusive, bucket_secs],
    )
    .map_err(query_err)?;

    let removed = tx
        .execute(
            "DELETE FROM sample
             WHERE ts >= ?1 AND ts < ?2
               AND EXISTS (
                   SELECT 1 FROM _rollup_sample r
                   WHERE r.app_id = sample.app_id
                     AND r.ts = (sample.ts / ?3) * ?3
               )",
            params![start_inclusive, end_exclusive, bucket_secs],
        )
        .map_err(query_err)?;

    let inserted = tx
        .execute(
            "INSERT OR REPLACE INTO sample(app_id, ts, procs, commit_b, ws_b)
             SELECT app_id, ts, procs, commit_b, ws_b FROM _rollup_sample",
            [],
        )
        .map_err(query_err)?;

    tx.execute_batch("DROP TABLE IF EXISTS temp._rollup_sample;")
        .map_err(query_err)?;

    Ok(removed.saturating_sub(inserted))
}

fn rollup_sys_tier(
    tx: &Transaction<'_>,
    start_inclusive: i64,
    end_exclusive: i64,
    bucket_secs: i64,
) -> Result<(), StoreError> {
    if start_inclusive >= end_exclusive || bucket_secs <= 1 {
        return Ok(());
    }

    tx.execute_batch(
        "DROP TABLE IF EXISTS temp._rollup_sys;
         CREATE TEMP TABLE _rollup_sys(
             ts INTEGER PRIMARY KEY,
             commit_total INTEGER NOT NULL,
             commit_limit INTEGER NOT NULL,
             phys_total INTEGER NOT NULL,
             phys_avail INTEGER NOT NULL
         );",
    )
    .map_err(query_err)?;

    tx.execute(
        "INSERT INTO _rollup_sys(ts, commit_total, commit_limit, phys_total, phys_avail)
         SELECT (ts / ?3) * ?3,
                CAST(ROUND(AVG(commit_total)) AS INTEGER),
                CAST(ROUND(AVG(commit_limit)) AS INTEGER),
                CAST(ROUND(AVG(phys_total)) AS INTEGER),
                CAST(ROUND(AVG(phys_avail)) AS INTEGER)
         FROM sys_sample
         WHERE ts >= ?1 AND ts < ?2
         GROUP BY (ts / ?3) * ?3
         HAVING COUNT(*) > 1 OR MAX(ts % ?3) != 0",
        params![start_inclusive, end_exclusive, bucket_secs],
    )
    .map_err(query_err)?;

    tx.execute(
        "DELETE FROM sys_sample
         WHERE ts >= ?1 AND ts < ?2
           AND EXISTS (
               SELECT 1 FROM _rollup_sys r
               WHERE r.ts = (sys_sample.ts / ?3) * ?3
           )",
        params![start_inclusive, end_exclusive, bucket_secs],
    )
    .map_err(query_err)?;

    tx.execute(
        "INSERT OR REPLACE INTO sys_sample(ts, commit_total, commit_limit, phys_total, phys_avail)
         SELECT ts, commit_total, commit_limit, phys_total, phys_avail FROM _rollup_sys",
        [],
    )
    .map_err(query_err)?;

    tx.execute_batch("DROP TABLE IF EXISTS temp._rollup_sys;")
        .map_err(query_err)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use ra_core::{AccessLevel, AppGroup, AppTrend};

    use super::*;

    struct TempDb {
        dir: PathBuf,
        path: PathBuf,
    }

    impl TempDb {
        fn new(name: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock should be after unix epoch")
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "tidemark_store_test_{name}_{}_{}",
                std::process::id(),
                nanos
            ));
            let path = dir.join("data.db");
            Self { dir, path }
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn make_batch(ts_unix_s: i64, commit_bytes: u64, ws_bytes: u64, procs: u32) -> SnapshotBatch {
        let app = GroupedAppSnapshot {
            group: AppGroup {
                key: r"c:\apps\demo.exe|demo inc.".to_string(),
                name: "demo.exe".to_string(),
                proc_count: procs,
                commit_bytes,
                private_ws_bytes: ws_bytes,
                trend: AppTrend::Learning,
                is_foreground: false,
                protected: false,
                access: AccessLevel::Full,
                sparkline: Vec::new(),
                delta_1h_bytes: None,
            },
            exe_path: Some(r"C:\Apps\demo.exe".to_string()),
            publisher: Some("Demo Inc.".to_string()),
        };

        SnapshotBatch {
            ts_unix_s,
            system: SystemMemory {
                phys_total: 16_000,
                phys_avail: 8_000,
                commit_total: commit_bytes.saturating_mul(2),
                commit_limit: 32_000,
                high_water_commit: commit_bytes.saturating_mul(2),
            },
            apps: vec![app],
        }
    }

    #[test]
    fn schema_contains_expected_tables_and_wal_pragma() {
        assert_eq!(SCHEMA_VERSION, 2);
        assert!(SCHEMA_SQL.contains("PRAGMA journal_mode=WAL;"));
        for table in [
            "app(",
            "sample(",
            "sys_sample(",
            "alert(",
            "snooze(",
            "setting(",
        ] {
            assert!(
                SCHEMA_SQL.contains(table),
                "schema should contain table definition `{table}`"
            );
        }
    }

    #[test]
    fn migrations_are_idempotent_and_set_wal_mode() {
        let temp = TempDb::new("wal");
        {
            let store = Store::open(&temp.path).expect("first open should succeed");
            assert_eq!(store.user_version().expect("user_version"), 2);
            assert_eq!(
                store
                    .journal_mode()
                    .expect("journal_mode")
                    .to_ascii_lowercase(),
                "wal"
            );
        }

        let reopened = Store::open(&temp.path).expect("reopen should be idempotent");
        assert_eq!(reopened.user_version().expect("user_version"), 2);
    }

    #[test]
    fn records_batches_and_queries_app_and_system_history() {
        let temp = TempDb::new("history");
        let mut store = Store::open(&temp.path).expect("open store");
        let key = r"c:\apps\demo.exe|demo inc.";

        let batches = vec![
            make_batch(1_760_000_000, 1_000, 800, 2),
            make_batch(1_760_000_010, 1_500, 1_100, 3),
        ];
        store.record_batches(&batches).expect("record batches");

        let history = store
            .get_app_history(key, 1_760_000_000, 1_760_000_020)
            .expect("query app history");
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].ts_unix_s, 1_760_000_000);
        assert_eq!(history[0].commit_bytes, 1_000);
        assert_eq!(history[1].procs, 3);
        assert_eq!(history[1].private_ws_bytes, 1_100);

        let sys_history = store
            .get_system_history(1_760_000_000, 1_760_000_020)
            .expect("query sys history");
        assert_eq!(sys_history.len(), 2);
        assert_eq!(sys_history[1].commit_total, 3_000);
        assert_eq!(
            store
                .latest_high_water_commit(1_760_000_000)
                .expect("high water"),
            3_000
        );
    }

    #[test]
    fn retention_downsamples_tiers_and_prunes_expired_rows() {
        let mut store = Store::open_in_memory().expect("in-memory store");
        let key = r"c:\apps\demo.exe|demo inc.";
        let now: i64 = 1_760_000_000;

        let mut batches = Vec::new();
        // Expired (> 14 days old)
        batches.push(make_batch(now - 15 * 86_400, 100, 100, 1));
        // 5-minute tier (2 days ago): two samples inside one 300s bucket
        let t_5m_base = ((now - 2 * 86_400) / 300) * 300;
        batches.push(make_batch(t_5m_base + 10, 1_000, 800, 1));
        batches.push(make_batch(t_5m_base + 70, 2_000, 1_200, 4));
        // 1-minute tier (2 hours ago): six samples inside one 60s bucket
        let t_1m_base = ((now - 7_200) / 60) * 60;
        for offset in [0, 10, 20, 30, 40, 50] {
            batches.push(make_batch(t_1m_base + offset, 3_000, 2_000, 2));
        }
        // Raw 10s tier (last 1 hour): kept untouched
        batches.push(make_batch(now - 20, 4_000, 3_000, 2));
        batches.push(make_batch(now - 10, 4_500, 3_200, 2));

        store.record_batches(&batches).expect("seed batches");

        let report = store
            .apply_retention(now, DEFAULT_RETENTION_DAYS)
            .expect("apply retention");
        assert_eq!(report.samples_deleted, 1);
        assert_eq!(report.sys_samples_deleted, 1);
        assert_eq!(report.samples_rolled_1m, 5);
        assert_eq!(report.samples_rolled_5m, 1);

        let all = store
            .get_app_history(key, 0, now + 10)
            .expect("query full retained history");
        assert_eq!(all.len(), 4);
        assert_eq!(all[0].ts_unix_s, t_5m_base);
        assert_eq!(all[0].procs, 4);
        assert_eq!(all[0].commit_bytes, 1_500);
        assert_eq!(all[1].ts_unix_s, t_1m_base);
        assert_eq!(all[2].ts_unix_s, now - 20);
        assert_eq!(all[3].ts_unix_s, now - 10);
    }

    #[test]
    fn wipe_all_clears_tables_and_vacuums() {
        let temp = TempDb::new("wipe");
        let mut store = Store::open(&temp.path).expect("open store");
        store
            .record_batches(&[make_batch(1_760_000_000, 1_000, 800, 1)])
            .expect("record batch");

        store.wipe_all().expect("wipe all");
        let history = store
            .get_app_history(r"c:\apps\demo.exe|demo inc.", 0, i64::MAX)
            .expect("query after wipe");
        assert!(history.is_empty());
        assert_eq!(store.latest_high_water_commit(0).expect("high water"), 0);
    }

    #[test]
    fn persists_alerts_cooldowns_and_snooze_ignore_and_wipes_them() {
        let mut store = Store::open_in_memory().expect("in-memory store");
        let app_key = r"c:\apps\demo.exe|demo inc.";
        let alert = LeakAlert {
            id: "alert-demo-1".to_string(),
            app_key: app_key.to_string(),
            since: "2026-12-02T00:00:00Z".to_string(),
            slope_bytes_per_hour: 100_000_000.0,
            growth_bytes: 200_000_000,
            window_minutes: 120,
            confidence: Confidence::High,
            rule_id: "sustained-background-leak-v1".to_string(),
        };

        store
            .upsert_alert(&alert, 1_760_007_200, "active")
            .expect("upsert alert");
        let active = store.list_active_alerts().expect("list active");
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].id, "alert-demo-1");
        assert_eq!(active[0].since, "2026-12-02T00:00:00Z");
        assert_eq!(active[0].growth_bytes, 200_000_000);
        assert_eq!(active[0].window_minutes, 120);
        assert_eq!(active[0].confidence, Confidence::High);
        assert_eq!(store.count_alerts_since(1_760_000_000).expect("count"), 1);
        assert_eq!(
            store
                .last_alert_time_for_app(app_key)
                .expect("last alert time"),
            Some(1_760_007_200)
        );

        store
            .set_snooze(app_key, 1_760_010_800, SnoozeMode::Snoozed)
            .expect("set snooze");
        assert!(store
            .list_active_alerts()
            .expect("list active after snooze")
            .is_empty());
        assert_eq!(
            store.get_snooze_for_app(app_key).expect("get snooze"),
            Some((1_760_010_800, SnoozeMode::Snoozed))
        );

        store
            .set_snooze(app_key, i64::MAX, SnoozeMode::Ignored)
            .expect("set ignore");
        assert_eq!(
            store.get_snooze_for_app(app_key).expect("get ignore"),
            Some((i64::MAX, SnoozeMode::Ignored))
        );

        store.wipe_all().expect("wipe all");
        assert_eq!(store.count_alerts_since(0).expect("count after wipe"), 0);
        assert_eq!(
            store
                .get_snooze_for_app(app_key)
                .expect("snooze after wipe"),
            None
        );
    }

    #[test]
    fn persists_settings_and_manages_snooze_list() {
        let mut store = Store::open_in_memory().expect("in-memory store");
        let defaults = store.get_settings().expect("default settings");
        assert_eq!(defaults, AppSettings::default());
        assert_eq!(defaults.retention_days, 14);
        assert_eq!(defaults.sensitivity, ra_core::Sensitivity::Balanced);

        let updated = AppSettings {
            onboarding_completed: true,
            start_with_windows: true,
            reduce_transparency: true,
            expert_mode: true,
            sensitivity: ra_core::Sensitivity::Sensitive,
            retention_days: 30,
            alert_sound: true,
            weekly_digest: true,
        };
        store.set_settings(&updated).expect("set settings");
        assert_eq!(store.get_settings().expect("read back settings"), updated);

        let app_a = r"c:\apps\alpha.exe|acme";
        let app_b = r"c:\apps\beta.exe|acme";
        store
            .set_snooze(app_a, 1_760_010_800, SnoozeMode::Snoozed)
            .expect("snooze alpha");
        store
            .set_snooze(app_b, i64::MAX, SnoozeMode::Ignored)
            .expect("ignore beta");

        let list = store.list_snoozes().expect("list snoozes");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].app_key, app_a);
        assert_eq!(list[0].mode, SnoozeMode::Snoozed);
        assert_eq!(list[0].until_ts.as_deref(), Some("2025-10-09T11:53:20Z"));
        assert_eq!(list[1].app_key, app_b);
        assert_eq!(list[1].mode, SnoozeMode::Ignored);
        assert_eq!(list[1].until_ts, None);

        store.clear_snooze(app_a).expect("clear snooze alpha");
        let after_clear = store.list_snoozes().expect("list after clear");
        assert_eq!(after_clear.len(), 1);
        assert_eq!(after_clear[0].app_key, app_b);
    }

    #[test]
    fn migrates_v1_schema_and_avoids_double_averaging_on_repeated_retention() {
        let temp = TempDb::new("v1_migrate");
        fs::create_dir_all(&temp.dir).expect("create temp dir");
        {
            let conn = Connection::open(&temp.path).expect("open raw v1 conn");
            conn.execute_batch(
                "PRAGMA user_version=1;
                 CREATE TABLE app(id INTEGER PRIMARY KEY, key TEXT UNIQUE, name TEXT, exe_path TEXT, publisher TEXT, first_seen INTEGER);
                 CREATE TABLE sample(app_id INTEGER, ts INTEGER, procs INTEGER, commit_b INTEGER, ws_b INTEGER, PRIMARY KEY(app_id, ts)) WITHOUT ROWID;
                 CREATE TABLE sys_sample(ts INTEGER PRIMARY KEY, commit_total INTEGER, commit_limit INTEGER, phys_total INTEGER, phys_avail INTEGER);
                 CREATE TABLE alert(id TEXT PRIMARY KEY, app_id INTEGER, rule_id TEXT, raised_at INTEGER, resolved_at INTEGER, slope_bph REAL, confidence TEXT, state TEXT);
                 CREATE TABLE snooze(app_id INTEGER PRIMARY KEY, until INTEGER, mode TEXT);
                 CREATE TABLE setting(key TEXT PRIMARY KEY, value TEXT);
                 INSERT INTO app(id, key, name, first_seen) VALUES(1, 'c:\\apps\\legacy.exe', 'legacy.exe', 1760000000);
                 INSERT INTO snooze(app_id, until, mode) VALUES(1, 9223372036854775807, 'ignore');",
            )
            .expect("seed v1 schema");
        }

        let mut store = Store::open(&temp.path).expect("migrate v1 -> v2");
        assert_eq!(store.user_version().expect("user_version"), 2);
        let snoozes = store.list_snoozes().expect("legacy ignore normalized");
        assert_eq!(snoozes.len(), 1);
        assert_eq!(snoozes[0].mode, SnoozeMode::Ignored);
        assert_eq!(store.earliest_system_sample_ts().expect("min ts"), None);

        // Repeated retention passes must not re-average an existing bucket with a new sample.
        let base_bucket = 1_759_800_000_i64;
        store
            .record_batches(&[
                make_batch(base_bucket + 10, 1_000, 1_000, 1),
                make_batch(base_bucket + 20, 1_000, 1_000, 1),
                make_batch(base_bucket + 30, 1_000, 1_000, 1),
                make_batch(base_bucket + 40, 1_000, 1_000, 1),
                make_batch(base_bucket + 50, 1_000, 1_000, 1),
            ])
            .expect("seed rolled bucket");
        store
            .apply_retention(base_bucket + 90_000, 14)
            .expect("first retention");
        store
            .apply_retention(base_bucket + 90_300, 14)
            .expect("second retention idempotent");
        let pts = store
            .get_app_history(r"c:\apps\demo.exe|demo inc.", 0, i64::MAX)
            .expect("retained");
        assert_eq!(pts.len(), 1);
        assert_eq!(pts[0].ts_unix_s, base_bucket);
        assert_eq!(pts[0].commit_bytes, 1_000);
    }

    #[test]
    fn exports_csv_with_system_and_app_samples() {
        let mut store = Store::open_in_memory().expect("in-memory store");
        let mut batch = make_batch(1_760_000_000, 1_000, 800, 2);
        batch.apps[0].group.name = "Demo, \"Quoted\" App".to_string();
        store.record_batches(&[batch]).expect("record batch");

        let csv = store.export_csv().expect("export csv");
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines[0],
            "kind,ts,ts_unix_s,app_key,app_name,procs,commit_bytes,private_ws_bytes,commit_total,commit_limit,phys_total,phys_avail"
        );
        assert!(lines[1].starts_with("system,"));
        assert!(lines[1].ends_with(",2000,32000,16000,8000"));
        assert!(lines[2].starts_with("app,"));
        assert!(lines[2].contains("\"Demo, \"\"Quoted\"\" App\""));
        assert!(lines[2].contains(",2,1000,800,,,,"));
    }

    #[test]
    fn computes_1h_baselines_3day_median_baseline_and_setting_i64() {
        let mut store = Store::open_in_memory().expect("in-memory store");
        let app_key = r"c:\apps\demo.exe|demo inc.";
        let base_ts = 1_760_000_000_i64;

        // Only 2 days of samples -> baseline must return None
        let mut batches = Vec::new();
        for i in 0..25_i64 {
            batches.push(make_batch(
                base_ts + i * 7_200,
                (100 + i as u64) * 1024 * 1024,
                50,
                1,
            ));
        }
        store.record_batches(&batches).expect("seed 2 days");
        assert!(store
            .get_app_baseline(app_key, base_ts, base_ts + 25 * 7_200)
            .expect("baseline <3d")
            .is_none());

        // Add samples extending span beyond 3 full days (4 days total)
        let mut extra = Vec::new();
        for i in 25..49_i64 {
            extra.push(make_batch(base_ts + i * 7_200, 200 * 1024 * 1024, 80, 1));
        }
        store.record_batches(&extra).expect("seed 4 days");

        let baseline = store
            .get_app_baseline(app_key, base_ts, base_ts + 49 * 7_200)
            .expect("baseline >=3d")
            .expect("expected Some baseline");
        assert_eq!(baseline.app_key, app_key);
        assert!(baseline.sample_days >= 3);
        assert_eq!(baseline.sample_count, 49);
        assert!(baseline.typical_commit_bytes >= 120 * 1024 * 1024);

        let baselines_1h = store
            .get_app_commit_baselines_1h(base_ts, base_ts + 3_600)
            .expect("1h baselines");
        assert_eq!(baselines_1h.get(app_key).copied(), Some(100 * 1024 * 1024));

        assert_eq!(
            store.get_setting_i64("last_weekly_digest_ts").expect("get"),
            None
        );
        store
            .set_setting_i64("last_weekly_digest_ts", base_ts)
            .expect("set");
        assert_eq!(
            store.get_setting_i64("last_weekly_digest_ts").expect("get"),
            Some(base_ts)
        );
    }
}
