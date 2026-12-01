pub mod model;
pub mod source;

pub use model::{
    AccessLevel, AppGroup, AppTrend, Confidence, LeakAlert, ProcessSample, Pulse, PulseLevel,
    SystemMemory, SystemSnapshot,
};
pub use source::{PlatformError, ProcessSource};

pub fn healthy_pulse(ts: String, system: SystemMemory) -> Pulse {
    Pulse {
        ts,
        sentence: "Plenty of room. Nothing is climbing.".to_string(),
        level: PulseLevel::Ok,
        system,
        top: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeSource {
        snapshot: SystemSnapshot,
    }

    impl ProcessSource for FakeSource {
        fn sample(&mut self) -> Result<SystemSnapshot, PlatformError> {
            Ok(self.snapshot.clone())
        }
    }

    #[test]
    fn fake_source_returns_snapshot_and_healthy_pulse() {
        let system = SystemMemory {
            phys_total: 16 * 1024 * 1024 * 1024,
            phys_avail: 8 * 1024 * 1024 * 1024,
            commit_total: 6 * 1024 * 1024 * 1024,
            commit_limit: 24 * 1024 * 1024 * 1024,
            high_water_commit: 6 * 1024 * 1024 * 1024,
        };
        let mut source = FakeSource {
            snapshot: SystemSnapshot {
                ts_unix_s: 1_760_000_000,
                system,
                processes: vec![ProcessSample {
                    pid: 4242,
                    name: "example.exe".to_string(),
                    exe_path: Some("C:\\Program Files\\Example\\example.exe".to_string()),
                    publisher: Some("Example Inc.".to_string()),
                    commit_bytes: 256 * 1024 * 1024,
                    private_ws_bytes: 192 * 1024 * 1024,
                    is_foreground: false,
                    access: AccessLevel::Full,
                }],
            },
        };

        let snapshot = source.sample().expect("fake source should succeed");
        assert_eq!(snapshot.processes.len(), 1);
        assert_eq!(snapshot.processes[0].pid, 4242);

        let pulse = healthy_pulse("2026-12-01T00:00:00Z".to_string(), snapshot.system);
        assert_eq!(pulse.level, PulseLevel::Ok);
        assert_eq!(pulse.sentence, "Plenty of room. Nothing is climbing.");
    }
}
