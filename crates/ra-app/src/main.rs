#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;

use engine::{resolve_db_path, Engine, DEFAULT_TOP_LIMIT, MAX_TOP_LIMIT};
use ra_core::{AppHistory, HistoryRange, Pulse};

const MAX_APP_KEY_LEN: usize = 512;

fn validate_limit(limit: Option<usize>) -> Result<usize, String> {
    let value = limit.unwrap_or(DEFAULT_TOP_LIMIT);
    if value == 0 || value > MAX_TOP_LIMIT {
        return Err(format!("limit must be between 1 and {MAX_TOP_LIMIT}"));
    }
    Ok(value)
}

fn validate_app_key(app_key: &str) -> Result<String, String> {
    let trimmed = app_key.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_APP_KEY_LEN
        || trimmed.chars().any(char::is_control)
    {
        return Err(format!(
            "appKey must be 1..={MAX_APP_KEY_LEN} non-control characters"
        ));
    }
    Ok(trimmed.to_string())
}

#[tauri::command]
fn get_pulse(state: tauri::State<'_, Engine>, limit: Option<usize>) -> Result<Pulse, String> {
    let limit = validate_limit(limit)?;
    state.pulse(limit)
}

#[tauri::command]
fn get_history(
    state: tauri::State<'_, Engine>,
    app_key: String,
    range: HistoryRange,
) -> Result<AppHistory, String> {
    let validated_key = validate_app_key(&app_key)?;
    state.history(&validated_key, range)
}

fn main() {
    let db_path = resolve_db_path();
    let engine = match Engine::start(&db_path) {
        Ok(engine) => engine,
        Err(err) => {
            eprintln!("Tidemark failed to initialize memory engine: {err}");
            std::process::exit(1);
        }
    };

    let app = tauri::Builder::default()
        .manage(engine)
        .invoke_handler(tauri::generate_handler![get_pulse, get_history])
        .run(tauri::generate_context!());

    if let Err(err) = app {
        eprintln!("Tidemark failed to start: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use ra_core::{
        AccessLevel, PlatformError, ProcessSample, ProcessSource, SystemMemory, SystemSnapshot,
    };

    use super::*;

    struct TempDbDir {
        dir: PathBuf,
        path: PathBuf,
    }

    impl TempDbDir {
        fn new(name: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock should be after unix epoch")
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "tidemark_app_test_{name}_{}_{}",
                std::process::id(),
                nanos
            ));
            let path = dir.join("data.db");
            Self { dir, path }
        }
    }

    impl Drop for TempDbDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    struct SequenceSource {
        tick: Arc<Mutex<i64>>,
    }

    impl ProcessSource for SequenceSource {
        fn sample(&mut self) -> Result<SystemSnapshot, PlatformError> {
            let mut guard = self.tick.lock().expect("tick mutex");
            let current = *guard;
            *guard += 1;

            let commit = 100_000_u64.saturating_add((current as u64) * 10_000);
            Ok(SystemSnapshot {
                ts_unix_s: 1_760_000_000 + current * 10,
                system: SystemMemory {
                    phys_total: 16_000_000_000,
                    phys_avail: 8_000_000_000,
                    commit_total: commit,
                    commit_limit: 24_000_000_000,
                    high_water_commit: commit,
                },
                processes: vec![ProcessSample {
                    pid: 100,
                    name: "demo.exe".to_string(),
                    exe_path: Some(r"C:\Apps\demo.exe".to_string()),
                    publisher: Some("Demo Inc.".to_string()),
                    commit_bytes: commit,
                    private_ws_bytes: commit / 2,
                    is_foreground: true,
                    access: AccessLevel::Full,
                }],
            })
        }
    }

    #[test]
    fn validates_top_limit_bounds() {
        assert_eq!(validate_limit(None), Ok(DEFAULT_TOP_LIMIT));
        assert_eq!(validate_limit(Some(25)), Ok(25));
        assert!(validate_limit(Some(0)).is_err());
        assert!(validate_limit(Some(MAX_TOP_LIMIT + 1)).is_err());
    }

    #[test]
    fn validates_app_key_bounds() {
        assert_eq!(
            validate_app_key("  chrome.exe  "),
            Ok("chrome.exe".to_string())
        );
        assert!(validate_app_key("   ").is_err());
        assert!(validate_app_key("bad\nkey").is_err());
        let oversized = "a".repeat(MAX_APP_KEY_LEN + 1);
        assert!(validate_app_key(&oversized).is_err());
    }

    #[test]
    fn engine_persists_and_serves_pulse_and_history() {
        let temp = TempDbDir::new("engine");
        let tick = Arc::new(Mutex::new(0));
        let engine = Engine::start_with_source(
            SequenceSource {
                tick: Arc::clone(&tick),
            },
            &temp.path,
            Duration::from_millis(15),
            2,
        )
        .expect("engine should initialize with temp SQLite db");

        thread::sleep(Duration::from_millis(90));

        let pulse = engine.pulse(10).expect("pulse should succeed");
        assert_eq!(pulse.top.len(), 1);
        assert_eq!(pulse.top[0].key, r"c:\apps\demo.exe|demo inc.");
        assert!(pulse.top[0].is_foreground);
        assert!(pulse.system.high_water_commit >= 100_000);

        let history = engine
            .history(r"c:\apps\demo.exe|demo inc.", HistoryRange::Hour1)
            .expect("history query should succeed");
        assert!(!history.points.is_empty());
        assert_eq!(history.points[0].commit_bytes, 100_000);
        assert!(history
            .points
            .windows(2)
            .all(|pair| pair[0].ts_unix_s < pair[1].ts_unix_s));

        drop(engine);
        assert!(temp.path.exists());
    }
}
