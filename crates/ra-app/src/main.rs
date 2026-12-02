#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Mutex;

use ra_core::{build_pulse, PlatformError, ProcessSource, Pulse};
use ra_platform::WindowsProcessSource;
use ra_store::SCHEMA_VERSION;

const DEFAULT_TOP_LIMIT: usize = 50;
const MAX_TOP_LIMIT: usize = 500;

struct EngineState {
    source: WindowsProcessSource,
    high_water_commit: u64,
}

fn validate_limit(limit: Option<usize>) -> Result<usize, String> {
    let value = limit.unwrap_or(DEFAULT_TOP_LIMIT);
    if value == 0 || value > MAX_TOP_LIMIT {
        return Err(format!("limit must be between 1 and {MAX_TOP_LIMIT}"));
    }
    Ok(value)
}

fn sample_pulse_from(
    source: &mut dyn ProcessSource,
    high_water: &mut u64,
    limit: usize,
) -> Result<Pulse, PlatformError> {
    let snapshot = source.sample()?;
    let (pulse, next_high_water) = build_pulse(&snapshot, *high_water, limit);
    *high_water = next_high_water;
    Ok(pulse)
}

#[tauri::command]
fn get_pulse(
    state: tauri::State<'_, Mutex<EngineState>>,
    limit: Option<usize>,
) -> Result<Pulse, String> {
    let limit = validate_limit(limit)?;
    let mut guard = state
        .lock()
        .map_err(|_| "memory sampler state is temporarily unavailable".to_string())?;
    let EngineState {
        source,
        high_water_commit,
    } = &mut *guard;
    sample_pulse_from(source, high_water_commit, limit).map_err(|err| err.to_string())
}

fn main() {
    let _schema_version = SCHEMA_VERSION;
    let source = match WindowsProcessSource::new() {
        Ok(source) => source,
        Err(err) => {
            eprintln!("Tidemark failed to initialize memory sampler: {err}");
            std::process::exit(1);
        }
    };
    let engine = Mutex::new(EngineState {
        source,
        high_water_commit: 0,
    });

    let app = tauri::Builder::default()
        .manage(engine)
        .invoke_handler(tauri::generate_handler![get_pulse])
        .run(tauri::generate_context!());

    if let Err(err) = app {
        eprintln!("Tidemark failed to start: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_top_limit_bounds() {
        assert_eq!(validate_limit(None), Ok(DEFAULT_TOP_LIMIT));
        assert_eq!(validate_limit(Some(25)), Ok(25));
        assert!(validate_limit(Some(0)).is_err());
        assert!(validate_limit(Some(MAX_TOP_LIMIT + 1)).is_err());
    }

    #[test]
    fn samples_live_pulse_with_windows_source() {
        let mut source =
            WindowsProcessSource::new().expect("windows source should initialize cleanly");
        let mut high_water = 0;
        let pulse =
            sample_pulse_from(&mut source, &mut high_water, 10).expect("live pulse should succeed");
        assert!(pulse.system.phys_total > 0);
        assert!(pulse.top.len() <= 10);
        assert!(!pulse.top.is_empty());
        assert!(high_water >= pulse.system.commit_total);
    }
}
