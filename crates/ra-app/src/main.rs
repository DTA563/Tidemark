use ra_core::{healthy_pulse, PlatformError, ProcessSource, Pulse};
use ra_platform::WindowsProcessSource;
use ra_store::SCHEMA_VERSION;

fn boot_pulse(source: &mut dyn ProcessSource) -> Result<Pulse, PlatformError> {
    let snapshot = source.sample()?;
    Ok(healthy_pulse(
        "1970-01-01T00:00:00Z".to_string(),
        snapshot.system,
    ))
}

fn main() {
    let mut source = WindowsProcessSource::new();
    match boot_pulse(&mut source) {
        Ok(pulse) => {
            println!(
                "Tidemark M0 engine ready (schema v{SCHEMA_VERSION}): {}",
                pulse.sentence
            );
        }
        Err(err) => {
            eprintln!("Tidemark failed to read initial sample: {err}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_pulse_succeeds_with_windows_stub() {
        let mut source = WindowsProcessSource::new();
        let pulse = boot_pulse(&mut source).expect("boot pulse should succeed");
        assert_eq!(pulse.sentence, "Plenty of room. Nothing is climbing.");
    }
}
