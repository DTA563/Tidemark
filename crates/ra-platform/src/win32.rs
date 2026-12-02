use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;

use ra_core::{PlatformError, SystemMemory};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, HANDLE, WIN32_ERROR,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::ProcessStatus::{
    GetPerformanceInfo, GetProcessMemoryInfo, PERFORMANCE_INFORMATION, PROCESS_MEMORY_COUNTERS,
    PROCESS_MEMORY_COUNTERS_EX, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_EXPAND_SZ,
    REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_QUIET_TIME,
    QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessMemory {
    pub commit_bytes: u64,
    pub private_ws_bytes: u64,
    pub working_set_bytes: u64,
}

struct ProcessHandle(HANDLE);

impl ProcessHandle {
    fn open_limited(pid: u32) -> Option<Self> {
        if pid == 0 {
            return None;
        }
        // SAFETY: `OpenProcess` is called with least-privilege `PROCESS_QUERY_LIMITED_INFORMATION`
        // and no inheritance. Any non-error return yields a valid handle owned by `ProcessHandle`
        // until `Drop`.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        if handle.is_invalid() {
            return None;
        }
        Some(Self(handle))
    }
}

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is an open process handle owned exclusively by this RAII wrapper
            // and has not been closed yet.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

fn to_u64(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

fn struct_size_u32<T>() -> u32 {
    u32::try_from(size_of::<T>()).unwrap_or(u32::MAX)
}

fn wide_z(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn read_system_memory() -> Result<SystemMemory, PlatformError> {
    let mut info = PERFORMANCE_INFORMATION {
        cb: struct_size_u32::<PERFORMANCE_INFORMATION>(),
        ..Default::default()
    };

    // SAFETY: `info` is stack-allocated with `info.cb` initialized to its exact byte size.
    unsafe { GetPerformanceInfo(&mut info, info.cb) }
        .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;

    let page = to_u64(info.PageSize);
    let phys_total = to_u64(info.PhysicalTotal).saturating_mul(page);
    let phys_avail = to_u64(info.PhysicalAvailable).saturating_mul(page);
    let commit_total = to_u64(info.CommitTotal).saturating_mul(page);
    let commit_limit = to_u64(info.CommitLimit).saturating_mul(page);

    Ok(SystemMemory {
        phys_total,
        phys_avail,
        commit_total,
        commit_limit,
        high_water_commit: commit_total,
    })
}

pub fn read_process_memory(pid: u32) -> Option<ProcessMemory> {
    let handle = ProcessHandle::open_limited(pid)?;

    let mut ex2 = PROCESS_MEMORY_COUNTERS_EX2 {
        cb: struct_size_u32::<PROCESS_MEMORY_COUNTERS_EX2>(),
        ..Default::default()
    };
    // SAFETY: `handle.0` is a valid `PROCESS_QUERY_LIMITED_INFORMATION` handle and `ex2` is
    // zero-initialized with `cb = size_of::<PROCESS_MEMORY_COUNTERS_EX2>()`. Windows accepts
    // extended counters structs via `*mut PROCESS_MEMORY_COUNTERS` when `cb` specifies the size.
    let ex2_ok = unsafe {
        GetProcessMemoryInfo(
            handle.0,
            (&mut ex2 as *mut PROCESS_MEMORY_COUNTERS_EX2).cast::<PROCESS_MEMORY_COUNTERS>(),
            ex2.cb,
        )
    }
    .is_ok();

    if ex2_ok {
        return Some(ProcessMemory {
            commit_bytes: to_u64(ex2.PrivateUsage),
            private_ws_bytes: to_u64(ex2.PrivateWorkingSetSize),
            working_set_bytes: to_u64(ex2.WorkingSetSize),
        });
    }

    let mut ex = PROCESS_MEMORY_COUNTERS_EX {
        cb: struct_size_u32::<PROCESS_MEMORY_COUNTERS_EX>(),
        ..Default::default()
    };
    // SAFETY: `handle.0` is valid and `ex` has `cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>()`.
    unsafe {
        GetProcessMemoryInfo(
            handle.0,
            (&mut ex as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(),
            ex.cb,
        )
    }
    .ok()?;

    Some(ProcessMemory {
        commit_bytes: to_u64(ex.PrivateUsage),
        private_ws_bytes: to_u64(ex.WorkingSetSize),
        working_set_bytes: to_u64(ex.WorkingSetSize),
    })
}

pub fn foreground_pid() -> Option<u32> {
    // SAFETY: `GetForegroundWindow` takes no pointers and returns a null `HWND` if no window is active.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() {
        return None;
    }

    let mut pid: u32 = 0;
    // SAFETY: `hwnd` was checked non-null/valid above and `pid` is a valid aligned stack `u32`.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

pub fn is_quiet_or_fullscreen() -> bool {
    // SAFETY: `SHQueryUserNotificationState` writes into a stack-allocated out-parameter managed
    // by the `windows` crate binding and takes no caller-owned pointers or handles.
    let Ok(state) = (unsafe { SHQueryUserNotificationState() }) else {
        return false;
    };
    matches!(
        state,
        QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE | QUNS_QUIET_TIME
    )
}

fn query_version_translations(block: &[u8]) -> Vec<(u16, u16)> {
    let subblock = wide_z(r"\VarFileInfo\Translation");
    let mut ptr: *mut c_void = std::ptr::null_mut();
    let mut len: u32 = 0;

    // SAFETY: `block` is a valid version-info resource buffer populated by `GetFileVersionInfoW`
    // and `subblock` is NUL-terminated UTF-16. `VerQueryValueW` only yields pointers inside `block`.
    let ok = unsafe {
        VerQueryValueW(
            block.as_ptr().cast::<c_void>(),
            PCWSTR::from_raw(subblock.as_ptr()),
            &mut ptr,
            &mut len,
        )
    }
    .as_bool();

    if !ok || ptr.is_null() || len == 0 {
        return Vec::new();
    }

    let pair_size = size_of::<[u16; 2]>();
    let count = (len as usize) / pair_size;
    let mut pairs = Vec::with_capacity(count);
    let pair_ptr = ptr.cast::<[u16; 2]>();
    for idx in 0..count {
        // SAFETY: `VerQueryValueW` guarantees `len` bytes are readable at `ptr` within `block`,
        // and `read_unaligned` avoids alignment assumptions on PE resource data.
        let [lang, codepage] = unsafe { pair_ptr.add(idx).read_unaligned() };
        pairs.push((lang, codepage));
    }
    pairs
}

fn query_company_name(block: &[u8], lang: u16, codepage: u16) -> Option<String> {
    let subblock = wide_z(&format!(
        r"\StringFileInfo\{lang:04x}{codepage:04x}\CompanyName"
    ));
    let mut ptr: *mut c_void = std::ptr::null_mut();
    let mut len: u32 = 0;

    // SAFETY: `block` was populated by `GetFileVersionInfoW` and `subblock` is NUL-terminated UTF-16.
    let ok = unsafe {
        VerQueryValueW(
            block.as_ptr().cast::<c_void>(),
            PCWSTR::from_raw(subblock.as_ptr()),
            &mut ptr,
            &mut len,
        )
    }
    .as_bool();

    if !ok || ptr.is_null() || len == 0 {
        return None;
    }

    let code_units = len as usize;
    let utf16_ptr = ptr.cast::<u16>();
    let mut units = Vec::with_capacity(code_units);
    for idx in 0..code_units {
        // SAFETY: `VerQueryValueW` reports `len` UTF-16 code units readable inside `block`,
        // and `read_unaligned` handles arbitrary resource offsets.
        let unit = unsafe { utf16_ptr.add(idx).read_unaligned() };
        if unit == 0 {
            break;
        }
        units.push(unit);
    }

    let value = String::from_utf16_lossy(&units);
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub fn read_exe_publisher(exe_path: &str) -> Option<String> {
    let wide_path = wide_z(exe_path);
    let mut handle_unused: u32 = 0;

    // SAFETY: `wide_path` is NUL-terminated UTF-16 and `handle_unused` is a valid stack pointer.
    let size = unsafe {
        GetFileVersionInfoSizeW(
            PCWSTR::from_raw(wide_path.as_ptr()),
            Some(&mut handle_unused),
        )
    };
    if size == 0 {
        return None;
    }

    let mut block = vec![0u8; size as usize];
    // SAFETY: `wide_path` is NUL-terminated UTF-16 and `block` has length `size`.
    unsafe {
        GetFileVersionInfoW(
            PCWSTR::from_raw(wide_path.as_ptr()),
            Some(0),
            size,
            block.as_mut_ptr().cast::<c_void>(),
        )
    }
    .ok()?;

    let mut candidates = query_version_translations(&block);
    candidates.push((0x0409, 0x04B0));
    candidates.push((0x0409, 0x04E4));

    for (lang, codepage) in candidates {
        if let Some(company) = query_company_name(&block, lang, codepage) {
            return Some(company);
        }
    }

    None
}

const AUTOSTART_RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AUTOSTART_VALUE_NAME: &str = "Tidemark";

struct RegKeyHandle(HKEY);

impl RegKeyHandle {
    fn open_hkcu_run(access: REG_SAM_FLAGS) -> Result<Option<Self>, PlatformError> {
        let subkey = wide_z(AUTOSTART_RUN_SUBKEY);
        let mut key = HKEY::default();
        // SAFETY: `HKEY_CURRENT_USER` is a predefined root registry key, `subkey` is a valid
        // NUL-terminated UTF-16 string, and `key` is a valid stack-allocated out-parameter.
        let status: WIN32_ERROR = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR::from_raw(subkey.as_ptr()),
                Some(0),
                access,
                &mut key,
            )
        };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if status != ERROR_SUCCESS {
            return Err(PlatformError::SystemMetrics(format!(
                "failed to open HKCU Run key (win32 error {})",
                status.0
            )));
        }
        Ok(Some(Self(key)))
    }

    fn create_or_open_hkcu_run(access: REG_SAM_FLAGS) -> Result<Self, PlatformError> {
        let subkey = wide_z(AUTOSTART_RUN_SUBKEY);
        let mut key = HKEY::default();
        // SAFETY: `HKEY_CURRENT_USER` is a predefined root registry key, `subkey` is a valid
        // NUL-terminated UTF-16 string, and `key` is a valid stack-allocated out-parameter.
        let status: WIN32_ERROR = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR::from_raw(subkey.as_ptr()),
                Some(0),
                None,
                REG_OPTION_NON_VOLATILE,
                access,
                None,
                &mut key,
                None,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(PlatformError::SystemMetrics(format!(
                "failed to open or create HKCU Run key (win32 error {})",
                status.0
            )));
        }
        Ok(Self(key))
    }
}

impl Drop for RegKeyHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is a valid open registry key handle owned exclusively by this
            // RAII wrapper and has not been closed yet.
            let _ = unsafe { RegCloseKey(self.0) };
        }
    }
}

pub fn format_autostart_command(exe_path: &Path) -> String {
    let raw = exe_path.to_string_lossy();
    let trimmed = raw.trim();
    let normalized = trimmed.strip_prefix(r"\\?\").unwrap_or(trimmed);
    format!("\"{normalized}\" --minimized")
}

fn encode_reg_sz_bytes(value: &str) -> Vec<u8> {
    let units = wide_z(value);
    let mut bytes = Vec::with_capacity(units.len() * 2);
    for unit in units {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

fn decode_reg_sz_bytes(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 2 {
        return None;
    }
    let (chunks, _) = bytes.as_chunks::<2>();
    let mut units = Vec::with_capacity(chunks.len());
    for &[lo, hi] in chunks {
        let unit = u16::from_le_bytes([lo, hi]);
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    let decoded = String::from_utf16_lossy(&units);
    let trimmed = decoded.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn is_autostart_reg_value(value_type: REG_VALUE_TYPE, bytes: &[u8]) -> bool {
    (value_type == REG_SZ || value_type == REG_EXPAND_SZ) && decode_reg_sz_bytes(bytes).is_some()
}

pub fn set_autostart(enabled: bool, exe_path: &Path) -> Result<(), PlatformError> {
    let value_name = wide_z(AUTOSTART_VALUE_NAME);
    if enabled {
        let exe_trimmed = exe_path.to_string_lossy();
        if exe_trimmed.trim().is_empty() {
            return Err(PlatformError::SystemMetrics(
                "autostart executable path cannot be empty".to_string(),
            ));
        }
        let key = RegKeyHandle::create_or_open_hkcu_run(KEY_SET_VALUE)?;
        let command = format_autostart_command(exe_path);
        let bytes = encode_reg_sz_bytes(&command);
        // SAFETY: `key.0` is an open HKCU Run key with `KEY_SET_VALUE`, `value_name` is
        // NUL-terminated UTF-16, and `bytes` is a valid NUL-terminated UTF-16 `REG_SZ` buffer.
        let status: WIN32_ERROR = unsafe {
            RegSetValueExW(
                key.0,
                PCWSTR::from_raw(value_name.as_ptr()),
                Some(0),
                REG_SZ,
                Some(&bytes),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(PlatformError::SystemMetrics(format!(
                "failed to write HKCU Run autostart value (win32 error {})",
                status.0
            )));
        }
        Ok(())
    } else {
        let Some(key) = RegKeyHandle::open_hkcu_run(KEY_SET_VALUE)? else {
            return Ok(());
        };
        // SAFETY: `key.0` is an open HKCU Run key with `KEY_SET_VALUE` and `value_name` is
        // NUL-terminated UTF-16.
        let status: WIN32_ERROR =
            unsafe { RegDeleteValueW(key.0, PCWSTR::from_raw(value_name.as_ptr())) };
        if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(PlatformError::SystemMetrics(format!(
                "failed to remove HKCU Run autostart value (win32 error {})",
                status.0
            )))
        }
    }
}

pub fn is_autostart_enabled() -> Result<bool, PlatformError> {
    let Some(key) = RegKeyHandle::open_hkcu_run(KEY_QUERY_VALUE)? else {
        return Ok(false);
    };
    let value_name = wide_z(AUTOSTART_VALUE_NAME);
    let mut value_type = REG_VALUE_TYPE::default();
    let mut buf = vec![0u8; 1024];
    let mut buf_len = u32::try_from(buf.len()).unwrap_or(u32::MAX);

    // SAFETY: `key.0` is an open HKCU Run key with `KEY_QUERY_VALUE`, `value_name` is
    // NUL-terminated UTF-16, and `buf` provides `buf_len` writable bytes.
    let mut status: WIN32_ERROR = unsafe {
        RegQueryValueExW(
            key.0,
            PCWSTR::from_raw(value_name.as_ptr()),
            None,
            Some(&mut value_type),
            Some(buf.as_mut_ptr()),
            Some(&mut buf_len),
        )
    };

    if status == ERROR_MORE_DATA {
        let needed = usize::try_from(buf_len).unwrap_or(0);
        if needed == 0 || needed > 65_536 {
            return Ok(false);
        }
        buf.resize(needed, 0);
        // SAFETY: `buf` has been resized to the exact `buf_len` bytes reported by Windows.
        status = unsafe {
            RegQueryValueExW(
                key.0,
                PCWSTR::from_raw(value_name.as_ptr()),
                None,
                Some(&mut value_type),
                Some(buf.as_mut_ptr()),
                Some(&mut buf_len),
            )
        };
    }

    if status == ERROR_FILE_NOT_FOUND {
        return Ok(false);
    }
    if status != ERROR_SUCCESS {
        return Err(PlatformError::SystemMetrics(format!(
            "failed to query HKCU Run autostart value (win32 error {})",
            status.0
        )));
    }

    let valid_len = usize::try_from(buf_len).unwrap_or(0).min(buf.len());
    Ok(is_autostart_reg_value(value_type, &buf[..valid_len]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_autostart_command_with_quotes_and_minimized_flag() {
        let cmd = format_autostart_command(Path::new(r"C:\Program Files\Tidemark\Tidemark.exe"));
        assert_eq!(
            cmd,
            r#""C:\Program Files\Tidemark\Tidemark.exe" --minimized"#
        );
    }

    #[test]
    fn strips_verbatim_prefix_in_autostart_command() {
        let cmd = format_autostart_command(Path::new(
            r"\\?\C:\Users\dev\AppData\Local\Programs\Tidemark\ra-app.exe",
        ));
        assert_eq!(
            cmd,
            r#""C:\Users\dev\AppData\Local\Programs\Tidemark\ra-app.exe" --minimized"#
        );
    }

    #[test]
    fn round_trips_reg_sz_utf16_encoding_and_validates_types() {
        let sample = r#""C:\Apps\Tidemark\Tidemark.exe" --minimized"#;
        let encoded = encode_reg_sz_bytes(sample);
        assert_eq!(decode_reg_sz_bytes(&encoded).as_deref(), Some(sample));
        assert!(is_autostart_reg_value(REG_SZ, &encoded));
        assert!(is_autostart_reg_value(REG_EXPAND_SZ, &encoded));
        assert!(!is_autostart_reg_value(REG_VALUE_TYPE(4), &encoded));
        assert!(!is_autostart_reg_value(REG_SZ, &encode_reg_sz_bytes("   ")));
        assert!(!is_autostart_reg_value(REG_SZ, &[]));
    }

    #[test]
    fn set_autostart_rejects_empty_path_before_touching_registry() {
        assert!(set_autostart(true, Path::new("")).is_err());
        assert!(set_autostart(true, Path::new("   ")).is_err());
    }
}
