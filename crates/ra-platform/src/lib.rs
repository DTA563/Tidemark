use std::collections::HashMap;
#[cfg(not(windows))]
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use ra_core::{
    normalize_exe_path, AccessLevel, PlatformError, ProcessSample, ProcessSource, SystemMemory,
    SystemSnapshot,
};
use sysinfo::{MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[cfg(windows)]
mod win32;

#[cfg(windows)]
pub use win32::{format_autostart_command, is_autostart_enabled, set_autostart};

#[cfg(not(windows))]
pub fn format_autostart_command(exe_path: &Path) -> String {
    let raw = exe_path.to_string_lossy();
    let trimmed = raw.trim();
    let normalized = trimmed.strip_prefix(r"\\?\").unwrap_or(trimmed);
    format!("\"{normalized}\" --minimized")
}

#[cfg(not(windows))]
pub fn set_autostart(enabled: bool, exe_path: &Path) -> Result<(), PlatformError> {
    if enabled && exe_path.to_string_lossy().trim().is_empty() {
        return Err(PlatformError::SystemMetrics(
            "autostart executable path cannot be empty".to_string(),
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn is_autostart_enabled() -> Result<bool, PlatformError> {
    Ok(false)
}

const MAX_PUBLISHER_CACHE_ENTRIES: usize = 2048;

pub fn is_quiet_or_fullscreen() -> bool {
    #[cfg(windows)]
    {
        win32::is_quiet_or_fullscreen()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub struct WindowsProcessSource {
    sys: System,
    publisher_cache: HashMap<String, Option<String>>,
}

impl WindowsProcessSource {
    pub fn new() -> Result<Self, PlatformError> {
        let sys = System::new().map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;
        Ok(Self {
            sys,
            publisher_cache: HashMap::new(),
        })
    }

    fn resolve_publisher(&mut self, exe_path: Option<&str>) -> Option<String> {
        let path = exe_path?;
        if let Some(cached) = self.publisher_cache.get(path) {
            return cached.clone();
        }

        #[cfg(windows)]
        let resolved = win32::read_exe_publisher(path);
        #[cfg(not(windows))]
        let resolved: Option<String> = None;

        if self.publisher_cache.len() >= MAX_PUBLISHER_CACHE_ENTRIES {
            self.publisher_cache.clear();
        }
        self.publisher_cache
            .insert(path.to_string(), resolved.clone());
        resolved
    }

    fn read_system(&self) -> Result<SystemMemory, PlatformError> {
        #[cfg(windows)]
        {
            win32::read_system_memory()
        }
        #[cfg(not(windows))]
        {
            let phys_total = self.sys.total_memory();
            let phys_avail = self.sys.available_memory();
            let commit_total = self.sys.used_memory().saturating_add(self.sys.used_swap());
            let commit_limit = phys_total.saturating_add(self.sys.total_swap());
            Ok(SystemMemory {
                phys_total,
                phys_avail,
                commit_total,
                commit_limit,
                high_water_commit: commit_total,
            })
        }
    }
}

impl ProcessSource for WindowsProcessSource {
    fn sample(&mut self) -> Result<SystemSnapshot, PlatformError> {
        #[cfg(not(windows))]
        self.sys
            .refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram().with_swap());
        #[cfg(windows)]
        let _ = MemoryRefreshKind::nothing();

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

        let system = self.read_system()?;
        #[cfg(windows)]
        let fg_pid = win32::foreground_pid();
        #[cfg(not(windows))]
        let fg_pid: Option<u32> = None;

        let raw_entries: Vec<(u32, String, Option<String>, u64)> = self
            .sys
            .processes()
            .iter()
            .map(|(pid, proc_info)| {
                let exe_path = proc_info
                    .exe()
                    .map(|path| normalize_exe_path(&path.to_string_lossy()))
                    .filter(|path| !path.is_empty());
                (
                    pid.as_u32(),
                    proc_info.name().to_string_lossy().into_owned(),
                    exe_path,
                    proc_info.memory(),
                )
            })
            .collect();

        let mut processes = Vec::with_capacity(raw_entries.len());
        for (pid, name, exe_path, fallback_mem) in raw_entries {
            #[cfg(windows)]
            let exact = win32::read_process_memory(pid);
            #[cfg(not(windows))]
            let exact: Option<()> = None;

            #[cfg(windows)]
            let (commit_bytes, private_ws_bytes, access) = match exact {
                Some(mem) => (mem.commit_bytes, mem.private_ws_bytes, AccessLevel::Full),
                None => (fallback_mem, fallback_mem, AccessLevel::Limited),
            };
            #[cfg(not(windows))]
            let (commit_bytes, private_ws_bytes, access) = {
                let _ = exact;
                (fallback_mem, fallback_mem, AccessLevel::Limited)
            };

            let publisher = self.resolve_publisher(exe_path.as_deref());

            processes.push(ProcessSample {
                pid,
                name,
                exe_path,
                publisher,
                commit_bytes,
                private_ws_bytes,
                is_foreground: fg_pid == Some(pid),
                access,
            });
        }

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
        assert!(snapshot.system.phys_total >= snapshot.system.phys_avail);
        assert!(snapshot.system.commit_limit >= snapshot.system.commit_total);
        assert!(snapshot.system.commit_total > 0);
        assert!(!snapshot.processes.is_empty());

        let self_pid = std::process::id();
        let current = snapshot
            .processes
            .iter()
            .find(|proc_sample| proc_sample.pid == self_pid)
            .expect("current test process should be present in live snapshot");
        assert_eq!(current.access, AccessLevel::Full);
        assert!(current.commit_bytes > 0);
        assert!(current.private_ws_bytes > 0);
    }

    #[cfg(windows)]
    #[test]
    fn win32_reads_current_process_metrics() {
        let mem = win32::read_process_memory(std::process::id())
            .expect("current process memory should be readable with limited query rights");
        assert!(mem.commit_bytes > 0);
        assert!(mem.private_ws_bytes > 0);
        assert!(mem.private_ws_bytes <= mem.working_set_bytes);
    }

    #[test]
    fn quiet_or_fullscreen_check_returns_cleanly() {
        let _ = is_quiet_or_fullscreen();
    }

    #[test]
    fn read_only_autostart_check_returns_cleanly_without_mutating_registry() {
        match is_autostart_enabled() {
            Ok(_) => {}
            Err(PlatformError::SystemMetrics(msg)) => {
                assert!(!msg.is_empty());
            }
            Err(other) => panic!("unexpected error variant: {other}"),
        }
    }
}
