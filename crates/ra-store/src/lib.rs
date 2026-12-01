use thiserror::Error;

pub const SCHEMA_VERSION: u32 = 1;

pub const SCHEMA_SQL: &str = r#"
PRAGMA journal_mode=WAL;
PRAGMA synchronous=NORMAL;
PRAGMA user_version=1;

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
    state TEXT
);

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
    #[error("query failed: {0}")]
    Query(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_contains_expected_tables_and_wal_pragma() {
        assert_eq!(SCHEMA_VERSION, 1);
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
}
