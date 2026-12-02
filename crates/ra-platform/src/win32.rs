use std::ffi::c_void;
use std::mem::size_of;

use ra_core::{PlatformError, SystemMemory};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::ProcessStatus::{
    GetPerformanceInfo, GetProcessMemoryInfo, PERFORMANCE_INFORMATION, PROCESS_MEMORY_COUNTERS,
    PROCESS_MEMORY_COUNTERS_EX, PROCESS_MEMORY_COUNTERS_EX2,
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
