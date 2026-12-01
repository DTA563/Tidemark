use ra_core::{PlatformError, ProcessSource, SystemMemory, SystemSnapshot};

#[derive(Debug, Default)]
pub struct WindowsProcessSource;

impl WindowsProcessSource {
    pub fn new() -> Self {
        Self
    }
}

impl ProcessSource for WindowsProcessSource {
    fn sample(&mut self) -> Result<SystemSnapshot, PlatformError> {
        // M0 stub: real sysinfo + Win32 GetProcessMemoryInfo/GetPerformanceInfo wired in M1/M2.
        Ok(SystemSnapshot {
            ts_unix_s: 0,
            system: SystemMemory {
                phys_total: 0,
                phys_avail: 0,
                commit_total: 0,
                commit_limit: 0,
                high_water_commit: 0,
            },
            processes: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_stub_samples_without_error() {
        let mut source = WindowsProcessSource::new();
        let snapshot = source.sample().expect("stub source should succeed");
        assert!(snapshot.processes.is_empty());
    }
}
