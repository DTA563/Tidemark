#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use engine::{resolve_db_path, Engine, EventSink, DEFAULT_TOP_LIMIT, MAX_TOP_LIMIT};
use ra_core::{AppHistory, AppSettings, HistoryRange, LeakAlert, Pulse, SnoozedApp, SystemHistory};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

const MAX_APP_KEY_LEN: usize = 512;
const MAX_SNOOZE_MINUTES: u32 = 43_200;
const MIN_RETENTION_DAYS: u32 = 1;
const MAX_RETENTION_DAYS: u32 = 90;

struct DeferredTauriEventSink {
    app: Mutex<Option<AppHandle>>,
}

impl DeferredTauriEventSink {
    fn new() -> Self {
        Self {
            app: Mutex::new(None),
        }
    }

    fn set_app(&self, handle: AppHandle) {
        if let Ok(mut guard) = self.app.lock() {
            *guard = Some(handle);
        }
    }

    fn emit_if_main_visible<S: serde::Serialize + Clone>(&self, event: &str, payload: &S) {
        let handle = self.app.lock().ok().and_then(|guard| guard.clone());
        let Some(app) = handle else {
            return;
        };
        if let Some(window) = app.get_webview_window("main") {
            if window.is_visible().ok() == Some(true) {
                let _ = window.emit(event, payload);
            }
        }
    }
}

impl EventSink for DeferredTauriEventSink {
    fn emit_pulse(&self, pulse: &Pulse) {
        self.emit_if_main_visible("pulse", pulse);
    }

    fn emit_alert(&self, alert: &LeakAlert) {
        self.emit_if_main_visible("alert", alert);
    }
}

struct TrayState {
    pause_item: MenuItem<tauri::Wry>,
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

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

fn validate_settings(settings: &AppSettings) -> Result<(), String> {
    if !(MIN_RETENTION_DAYS..=MAX_RETENTION_DAYS).contains(&settings.retention_days) {
        return Err(format!(
            "retentionDays must be between {MIN_RETENTION_DAYS} and {MAX_RETENTION_DAYS}"
        ));
    }
    Ok(())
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
fn get_system_history(
    state: tauri::State<'_, Engine>,
    range: HistoryRange,
) -> Result<SystemHistory, String> {
    state.system_history(range)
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

#[tauri::command]
fn list_snoozes(state: tauri::State<'_, Engine>) -> Result<Vec<SnoozedApp>, String> {
    state.list_snoozes()
}

#[tauri::command]
fn clear_snooze(state: tauri::State<'_, Engine>, app_key: String) -> Result<(), String> {
    let validated_key = validate_app_key(&app_key)?;
    state.clear_snooze(&validated_key)
}

#[tauri::command]
fn get_settings(state: tauri::State<'_, Engine>) -> Result<AppSettings, String> {
    state.get_settings()
}

#[tauri::command]
fn set_settings(state: tauri::State<'_, Engine>, settings: AppSettings) -> Result<(), String> {
    validate_settings(&settings)?;
    state.set_settings(settings)
}

#[tauri::command]
fn export_csv(state: tauri::State<'_, Engine>) -> Result<String, String> {
    state.export_csv()
}

#[tauri::command]
fn wipe_data(state: tauri::State<'_, Engine>) -> Result<(), String> {
    state.wipe_data()
}

#[tauri::command]
fn set_paused(app: AppHandle, state: tauri::State<'_, Engine>, paused: bool) -> Result<(), String> {
    state.set_paused(paused)?;
    if let Some(tray) = app.try_state::<TrayState>() {
        let label = if paused { "Resume" } else { "Pause 1 h" };
        let _ = tray.pause_item.set_text(label);
    }
    Ok(())
}

#[tauri::command]
fn is_paused(state: tauri::State<'_, Engine>) -> Result<bool, String> {
    state.is_paused()
}

fn main() {
    let db_path = resolve_db_path();
    let event_sink = Arc::new(DeferredTauriEventSink::new());
    let engine = match Engine::start_with_sink(&db_path, event_sink.clone()) {
        Ok(engine) => engine,
        Err(err) => {
            eprintln!("Tidemark failed to initialize memory engine: {err}");
            std::process::exit(1);
        }
    };

    let setup_sink = Arc::clone(&event_sink);
    let app = tauri::Builder::default()
        .manage(engine)
        .setup(move |app| {
            setup_sink.set_app(app.handle().clone());

            let open_item = MenuItem::with_id(app, "open", "Open Tidemark", true, None::<&str>)?;
            let pause_item =
                MenuItem::with_id(app, "toggle_pause", "Pause 1 h", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_item, &pause_item, &quit_item])?;

            app.manage(TrayState {
                pause_item: pause_item.clone(),
            });

            let mut tray_builder = TrayIconBuilder::new()
                .tooltip("Tidemark")
                .menu(&menu)
                .show_menu_on_left_click(false);
            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            } else if let Ok(icon) =
                tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))
            {
                tray_builder = tray_builder.icon(icon);
            }

            let pause_item_for_menu = pause_item;
            tray_builder
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "open" => show_main_window(app),
                    "toggle_pause" => {
                        if let Some(engine) = app.try_state::<Engine>() {
                            let currently_paused = engine.is_paused().unwrap_or(false);
                            if currently_paused {
                                if engine.set_paused(false).is_ok() {
                                    let _ = pause_item_for_menu.set_text("Pause 1 h");
                                }
                            } else if engine.pause_for(Duration::from_secs(3_600)).is_ok() {
                                let _ = pause_item_for_menu.set_text("Resume");
                            }
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_pulse,
            get_history,
            get_system_history,
            list_alerts,
            snooze,
            ignore,
            list_snoozes,
            clear_snooze,
            get_settings,
            set_settings,
            export_csv,
            wipe_data,
            set_paused,
            is_paused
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

    #[test]
    fn validates_settings_retention_bounds() {
        let valid_min = AppSettings {
            retention_days: MIN_RETENTION_DAYS,
            ..AppSettings::default()
        };
        let valid_max = AppSettings {
            retention_days: MAX_RETENTION_DAYS,
            ..AppSettings::default()
        };
        let invalid_zero = AppSettings {
            retention_days: 0,
            ..AppSettings::default()
        };
        let invalid_over = AppSettings {
            retention_days: MAX_RETENTION_DAYS + 1,
            ..AppSettings::default()
        };

        assert!(validate_settings(&valid_min).is_ok());
        assert!(validate_settings(&valid_max).is_ok());
        assert!(validate_settings(&invalid_zero).is_err());
        assert!(validate_settings(&invalid_over).is_err());
    }

    struct RecordingSink {
        pulses: Mutex<Vec<Pulse>>,
        alerts: Mutex<Vec<LeakAlert>>,
    }

    impl RecordingSink {
        fn new() -> Self {
            Self {
                pulses: Mutex::new(Vec::new()),
                alerts: Mutex::new(Vec::new()),
            }
        }
    }

    impl EventSink for RecordingSink {
        fn emit_pulse(&self, pulse: &Pulse) {
            if let Ok(mut guard) = self.pulses.lock() {
                guard.push(pulse.clone());
            }
        }

        fn emit_alert(&self, alert: &LeakAlert) {
            if let Ok(mut guard) = self.alerts.lock() {
                guard.push(alert.clone());
            }
        }
    }

    #[test]
    fn engine_handles_system_history_settings_snoozes_csv_pause_and_wipe() {
        let temp = TempDbDir::new("full_engine");
        let tick = Arc::new(Mutex::new(0));
        let sink = Arc::new(RecordingSink::new());
        let key = r"c:\apps\leaky_demo.exe|demo inc.";

        let engine = Engine::start_with_source_and_sink(
            LeakingSequenceSource {
                tick: Arc::clone(&tick),
            },
            &temp.path,
            Duration::from_millis(10),
            2,
            sink.clone(),
        )
        .expect("engine should start");

        thread::sleep(Duration::from_millis(80));

        let sys_hist = engine
            .system_history(HistoryRange::Hours6)
            .expect("system history");
        assert_eq!(sys_hist.range, HistoryRange::Hours6);
        assert!(!sys_hist.points.is_empty());

        let pulse_count = sink.pulses.lock().expect("pulses").len();
        assert!(pulse_count > 0, "expected pulse events from sampler ticks");

        let defaults = engine.get_settings().expect("default settings");
        assert_eq!(defaults, AppSettings::default());

        let updated = AppSettings {
            onboarding_completed: true,
            start_with_windows: false,
            reduce_transparency: true,
            expert_mode: true,
            sensitivity: ra_core::Sensitivity::Calm,
            retention_days: 30,
        };
        engine.set_settings(updated.clone()).expect("set settings");
        assert_eq!(engine.get_settings().expect("read settings"), updated);

        engine.snooze(key, 60).expect("snooze");
        let snoozes = engine.list_snoozes().expect("list snoozes");
        assert_eq!(snoozes.len(), 1);
        assert_eq!(snoozes[0].app_key, key);
        assert_eq!(snoozes[0].mode, "snooze");

        engine.clear_snooze(key).expect("clear snooze");
        assert!(engine.list_snoozes().expect("empty snoozes").is_empty());

        let csv = engine.export_csv().expect("export csv");
        assert!(csv.starts_with("kind,ts,ts_unix_s,"));
        assert!(csv.contains("system,"));
        assert!(csv.contains("app,"));

        assert!(!engine.is_paused().expect("initially unpaused"));
        engine.set_paused(true).expect("pause");
        assert!(engine.is_paused().expect("paused"));
        let ticks_at_pause = *tick.lock().expect("tick");
        thread::sleep(Duration::from_millis(50));
        let ticks_after_pause = *tick.lock().expect("tick");
        assert_eq!(ticks_at_pause, ticks_after_pause);

        engine.set_paused(false).expect("resume");
        assert!(!engine.is_paused().expect("resumed"));

        engine
            .pause_for(Duration::from_millis(5))
            .expect("timed pause");
        thread::sleep(Duration::from_millis(15));
        assert!(!engine.is_paused().expect("timed pause expires"));

        engine.wipe_data().expect("wipe data");
        assert_eq!(
            engine.get_settings().expect("settings reset"),
            AppSettings::default()
        );
        assert!(engine.list_alerts().expect("alerts cleared").is_empty());
    }
}
