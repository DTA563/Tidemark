#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;

use engine::{resolve_db_path, Engine, DEFAULT_TOP_LIMIT, MAX_TOP_LIMIT};
use ra_core::{AppHistory, HistoryRange, LeakAlert, Pulse};

const MAX_APP_KEY_LEN: usize = 512;
const MAX_SNOOZE_MINUTES: u32 = 43_200;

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

fn validate_snooze_minutes(minutes: u32) -> Result<u32, String> {
    if minutes == 0 || minutes > MAX_SNOOZE_MINUTES {
        return Err(format!(
            "minutes must be between 1 and {MAX_SNOOZE_MINUTES}"
        ));
    }
    Ok(minutes)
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

#[tauri::command]
fn list_alerts(state: tauri::State<'_, Engine>) -> Result<Vec<LeakAlert>, String> {
    state.list_alerts()
}

#[tauri::command]
fn snooze(state: tauri::State<'_, Engine>, app_key: String, minutes: u32) -> Result<(), String> {
    let validated_key = validate_app_key(&app_key)?;
    let validated_minutes = validate_snooze_minutes(minutes)?;
    state.snooze(&validated_key, validated_minutes)
}

#[tauri::command]
fn ignore(state: tauri::State<'_, Engine>, app_key: String) -> Result<(), String> {
    let validated_key = validate_app_key(&app_key)?;
    state.ignore(&validated_key)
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
        .invoke_handler(tauri::generate_handler![
            get_pulse,
            get_history,
            list_alerts,
            snooze,
            ignore
        ])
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
        AccessLevel, AppTrend, PlatformError, ProcessSample, ProcessSource, PulseLevel,
        SystemMemory, SystemSnapshot,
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

    struct LeakingSequenceSource {
        tick: Arc<Mutex<i64>>,
    }

    impl ProcessSource for LeakingSequenceSource {
        fn sample(&mut self) -> Result<SystemSnapshot, PlatformError> {
            let mut guard = self.tick.lock().expect("tick mutex");
            let current = *guard;
            *guard += 1;

            let mb = 1024 * 1024_u64;
            let commit = (100_u64.saturating_add((current as u64) * 10)).saturating_mul(mb);
            Ok(SystemSnapshot {
                ts_unix_s: 1_760_000_000 + current * 300,
                system: SystemMemory {
                    phys_total: 16_000 * mb,
                    phys_avail: 8_000 * mb,
                    commit_total: commit,
                    commit_limit: 24_000 * mb,
                    high_water_commit: commit,
                },
                processes: vec![ProcessSample {
                    pid: 100,
                    name: "leaky_demo.exe".to_string(),
                    exe_path: Some(r"C:\Apps\leaky_demo.exe".to_string()),
                    publisher: Some("Demo Inc.".to_string()),
                    commit_bytes: commit,
                    private_ws_bytes: (commit * 9) / 10,
                    is_foreground: false,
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
    fn validates_snooze_minutes() {
        assert_eq!(validate_snooze_minutes(1), Ok(1));
        assert_eq!(validate_snooze_minutes(60), Ok(60));
        assert_eq!(
            validate_snooze_minutes(MAX_SNOOZE_MINUTES),
            Ok(MAX_SNOOZE_MINUTES)
        );
        assert!(validate_snooze_minutes(0).is_err());
        assert!(validate_snooze_minutes(MAX_SNOOZE_MINUTES + 1).is_err());
    }

    #[test]
    fn engine_persists_and_serves_pulse_and_history() {
        let temp = TempDbDir::new("engine");
        let tick = Arc::new(Mutex::new(0));
        let engine = Engine::start_with_source(
            LeakingSequenceSource {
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
        assert_eq!(pulse.top[0].key, r"c:\apps\leaky_demo.exe|demo inc.");
        assert!(pulse.system.high_water_commit >= 100 * 1024 * 1024);

        let history = engine
            .history(r"c:\apps\leaky_demo.exe|demo inc.", HistoryRange::Hour1)
            .expect("history query should succeed");
        assert!(!history.points.is_empty());
        assert!(history
            .points
            .windows(2)
            .all(|pair| pair[0].ts_unix_s < pair[1].ts_unix_s));

        drop(engine);
        assert!(temp.path.exists());
    }

    #[test]
    fn engine_detects_synthetic_leak_and_respects_snooze_and_ignore() {
        let temp = TempDbDir::new("leak_alerts");
        let tick = Arc::new(Mutex::new(0));
        let key = r"c:\apps\leaky_demo.exe|demo inc.";

        let engine = Engine::start_with_source(
            LeakingSequenceSource {
                tick: Arc::clone(&tick),
            },
            &temp.path,
            Duration::from_millis(5),
            5,
        )
        .expect("engine should start");

        let mut detected = Vec::new();
        for _ in 0..40 {
            thread::sleep(Duration::from_millis(20));
            let alerts = engine.list_alerts().expect("list_alerts");
            if !alerts.is_empty() {
                detected = alerts;
                break;
            }
        }
        assert!(
            !detected.is_empty(),
            "engine should raise a LeakAlert on sustained +120 MB/h background growth"
        );
        assert_eq!(detected[0].app_key, key);

        let attn_pulse = engine.pulse(10).expect("pulse");
        assert_eq!(attn_pulse.level, PulseLevel::Attention);
        assert_eq!(attn_pulse.top[0].trend, AppTrend::Rising);
        assert!(attn_pulse.sentence.contains("leaky_demo.exe"));

        engine.snooze(key, 60).expect("snooze should succeed");
        assert!(engine
            .list_alerts()
            .expect("alerts after snooze")
            .is_empty());
        let post_snooze_pulse = engine.pulse(10).expect("pulse after snooze");
        assert_ne!(post_snooze_pulse.level, PulseLevel::Attention);

        engine.ignore(key).expect("ignore should succeed");
        assert!(engine
            .list_alerts()
            .expect("alerts after ignore")
            .is_empty());
    }
}
