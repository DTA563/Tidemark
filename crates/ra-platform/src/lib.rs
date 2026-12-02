use std::time::{SystemTime, UNIX_EPOCH};

use ra_core::{
    AccessLevel, PlatformError, ProcessSample, ProcessSource, SystemMemory, SystemSnapshot,
};
use sysinfo::{MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

pub struct WindowsProcessSource {
    sys: System,
}

impl WindowsProcessSource {
    pub fn new() -> Result<Self, PlatformError> {
        let sys = System::new().map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;
        Ok(Self { sys })
    }
}

impl ProcessSource for WindowsProcessSource {
    fn sample(&mut self) -> Result<SystemSnapshot, PlatformError> {
        self.sys
            .refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram().with_swap());
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_memory()
                .with_exe(UpdateKind::OnlyIfNotSet),
        );

        let ts_unix_s = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
            .unwrap_or(0);

        let phys_total = self.sys.total_memory();
        let phys_avail = self.sys.available_memory();
        let commit_total = self.sys.used_memory().saturating_add(self.sys.used_swap());
        let commit_limit = phys_total.saturating_add(self.sys.total_swap());

        let system = SystemMemory {
            phys_total,
            phys_avail,
            commit_total,
            commit_limit,
            high_water_commit: commit_total,
        };

        let processes = self
            .sys
            .processes()
            .iter()
            .map(|(pid, proc_info)| {
                let exe_path = proc_info
                    .exe()
                    .map(|path| path.to_string_lossy().into_owned());
                let access = if exe_path.is_some() {
                    AccessLevel::Full
                } else {
                    AccessLevel::Limited
                };
                let mem_bytes = proc_info.memory();

                ProcessSample {
                    pid: pid.as_u32(),
                    name: proc_info.name().to_string_lossy().into_owned(),
                    exe_path,
                    publisher: None,
                    commit_bytes: mem_bytes,
                    private_ws_bytes: mem_bytes,
                    is_foreground: false,
                    access,
                }
            })
            .collect();

        Ok(SystemSnapshot {
            ts_unix_s,
            system,
            processes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_source_samples_live_memory_and_processes() {
        let mut source =
            WindowsProcessSource::new().expect("windows source should initialize cleanly");
        let snapshot = source.sample().expect("live sample should succeed");
        assert!(snapshot.system.phys_total > 0);
        assert!(!snapshot.processes.is_empty());
    }
}
