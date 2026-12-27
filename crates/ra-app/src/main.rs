#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use engine::{resolve_db_path, Engine, EventSink, DEFAULT_TOP_LIMIT, MAX_TOP_LIMIT};
use ra_core::{
    format_unix_utc, AppBaseline, AppHistory, AppSettings, Confidence, HistoryRange, LeakAlert,
    Pulse, PulseLevel, SnoozedApp, StartupImpact, SystemHistory,
};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

const MAX_APP_KEY_LEN: usize = 512;
const MAX_SNOOZE_MINUTES: u32 = 43_200;
const MIN_RETENTION_DAYS: u32 = 1;
const MAX_RETENTION_DAYS: u32 = 90;
const CRASH_LOG_RETENTION_SECS: i64 = 7 * 86_400;
const MAX_CRASH_MESSAGE_LEN: usize = 512;
const TRAY_ID: &str = "tidemark-tray";
const TRAY_ICON_HEALTHY_PNG: &[u8] = include_bytes!("../icons/tray-healthy.png");
const TRAY_ICON_ALERT_PNG: &[u8] = include_bytes!("../icons/tray-alert.png");
const SINGLE_INSTANCE_MUTEX_NAME: &str = r"Local\Tidemark.SingleInstance.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum TrayVisualMode {
    Healthy = 0,
    HighMemory = 1,
    LeakAlert = 2,
}

impl TrayVisualMode {
    fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Self::HighMemory,
            2 => Self::LeakAlert,
            _ => Self::Healthy,
        }
    }

    fn is_lit(self) -> bool {
        self != Self::Healthy
    }
}

fn tray_tooltip_for_mode(mode: TrayVisualMode) -> &'static str {
    match mode {
        TrayVisualMode::LeakAlert => "Tidemark — Memory leak detected",
        TrayVisualMode::HighMemory => "Tidemark — High memory usage",
        TrayVisualMode::Healthy => "Tidemark",
    }
}

#[cfg(test)]
fn tray_tooltip_for_alert(has_leak_alert: bool) -> &'static str {
    tray_tooltip_for_mode(if has_leak_alert {
        TrayVisualMode::LeakAlert
    } else {
        TrayVisualMode::Healthy
    })
}

fn set_tray_visual_mode(app: &AppHandle, mode: TrayVisualMode) {
    if let Some(tray_state) = app.try_state::<TrayState>() {
        let previous = tray_state.visual_mode.swap(mode as u8, Ordering::AcqRel);
        if TrayVisualMode::from_u8(previous) == mode {
            return;
        }
    }
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let icon_bytes = if mode.is_lit() {
            TRAY_ICON_ALERT_PNG
        } else {
            TRAY_ICON_HEALTHY_PNG
        };
        if let Ok(icon) = tauri::image::Image::from_bytes(icon_bytes) {
            let _ = tray.set_icon(Some(icon));
        }
        let _ = tray.set_tooltip(Some(tray_tooltip_for_mode(mode)));
    }
}

fn sync_tray_alert_from_engine(app: &AppHandle, engine: &Engine) {
    let has_alerts = engine
        .list_alerts()
        .map(|alerts| !alerts.is_empty())
        .unwrap_or(false);
    let mode = if has_alerts {
        TrayVisualMode::LeakAlert
    } else if engine
        .pulse(1)
        .map(|pulse| pulse.level == PulseLevel::Attention)
        .unwrap_or(false)
    {
        TrayVisualMode::HighMemory
    } else {
        TrayVisualMode::Healthy
    };
    set_tray_visual_mode(app, mode);
}

struct DeferredTauriEventSink {
    app: Mutex<Option<AppHandle>>,
    notified_alert_ids: Mutex<HashSet<String>>,
}

impl DeferredTauriEventSink {
    fn new() -> Self {
        Self {
            app: Mutex::new(None),
            notified_alert_ids: Mutex::new(HashSet::new()),
        }
    }

    fn set_app(&self, handle: AppHandle) {
        if let Ok(mut guard) = self.app.lock() {
            *guard = Some(handle);
        }
    }

    fn handle(&self) -> Option<AppHandle> {
        self.app.lock().ok().and_then(|guard| guard.clone())
    }

    fn emit_if_main_visible<S: serde::Serialize + Clone>(
        &self,
        app: &AppHandle,
        event: &str,
        payload: &S,
    ) {
        if let Some(window) = app.get_webview_window("main") {
            if window.is_visible().ok() == Some(true) {
                let _ = window.emit(event, payload);
            }
        }
    }
}

fn format_growth_label(growth_bytes: u64) -> String {
    let mb = growth_bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else {
        format!("{:.0} MB", mb.max(1.0))
    }
}

fn format_leak_toast_copy(alert: &LeakAlert, app_name: Option<&str>) -> (String, String) {
    let fallback_name = alert
        .app_key
        .rsplit(['|', '\\', '/'])
        .next()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("An app");
    let display_name = app_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_name);
    let title = format!("{display_name} memory is climbing");
    let body = format!(
        "Up {} over the last {} min. Click to inspect in Tidemark.",
        format_growth_label(alert.growth_bytes),
        alert.window_minutes
    );
    (title, body)
}

impl EventSink for DeferredTauriEventSink {
    fn emit_pulse(&self, pulse: &Pulse) {
        let Some(app) = self.handle() else {
            return;
        };
        let active_alerts = app
            .try_state::<Engine>()
            .and_then(|engine| engine.list_alerts().ok());
        let has_leak_alerts = active_alerts
            .as_ref()
            .is_some_and(|alerts| !alerts.is_empty());
        if let Some(alerts) = active_alerts {
            let active_ids: HashSet<String> = alerts.into_iter().map(|a| a.id).collect();
            if let Ok(mut notified) = self.notified_alert_ids.lock() {
                notified.retain(|id| active_ids.contains(id));
            }
        }
        let mode = if has_leak_alerts {
            TrayVisualMode::LeakAlert
        } else if pulse.level == PulseLevel::Attention {
            TrayVisualMode::HighMemory
        } else {
            TrayVisualMode::Healthy
        };
        set_tray_visual_mode(&app, mode);
        if !ra_platform::is_quiet_or_fullscreen() {
            if let Some(engine) = app.try_state::<Engine>() {
                if let Ok(Some((peak_commit, alert_count))) = engine.check_weekly_digest() {
                    let body = if alert_count == 0 {
                        format!(
                            "All quiet this week — peak commit {}.",
                            format_growth_label(peak_commit)
                        )
                    } else {
                        format!(
                            "{alert_count} memory climb{} flagged this week — peak commit {}.",
                            if alert_count == 1 { "" } else { "s" },
                            format_growth_label(peak_commit)
                        )
                    };
                    let app_for_click = app.clone();
                    let _ =
                        ra_platform::show_leak_toast("Tidemark weekly summary", &body, move || {
                            show_main_window(&app_for_click);
                        });
                }
            }
        }
        self.emit_if_main_visible(&app, "pulse", pulse);
    }

    fn emit_alert(&self, alert: &LeakAlert) {
        let Some(app) = self.handle() else {
            return;
        };
        set_tray_visual_mode(&app, TrayVisualMode::LeakAlert);
        let main_visible = app
            .get_webview_window("main")
            .and_then(|window| window.is_visible().ok())
            == Some(true);
        let quiet = ra_platform::is_quiet_or_fullscreen();
        let should_notify = if quiet {
            false
        } else {
            self.notified_alert_ids
                .lock()
                .map(|mut notified| notified.insert(alert.id.clone()))
                .unwrap_or(false)
        };
        if should_notify && alert.confidence == Confidence::High {
            let play_sound = app
                .try_state::<Engine>()
                .and_then(|engine| engine.get_settings().ok())
                .map(|s| s.alert_sound)
                .unwrap_or(false);
            if play_sound {
                ra_platform::play_quiet_chime();
            }
        }
        if main_visible {
            self.emit_if_main_visible(&app, "alert", alert);
            return;
        }
        if !should_notify {
            return;
        }
        let resolved_name = app
            .try_state::<Engine>()
            .and_then(|engine| engine.pulse(MAX_TOP_LIMIT).ok())
            .and_then(|pulse| {
                pulse
                    .top
                    .into_iter()
                    .find(|group| group.key == alert.app_key)
                    .map(|group| group.name)
            });
        let (title, body) = format_leak_toast_copy(alert, resolved_name.as_deref());
        let app_for_click = app.clone();
        let _ = ra_platform::show_leak_toast(&title, &body, move || {
            show_main_window(&app_for_click);
        });
    }

    fn emit_paused(&self, paused: bool) {
        let Some(app) = self.handle() else {
            return;
        };
        if let Some(tray) = app.try_state::<TrayState>() {
            let label = if paused { "Resume" } else { "Pause 1 h" };
            let _ = tray.pause_item.set_text(label);
        }
        let _ = app.emit("paused", paused);
    }
}

struct TrayState {
    pause_item: MenuItem<tauri::Wry>,
    visual_mode: AtomicU8,
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn has_minimized_flag<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().skip(1).any(|arg| {
        let lower = arg.as_ref().trim().to_ascii_lowercase();
        matches!(
            lower.as_str(),
            "--minimized" | "-minimized" | "--background"
        )
    })
}

fn should_focus_existing_instance(start_minimized: bool) -> bool {
    !start_minimized
}

fn sync_autostart(enabled: bool) -> Result<(), String> {
    let exe_path = std::env::current_exe()
        .map_err(|err| format!("Failed to locate Tidemark executable for startup: {err}"))?;
    let result = ra_platform::set_autostart(enabled, &exe_path).map_err(|err| err.to_string());
    if ra_platform::is_packaged_msix() {
        let _ = ra_platform::remove_hkcu_run_autostart();
    }
    result
}

fn apply_window_transparency(app: &AppHandle, reduce_transparency: bool) {
    if let Some(window) = app.get_webview_window("main") {
        if reduce_transparency {
            let _ = window.set_effects(None);
        } else {
            let effects = tauri::window::EffectsBuilder::new()
                .effect(tauri::window::Effect::MicaDark)
                .build();
            let _ = window.set_effects(effects);
        }
    }
}

fn emit_pulse_if_main_visible(app: &AppHandle, engine: &Engine) {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().ok() == Some(true) {
            if let Ok(pulse) = engine.pulse(DEFAULT_TOP_LIMIT) {
                let _ = window.emit("pulse", &pulse);
            }
        }
    }
}

fn current_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn resolve_crash_log_path() -> PathBuf {
    let dir = resolve_db_path()
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);
    dir.join("crash.log")
}

fn parse_utc_timestamp_prefix(line: &str) -> Option<i64> {
    let rest = line.strip_prefix('[')?;
    let (stamp, _) = rest.split_once(']')?;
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

    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..24).contains(&hour)
        || !(0..60).contains(&minute)
        || !(0..60).contains(&second)
    {
        return None;
    }

    // Howard Hinnant's civil-to-days algorithm matching `ra_core::format_unix_utc`.
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m_adj = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m_adj + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;

    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

fn sanitize_panic_location(file: &str) -> String {
    let cleaned: String = file.chars().filter(|ch| !ch.is_control()).collect();
    for marker in ["crates\\", "crates/", "src\\", "src/"] {
        if let Some(idx) = cleaned.find(marker) {
            return cleaned[idx..].replace('\\', "/");
        }
    }
    Path::new(&cleaned)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("unknown")
        .to_string()
}

fn scrub_user_home_paths(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    let lower = input.to_ascii_lowercase();
    let mut offset = 0usize;

    while !rest.is_empty() {
        let lower_slice = &lower[offset..];
        let mut matched: Option<(usize, &str)> = None;
        for prefix in ["users\\", "users/", "home/"] {
            if let Some(pos) = lower_slice.find(prefix) {
                let candidate = (pos, prefix);
                matched = match matched {
                    Some(prev) if prev.0 <= candidate.0 => Some(prev),
                    _ => Some(candidate),
                };
            }
        }

        let Some((pos, prefix)) = matched else {
            output.push_str(rest);
            break;
        };

        let prefix_end = pos + prefix.len();
        output.push_str(&rest[..prefix_end]);
        let after_prefix = &rest[prefix_end..];
        let sep_idx = after_prefix.find(['\\', '/', ' ', '"', '\'']);
        match sep_idx {
            Some(idx) => {
                if idx > 0 {
                    output.push_str("<redacted>");
                }
                rest = &after_prefix[idx..];
                offset += prefix_end + idx;
            }
            None => {
                if !after_prefix.is_empty() {
                    output.push_str("<redacted>");
                }
                break;
            }
        }
    }

    output
}

fn sanitize_panic_message(raw: &str) -> String {
    let scrubbed = scrub_user_home_paths(raw);
    let mut collapsed = String::with_capacity(scrubbed.len().min(MAX_CRASH_MESSAGE_LEN));
    let mut last_was_space = false;

    for ch in scrubbed.chars() {
        let normalized = if ch.is_control() || ch.is_whitespace() {
            ' '
        } else {
            ch
        };
        if normalized == ' ' {
            if !last_was_space && !collapsed.is_empty() {
                collapsed.push(' ');
            }
            last_was_space = true;
        } else {
            collapsed.push(normalized);
            last_was_space = false;
        }
        if collapsed.chars().count() >= MAX_CRASH_MESSAGE_LEN {
            break;
        }
    }

    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        "panic occurred (no message)".to_string()
    } else {
        trimmed.to_string()
    }
}

fn format_crash_log_entry(
    ts_unix_s: i64,
    location: Option<(&str, u32, u32)>,
    raw_message: &str,
) -> String {
    let ts = format_unix_utc(ts_unix_s);
    let loc_part = match location {
        Some((file, line, col)) => format!("{}:{line}:{col}", sanitize_panic_location(file)),
        None => "unknown:0:0".to_string(),
    };
    let msg = sanitize_panic_message(raw_message);
    format!("[{ts}] PANIC at {loc_part}: {msg}")
}

fn prune_crash_log_content(content: &str, now_unix_s: i64) -> String {
    let mut kept = Vec::new();
    for line in content.lines() {
        if let Some(ts) = parse_utc_timestamp_prefix(line) {
            if now_unix_s.saturating_sub(ts) <= CRASH_LOG_RETENTION_SECS {
                kept.push(line);
            }
        }
    }
    if kept.is_empty() {
        String::new()
    } else {
        let mut joined = kept.join("\n");
        joined.push('\n');
        joined
    }
}

fn prune_crash_log_file(path: &Path, now_unix_s: i64) {
    if !path.exists() {
        return;
    }
    let Ok(content) = fs::read_to_string(path) else {
        return;
    };
    let pruned = prune_crash_log_content(&content, now_unix_s);
    if pruned.is_empty() {
        let _ = fs::remove_file(path);
    } else if pruned != content {
        let _ = fs::write(path, pruned);
    }
}

fn append_crash_log_entry(path: &Path, entry: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{entry}");
    }
}

fn install_crash_log_hook(log_path: PathBuf) {
    prune_crash_log_file(&log_path, current_unix_secs());
    std::panic::set_hook(Box::new(move |info| {
        let raw_message = if let Some(msg) = info.payload().downcast_ref::<&str>() {
            *msg
        } else if let Some(msg) = info.payload().downcast_ref::<String>() {
            msg.as_str()
        } else {
            "non-string panic payload"
        };
        let location = info
            .location()
            .map(|loc| (loc.file(), loc.line(), loc.column()));
        let entry = format_crash_log_entry(current_unix_secs(), location, raw_message);
        append_crash_log_entry(&log_path, &entry);
        eprintln!("{entry}");
    }));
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
fn snooze(
    app: AppHandle,
    state: tauri::State<'_, Engine>,
    app_key: String,
    minutes: u32,
) -> Result<(), String> {
    let validated_key = validate_app_key(&app_key)?;
    let validated_minutes = validate_snooze_minutes(minutes)?;
    state.snooze(&validated_key, validated_minutes)?;
    sync_tray_alert_from_engine(&app, state.inner());
    Ok(())
}

#[tauri::command]
fn ignore(app: AppHandle, state: tauri::State<'_, Engine>, app_key: String) -> Result<(), String> {
    let validated_key = validate_app_key(&app_key)?;
    state.ignore(&validated_key)?;
    sync_tray_alert_from_engine(&app, state.inner());
    Ok(())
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
async fn get_settings(app: AppHandle) -> Result<AppSettings, String> {
    let mut settings = app
        .try_state::<Engine>()
        .ok_or_else(|| "memory engine is temporarily unavailable".to_string())?
        .get_settings()?;

    let actual_autostart = tauri::async_runtime::spawn_blocking(ra_platform::is_autostart_enabled)
        .await
        .ok()
        .and_then(Result::ok);

    if let Some(actual) = actual_autostart {
        if settings.start_with_windows != actual {
            settings.start_with_windows = actual;
            if let Some(engine) = app.try_state::<Engine>() {
                let _ = engine.set_settings(settings.clone());
            }
        }
    }

    Ok(settings)
}

#[tauri::command]
async fn set_settings(app: AppHandle, settings: AppSettings) -> Result<(), String> {
    validate_settings(&settings)?;
    let (previous, sensitivity_changed, transparency_changed, autostart_changed) = {
        let engine = app
            .try_state::<Engine>()
            .ok_or_else(|| "memory engine is temporarily unavailable".to_string())?;
        let previous = engine.get_settings()?;
        let sensitivity_changed = previous.sensitivity != settings.sensitivity;
        let transparency_changed = previous.reduce_transparency != settings.reduce_transparency;
        let autostart_changed = previous.start_with_windows != settings.start_with_windows;
        (
            previous,
            sensitivity_changed,
            transparency_changed,
            autostart_changed,
        )
    };

    if autostart_changed {
        let target = settings.start_with_windows;
        tauri::async_runtime::spawn_blocking(move || sync_autostart(target))
            .await
            .map_err(|err| format!("Failed to update startup setting: {err}"))??;
    }

    let reduce_transparency = settings.reduce_transparency;
    let engine = app
        .try_state::<Engine>()
        .ok_or_else(|| "memory engine is temporarily unavailable".to_string())?;
    if let Err(err) = engine.set_settings(settings) {
        if autostart_changed {
            let rollback_target = previous.start_with_windows;
            let _ =
                tauri::async_runtime::spawn_blocking(move || sync_autostart(rollback_target)).await;
        }
        return Err(err);
    }

    if transparency_changed {
        apply_window_transparency(&app, reduce_transparency);
    }
    if sensitivity_changed {
        sync_tray_alert_from_engine(&app, engine.inner());
        emit_pulse_if_main_visible(&app, engine.inner());
    }
    Ok(())
}

#[tauri::command]
fn export_csv(state: tauri::State<'_, Engine>) -> Result<String, String> {
    state.export_csv()
}

#[tauri::command]
async fn export_csv_file(app: AppHandle) -> Result<Option<String>, String> {
    let csv = app
        .try_state::<Engine>()
        .ok_or_else(|| "memory engine is temporarily unavailable".to_string())?
        .export_csv()?;

    let picked = tauri::async_runtime::spawn_blocking(|| {
        ra_platform::pick_csv_save_path("tidemark-history.csv")
    })
    .await
    .map_err(|err| format!("Failed to open save dialog: {err}"))?
    .map_err(|err| err.to_string())?;

    let Some(path) = picked else {
        return Ok(None);
    };

    fs::write(&path, csv).map_err(|err| format!("Failed to write CSV file: {err}"))?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

fn build_anonymized_diagnostics(
    app_version: &str,
    os_version: &str,
    packaged_msix: bool,
    settings: &AppSettings,
    pulse: &Pulse,
    active_alert_count: usize,
    raw_crash_log: Option<&str>,
) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let _ = writeln!(out, "Tidemark Anonymized Diagnostics Report");
    let _ = writeln!(out, "======================================");
    let _ = writeln!(out, "App version: v{app_version}");
    let _ = writeln!(
        out,
        "Package mode: {}",
        if packaged_msix { "MSIX" } else { "Unpackaged" }
    );
    let _ = writeln!(out, "OS: {}", scrub_user_home_paths(os_version));
    let _ = writeln!(out, "Timestamp (UTC): {}", pulse.ts);
    let _ = writeln!(out);
    let _ = writeln!(out, "Settings:");
    let _ = writeln!(out, "  startWithWindows: {}", settings.start_with_windows);
    let _ = writeln!(
        out,
        "  reduceTransparency: {}",
        settings.reduce_transparency
    );
    let _ = writeln!(out, "  expertMode: {}", settings.expert_mode);
    let _ = writeln!(out, "  sensitivity: {:?}", settings.sensitivity);
    let _ = writeln!(out, "  retentionDays: {}", settings.retention_days);
    let _ = writeln!(out, "  alertSound: {}", settings.alert_sound);
    let _ = writeln!(out, "  weeklyDigest: {}", settings.weekly_digest);
    let _ = writeln!(out);
    let _ = writeln!(out, "System Memory:");
    let _ = writeln!(
        out,
        "  physical: total={}B avail={}B",
        pulse.system.phys_total, pulse.system.phys_avail
    );
    let _ = writeln!(
        out,
        "  commit: total={}B limit={}B high_water={}B",
        pulse.system.commit_total, pulse.system.commit_limit, pulse.system.high_water_commit
    );
    let _ = writeln!(out, "  activeAlerts: {active_alert_count}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Top Grouped Apps (basenames only — no paths or usernames):"
    );
    for app in pulse.top.iter().take(10) {
        let base_name = app.name.rsplit(['\\', '/']).next().unwrap_or(&app.name);
        let _ = writeln!(
            out,
            "  - {} (procs={}, trend={:?}, mem={}B, commit={}B, delta1h={:?})",
            scrub_user_home_paths(base_name),
            app.proc_count,
            app.trend,
            app.private_ws_bytes,
            app.commit_bytes,
            app.delta_1h_bytes
        );
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "Recent Sanitized Crash Log (last 20 lines):");
    match raw_crash_log {
        Some(content) if !content.trim().is_empty() => {
            let lines: Vec<&str> = content.lines().collect();
            let start = lines.len().saturating_sub(20);
            for line in &lines[start..] {
                let _ = writeln!(out, "  {}", scrub_user_home_paths(line));
            }
        }
        _ => {
            let _ = writeln!(out, "  (none)");
        }
    }
    out
}

#[tauri::command]
fn get_app_baseline(
    state: tauri::State<'_, Engine>,
    app_key: String,
) -> Result<Option<AppBaseline>, String> {
    let validated_key = validate_app_key(&app_key)?;
    state.app_baseline(&validated_key)
}

#[tauri::command]
fn get_startup_impact(state: tauri::State<'_, Engine>) -> Result<StartupImpact, String> {
    state.startup_impact()
}

#[tauri::command]
async fn export_diagnostics_file(app: AppHandle) -> Result<Option<String>, String> {
    let report = {
        let engine = app
            .try_state::<Engine>()
            .ok_or_else(|| "memory engine is temporarily unavailable".to_string())?;
        let settings = engine.get_settings()?;
        let pulse = engine.pulse(DEFAULT_TOP_LIMIT)?;
        let active_alerts = engine.list_alerts()?.len();
        let crash_log = fs::read_to_string(resolve_crash_log_path()).ok();
        let os_version = ra_platform::os_version_string();
        build_anonymized_diagnostics(
            env!("CARGO_PKG_VERSION"),
            &os_version,
            ra_platform::is_packaged_msix(),
            &settings,
            &pulse,
            active_alerts,
            crash_log.as_deref(),
        )
    };

    let picked = tauri::async_runtime::spawn_blocking(|| {
        ra_platform::pick_text_save_path("tidemark-diagnostics.txt")
    })
    .await
    .map_err(|err| format!("Failed to open save dialog: {err}"))?
    .map_err(|err| err.to_string())?;

    let Some(path) = picked else {
        return Ok(None);
    };

    fs::write(&path, report).map_err(|err| format!("Failed to write diagnostics report: {err}"))?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[tauri::command]
fn wipe_data(app: AppHandle, state: tauri::State<'_, Engine>) -> Result<(), String> {
    state.wipe_data()?;
    let _ = sync_autostart(false);
    apply_window_transparency(&app, false);
    sync_tray_alert_from_engine(&app, state.inner());
    let _ = app.emit("paused", state.is_paused().unwrap_or(false));
    Ok(())
}

#[tauri::command]
fn set_paused(app: AppHandle, state: tauri::State<'_, Engine>, paused: bool) -> Result<(), String> {
    state.set_paused(paused)?;
    if let Some(tray) = app.try_state::<TrayState>() {
        let label = if paused { "Resume" } else { "Pause 1 h" };
        let _ = tray.pause_item.set_text(label);
    }
    let _ = app.emit("paused", paused);
    Ok(())
}

#[tauri::command]
fn pause_for_minutes(
    app: AppHandle,
    state: tauri::State<'_, Engine>,
    minutes: u32,
) -> Result<(), String> {
    let validated = validate_snooze_minutes(minutes)?;
    state.pause_for(Duration::from_secs(u64::from(validated).saturating_mul(60)))?;
    if let Some(tray) = app.try_state::<TrayState>() {
        let _ = tray.pause_item.set_text("Resume");
    }
    let _ = app.emit("paused", true);
    Ok(())
}

#[tauri::command]
fn is_paused(state: tauri::State<'_, Engine>) -> Result<bool, String> {
    state.is_paused()
}

fn main() {
    install_crash_log_hook(resolve_crash_log_path());
    let start_minimized =
        has_minimized_flag(std::env::args()) || ra_platform::is_startup_task_activation();

    let _single_instance =
        match ra_platform::SingleInstanceGuard::acquire(SINGLE_INSTANCE_MUTEX_NAME) {
            Ok(Some(guard)) => Some(guard),
            Ok(None) => {
                if should_focus_existing_instance(start_minimized) {
                    let _ = ra_platform::focus_existing_window("Tidemark");
                }
                return;
            }
            Err(err) => {
                eprintln!("Tidemark warning: single-instance lock unavailable: {err}");
                None
            }
        };

    if ra_platform::is_packaged_msix() {
        let _ = ra_platform::remove_hkcu_run_autostart();
    }

    let db_path = resolve_db_path();
    let event_sink = Arc::new(DeferredTauriEventSink::new());
    let engine = match Engine::start_with_sink(&db_path, event_sink.clone()) {
        Ok(engine) => engine,
        Err(err) => {
            eprintln!("Tidemark failed to initialize memory engine: {err}");
            std::process::exit(1);
        }
    };

    if let (Ok(actual_autostart), Ok(mut settings)) =
        (ra_platform::is_autostart_enabled(), engine.get_settings())
    {
        if settings.start_with_windows != actual_autostart {
            settings.start_with_windows = actual_autostart;
            let _ = engine.set_settings(settings);
        }
    }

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
                visual_mode: AtomicU8::new(TrayVisualMode::Healthy as u8),
            });

            let mut tray_builder = TrayIconBuilder::with_id(TRAY_ID)
                .tooltip(tray_tooltip_for_mode(TrayVisualMode::Healthy))
                .menu(&menu)
                .show_menu_on_left_click(false);
            if let Ok(icon) = tauri::image::Image::from_bytes(TRAY_ICON_HEALTHY_PNG) {
                tray_builder = tray_builder.icon(icon);
            } else if let Some(icon) = app.default_window_icon().cloned() {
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
                                    let _ = app.emit("paused", false);
                                }
                            } else if engine.pause_for(Duration::from_secs(3_600)).is_ok() {
                                let _ = pause_item_for_menu.set_text("Resume");
                                let _ = app.emit("paused", true);
                            }
                        }
                    }
                    "quit" => {
                        if let Some(engine) = app.try_state::<Engine>() {
                            engine.shutdown();
                        }
                        app.exit(0);
                    }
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

            sync_tray_alert_from_engine(app.handle(), app.state::<Engine>().inner());

            if let Ok(settings) = app.state::<Engine>().get_settings() {
                apply_window_transparency(app.handle(), settings.reduce_transparency);
            }

            if !start_minimized {
                show_main_window(app.handle());
            }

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
            export_csv_file,
            export_diagnostics_file,
            get_app_baseline,
            get_startup_impact,
            wipe_data,
            set_paused,
            pause_for_minutes,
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
        AccessLevel, AppTrend, PlatformError, ProcessSample, ProcessSource, SystemMemory,
        SystemSnapshot,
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
        paused: Mutex<Vec<bool>>,
    }

    impl RecordingSink {
        fn new() -> Self {
            Self {
                pulses: Mutex::new(Vec::new()),
                alerts: Mutex::new(Vec::new()),
                paused: Mutex::new(Vec::new()),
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

        fn emit_paused(&self, paused: bool) {
            if let Ok(mut guard) = self.paused.lock() {
                guard.push(paused);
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
            alert_sound: false,
            weekly_digest: false,
        };
        engine.set_settings(updated.clone()).expect("set settings");
        assert_eq!(engine.get_settings().expect("read settings"), updated);

        engine.snooze(key, 60).expect("snooze");
        let snoozes = engine.list_snoozes().expect("list snoozes");
        assert_eq!(snoozes.len(), 1);
        assert_eq!(snoozes[0].app_key, key);
        assert_eq!(snoozes[0].mode, ra_core::SnoozeMode::Snoozed);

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

        engine.set_paused(true).expect("pause before wipe check");
        engine.wipe_data().expect("wipe data");
        assert_eq!(
            engine.get_settings().expect("settings reset"),
            AppSettings::default()
        );
        assert!(engine.list_alerts().expect("alerts cleared").is_empty());
        assert!(
            engine
                .pulse(10)
                .expect("pulse after wipe")
                .top
                .iter()
                .all(|app| app.sparkline.is_empty()),
            "sparkline history must be cleared on wipe_data"
        );
    }

    #[test]
    fn engine_populates_real_sparkline_history_on_ticks() {
        let temp = TempDbDir::new("sparkline_history");
        let tick = Arc::new(Mutex::new(0));
        let engine = Engine::start_with_source(
            LeakingSequenceSource {
                tick: Arc::clone(&tick),
            },
            &temp.path,
            Duration::from_millis(10),
            5,
        )
        .expect("engine should start");

        let mut sparkline = Vec::new();
        for _ in 0..40 {
            thread::sleep(Duration::from_millis(15));
            let pulse = engine.pulse(10).expect("pulse");
            if let Some(app) = pulse.top.first() {
                if app.sparkline.len() >= 3 {
                    sparkline = app.sparkline.clone();
                    break;
                }
            }
        }
        assert!(
            sparkline.len() >= 3,
            "expected at least 3 real sparkline points, got {sparkline:?}"
        );
        assert!(
            sparkline.len() <= 12,
            "sparkline buffer must stay bounded to 12 points"
        );
        assert!(
            sparkline.windows(2).all(|pair| pair[0] < pair[1]),
            "expected monotonic increasing sparkline commit bytes: {sparkline:?}"
        );

        engine.set_paused(true).expect("pause before wipe check");
        engine.wipe_data().expect("wipe data");
        assert!(engine
            .pulse(10)
            .expect("pulse after wipe")
            .top
            .iter()
            .all(|app| app.sparkline.is_empty()));
        engine.shutdown();
    }

    #[test]
    fn detects_minimized_cli_flag() {
        assert!(has_minimized_flag(["Tidemark.exe", "--minimized"]));
        assert!(has_minimized_flag(["Tidemark.exe", "-MINIMIZED"]));
        assert!(has_minimized_flag(["Tidemark.exe", "--background"]));
        assert!(has_minimized_flag([
            "Tidemark.exe",
            "--other",
            "--minimized"
        ]));
        assert!(!has_minimized_flag(["Tidemark.exe"]));
        assert!(!has_minimized_flag(["--minimized"]));
        assert!(!has_minimized_flag(["Tidemark.exe", "--minimized=true"]));
        assert!(!should_focus_existing_instance(true));
        assert!(should_focus_existing_instance(false));
    }

    struct FixedSnapshotSource {
        ts_unix_s: i64,
        commit_bytes: u64,
    }

    impl ProcessSource for FixedSnapshotSource {
        fn sample(&mut self) -> Result<SystemSnapshot, PlatformError> {
            let mb = 1024 * 1024_u64;
            Ok(SystemSnapshot {
                ts_unix_s: self.ts_unix_s,
                system: SystemMemory {
                    phys_total: 16_000 * mb,
                    phys_avail: 8_000 * mb,
                    commit_total: self.commit_bytes,
                    commit_limit: 24_000 * mb,
                    high_water_commit: self.commit_bytes,
                },
                processes: vec![ProcessSample {
                    pid: 100,
                    name: "borderline.exe".to_string(),
                    exe_path: Some(r"C:\Apps\borderline.exe".to_string()),
                    publisher: Some("Demo Inc.".to_string()),
                    commit_bytes: self.commit_bytes,
                    private_ws_bytes: (self.commit_bytes * 9) / 10,
                    is_foreground: false,
                    access: AccessLevel::Full,
                }],
            })
        }
    }

    #[test]
    fn lowering_retention_days_immediately_prunes_older_samples() {
        let temp = TempDbDir::new("retention_prune");
        let mb = 1024 * 1024_u64;
        let now = 1_760_000_100_i64; // Exact 300s boundary so 5m rollup preserves `old_ts`
        let old_ts = now - (3 * 86_400);

        {
            let mut store = ra_store::Store::open(&temp.path).expect("open store");
            store
                .record_batches(&[ra_store::SnapshotBatch {
                    ts_unix_s: old_ts,
                    system: SystemMemory {
                        phys_total: 16_000 * mb,
                        phys_avail: 8_000 * mb,
                        commit_total: 4_000 * mb,
                        commit_limit: 24_000 * mb,
                        high_water_commit: 4_000 * mb,
                    },
                    apps: Vec::new(),
                }])
                .expect("seed old sample");
        }

        let engine = Engine::start_with_source(
            FixedSnapshotSource {
                ts_unix_s: now,
                commit_bytes: 500 * mb,
            },
            &temp.path,
            Duration::from_secs(60),
            10,
        )
        .expect("engine should start");

        let before = engine
            .system_history(HistoryRange::Days14)
            .expect("history before");
        assert!(
            before.points.iter().any(|p| p.ts_unix_s == old_ts),
            "expected seeded 3-day-old sample before lowering retention"
        );

        engine
            .set_settings(AppSettings {
                retention_days: 1,
                ..AppSettings::default()
            })
            .expect("set retention to 1 day");

        let after = engine
            .system_history(HistoryRange::Days14)
            .expect("history after");
        assert!(
            after.points.iter().all(|p| p.ts_unix_s != old_ts),
            "expected 3-day-old sample to be pruned immediately"
        );
        engine.shutdown();
    }

    #[test]
    fn changing_sensitivity_immediately_reevaluates_alerts() {
        let temp = TempDbDir::new("sensitivity_reeval");
        let mb = 1024 * 1024_u64;
        let end_ts = 1_760_007_200_i64;
        let start_ts = end_ts - 7_200; // 120 min
        let app_key = r"c:\apps\borderline.exe|demo inc.";

        // Total growth = 24 * 5.25 MB = ~126 MB over 2h (~63 MB/h):
        // below Balanced threshold (150 MiB / 60 MB/h min slope? Wait: 63 MB/h, 126 MiB)
        // Use 130 MiB over 2h: 65 MiB/h slope, 130 MiB growth ->
        // Balanced needs >= 150 MiB growth; Sensitive (0.7x) needs >= 105 MiB growth.
        {
            let mut store = ra_store::Store::open(&temp.path).expect("open store");
            let mut batches = Vec::new();
            for i in 0..24_i64 {
                let ts = start_ts + i * 300;
                let commit = (200 * mb) + ((i as u64) * 130 * mb) / 24;
                let snap = SystemSnapshot {
                    ts_unix_s: ts,
                    system: SystemMemory {
                        phys_total: 16_000 * mb,
                        phys_avail: 8_000 * mb,
                        commit_total: commit,
                        commit_limit: 24_000 * mb,
                        high_water_commit: commit,
                    },
                    processes: vec![ProcessSample {
                        pid: 100,
                        name: "borderline.exe".to_string(),
                        exe_path: Some(r"C:\Apps\borderline.exe".to_string()),
                        publisher: Some("Demo Inc.".to_string()),
                        commit_bytes: commit,
                        private_ws_bytes: (commit * 9) / 10,
                        is_foreground: false,
                        access: AccessLevel::Full,
                    }],
                };
                batches.push(ra_store::SnapshotBatch {
                    ts_unix_s: snap.ts_unix_s,
                    system: snap.system,
                    apps: ra_core::group_processes_detailed(&snap.processes),
                });
            }
            store
                .record_batches(&batches)
                .expect("seed borderline series");
        }

        let engine = Engine::start_with_source(
            FixedSnapshotSource {
                ts_unix_s: end_ts,
                commit_bytes: 330 * mb,
            },
            &temp.path,
            Duration::from_secs(60),
            10,
        )
        .expect("engine should start");

        assert!(
            engine
                .list_alerts()
                .expect("alerts under balanced")
                .is_empty(),
            "borderline 130 MiB growth should not alert under Balanced"
        );

        engine
            .set_settings(AppSettings {
                sensitivity: ra_core::Sensitivity::Sensitive,
                ..AppSettings::default()
            })
            .expect("switch to sensitive");

        let sensitive_alerts = engine.list_alerts().expect("alerts under sensitive");
        assert!(
            sensitive_alerts.iter().any(|a| a.app_key == app_key),
            "borderline 130 MiB growth should immediately alert under Sensitive without waiting for a flush tick"
        );
        assert_eq!(
            engine.pulse(10).expect("pulse").level,
            PulseLevel::Attention
        );
        engine.shutdown();
    }

    #[test]
    fn round_trips_utc_timestamp_parsing_with_format_unix_utc() {
        for ts in [
            0_i64,
            86_400,
            1_709_208_000, // 2024-02-29 leap day
            1_760_000_000,
            1_796_224_127,
        ] {
            let line = format!("[{}] PANIC at unknown:0:0: test", format_unix_utc(ts));
            assert_eq!(parse_utc_timestamp_prefix(&line), Some(ts));
        }
        assert_eq!(parse_utc_timestamp_prefix("not-a-timestamp"), None);
        assert_eq!(
            parse_utc_timestamp_prefix("[2026-13-01T00:00:00Z] bad month"),
            None
        );
    }

    #[test]
    fn sanitizes_crash_log_entries_and_scrubs_user_paths() {
        let entry = format_crash_log_entry(
            1_760_000_000,
            Some((
                r"C:\Users\david\Projects\Tidemark\crates\ra-app\src\main.rs",
                42,
                7,
            )),
            "failed reading C:\\Users\\david\\AppData\\Local\\Tidemark\\data.db\nwith details",
        );
        assert!(
            entry.starts_with("[2025-10-09T08:53:20Z] PANIC at crates/ra-app/src/main.rs:42:7: ")
        );
        assert!(!entry.contains("david"));
        assert!(!entry.contains('\n'));
        assert!(entry.contains(r"Users\<redacted>\AppData"));
    }

    #[test]
    fn prunes_crash_log_entries_older_than_seven_days() {
        let temp = TempDbDir::new("crash_log");
        let log_path = temp.dir.join("crash.log");
        let now = 1_760_000_000_i64;
        let old_ts = now - CRASH_LOG_RETENTION_SECS - 1;
        let fresh_ts = now - CRASH_LOG_RETENTION_SECS;

        let initial = format!(
            "[{}] PANIC at crates/ra-app/src/main.rs:10:1: stale entry\n\
             unparseable stray line\n\
             [{}] PANIC at crates/ra-app/src/main.rs:20:2: fresh entry\n",
            format_unix_utc(old_ts),
            format_unix_utc(fresh_ts)
        );
        fs::create_dir_all(&temp.dir).expect("create temp dir");
        fs::write(&log_path, &initial).expect("write initial crash log");

        prune_crash_log_file(&log_path, now);
        let after = fs::read_to_string(&log_path).expect("crash log should remain");
        assert!(!after.contains("stale entry"));
        assert!(!after.contains("unparseable"));
        assert!(after.contains("fresh entry"));

        prune_crash_log_file(&log_path, now + 10);
        assert!(
            !log_path.exists(),
            "empty pruned crash.log should be removed"
        );
    }

    #[test]
    fn embedded_tray_icons_decode_as_32x32_rgba() {
        let healthy = tauri::image::Image::from_bytes(TRAY_ICON_HEALTHY_PNG)
            .expect("healthy tray icon PNG should decode");
        let alert = tauri::image::Image::from_bytes(TRAY_ICON_ALERT_PNG)
            .expect("alert tray icon PNG should decode");
        assert_eq!(healthy.width(), 32);
        assert_eq!(healthy.height(), 32);
        assert_eq!(alert.width(), 32);
        assert_eq!(alert.height(), 32);
        assert_ne!(
            healthy.rgba(),
            alert.rgba(),
            "yellow leak tray icon must differ visually from calm healthy icon"
        );
    }

    #[test]
    fn tray_tooltip_reflects_leak_alert_state() {
        assert_eq!(tray_tooltip_for_alert(false), "Tidemark");
        assert_eq!(
            tray_tooltip_for_alert(true),
            "Tidemark — Memory leak detected"
        );
        assert_eq!(
            tray_tooltip_for_mode(TrayVisualMode::HighMemory),
            "Tidemark — High memory usage"
        );
    }

    struct RecoveringSequenceSource {
        tick: Arc<Mutex<i64>>,
        recovering: Arc<Mutex<bool>>,
    }

    impl ProcessSource for RecoveringSequenceSource {
        fn sample(&mut self) -> Result<SystemSnapshot, PlatformError> {
            let mut guard = self.tick.lock().expect("tick mutex");
            let current = *guard;
            *guard += 1;
            let recovering = *self.recovering.lock().expect("recovering mutex");

            let mb = 1024 * 1024_u64;
            let commit = if recovering {
                120 * mb
            } else {
                (100_u64.saturating_add((current as u64) * 10)).saturating_mul(mb)
            };
            Ok(SystemSnapshot {
                ts_unix_s: 1_760_000_000 + current * 300,
                system: SystemMemory {
                    phys_total: 16_000 * mb,
                    phys_avail: 8_000 * mb,
                    commit_total: commit,
                    commit_limit: 24_000 * mb,
                    high_water_commit: commit,
                },
                processes: if recovering && current > 30 {
                    Vec::new()
                } else {
                    vec![ProcessSample {
                        pid: 100,
                        name: "leaky_demo.exe".to_string(),
                        exe_path: Some(r"C:\Apps\leaky_demo.exe".to_string()),
                        publisher: Some("Demo Inc.".to_string()),
                        commit_bytes: commit,
                        private_ws_bytes: (commit * 9) / 10,
                        is_foreground: false,
                        access: AccessLevel::Full,
                    }]
                },
            })
        }
    }

    #[test]
    fn engine_auto_resolves_alerts_when_app_exits_and_emits_paused_expiry() {
        let temp = TempDbDir::new("auto_resolve");
        let tick = Arc::new(Mutex::new(0));
        let recovering = Arc::new(Mutex::new(false));
        let sink = Arc::new(RecordingSink::new());

        let engine = Engine::start_with_source_and_sink(
            RecoveringSequenceSource {
                tick: Arc::clone(&tick),
                recovering: Arc::clone(&recovering),
            },
            &temp.path,
            Duration::from_millis(5),
            4,
            sink.clone(),
        )
        .expect("engine should start");

        let mut raised = false;
        for _ in 0..50 {
            thread::sleep(Duration::from_millis(15));
            if !engine.list_alerts().expect("alerts").is_empty() {
                raised = true;
                break;
            }
        }
        assert!(raised, "expected initial alert to fire");

        *recovering.lock().expect("recovering lock") = true;
        *tick.lock().expect("tick lock") = 35;

        let mut cleared = false;
        for _ in 0..50 {
            thread::sleep(Duration::from_millis(15));
            if engine.list_alerts().expect("alerts").is_empty() {
                cleared = true;
                break;
            }
        }
        assert!(cleared, "expected alert to auto-resolve after app exits");

        engine
            .pause_for(Duration::from_millis(5))
            .expect("short pause");
        thread::sleep(Duration::from_millis(30));
        assert!(
            sink.paused.lock().expect("paused events").contains(&false),
            "expected timed pause expiry to emit paused=false"
        );
        engine.shutdown();
    }

    #[test]
    fn builds_anonymized_diagnostics_without_usernames_or_paths() {
        let mb = 1024 * 1024_u64;
        let pulse = Pulse {
            ts: "2026-12-27T00:00:00Z".to_string(),
            sentence: "Plenty of room.".to_string(),
            level: PulseLevel::Ok,
            system: SystemMemory {
                phys_total: 16_000 * mb,
                phys_avail: 8_000 * mb,
                commit_total: 9_000 * mb,
                commit_limit: 24_000 * mb,
                high_water_commit: 9_500 * mb,
            },
            top: vec![ra_core::AppGroup {
                key: r"c:\users\david\appdata\local\demo.exe".to_string(),
                name: "demo.exe".to_string(),
                proc_count: 2,
                commit_bytes: 500 * mb,
                private_ws_bytes: 400 * mb,
                trend: AppTrend::Steady,
                is_foreground: false,
                protected: false,
                access: AccessLevel::Full,
                sparkline: Vec::new(),
                delta_1h_bytes: Some(50 * mb as i64),
            }],
        };
        let report = build_anonymized_diagnostics(
            "0.1.3",
            "Windows 11 Pro",
            true,
            &AppSettings::default(),
            &pulse,
            0,
            Some(r"[2026-12-27T00:00:00Z] PANIC at main.rs:1:1: C:\Users\david\data.db"),
        );
        assert!(report.contains("v0.1.3"));
        assert!(report.contains("MSIX"));
        assert!(report.contains("demo.exe"));
        assert!(!report.contains("david"));
        assert!(!report.contains("appdata"));
        assert!(report.contains("<redacted>"));
    }

    #[test]
    fn engine_computes_1h_delta_and_gates_weekly_digest() {
        let temp = TempDbDir::new("delta_digest");
        let mb = 1024 * 1024_u64;
        let now = 1_760_800_000_i64;
        let app_key = r"c:\apps\borderline.exe|demo inc.";

        {
            let mut store = ra_store::Store::open(&temp.path).expect("open store");
            let mut batches = Vec::new();
            // Seed 8-day-old sample for weekly digest eligibility + 30m-old sample for 1h delta.
            for (ts, commit) in [(now - 8 * 86_400, 150 * mb), (now - 1_800, 200 * mb)] {
                batches.push(ra_store::SnapshotBatch {
                    ts_unix_s: ts,
                    system: SystemMemory {
                        phys_total: 16_000 * mb,
                        phys_avail: 8_000 * mb,
                        commit_total: commit,
                        commit_limit: 24_000 * mb,
                        high_water_commit: commit,
                    },
                    apps: ra_core::group_processes_detailed(&[ProcessSample {
                        pid: 100,
                        name: "borderline.exe".to_string(),
                        exe_path: Some(r"C:\Apps\borderline.exe".to_string()),
                        publisher: Some("Demo Inc.".to_string()),
                        commit_bytes: commit,
                        private_ws_bytes: commit,
                        is_foreground: false,
                        access: AccessLevel::Full,
                    }]),
                });
            }
            store.record_batches(&batches).expect("seed");
        }

        let engine = Engine::start_with_source(
            FixedSnapshotSource {
                ts_unix_s: now,
                commit_bytes: 450 * mb,
            },
            &temp.path,
            Duration::from_secs(60),
            10,
        )
        .expect("engine");

        let pulse = engine.pulse(10).expect("pulse");
        let app = pulse
            .top
            .iter()
            .find(|g| g.key == app_key)
            .expect("borderline app");
        assert_eq!(app.delta_1h_bytes, Some((250 * mb) as i64));

        // Weekly digest disabled by default.
        assert_eq!(engine.check_weekly_digest().expect("digest off"), None);
        engine
            .set_settings(AppSettings {
                weekly_digest: true,
                ..AppSettings::default()
            })
            .expect("enable digest");
        let digest = engine.check_weekly_digest().expect("digest on");
        assert!(digest.is_some());
        // Second call within 7 days must not fire again.
        assert_eq!(engine.check_weekly_digest().expect("digest dedup"), None);

        // Startup impact should return a well-formed result without panicking.
        let impact = engine.startup_impact().expect("startup impact");
        assert!(impact.entries.len() >= impact.running_count as usize);
        engine.shutdown();
    }
}
