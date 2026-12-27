use std::ffi::c_void;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};

use ra_core::{PlatformError, SystemMemory};
use windows::core::{w, IInspectable, HSTRING, PCWSTR};
use windows::ApplicationModel::Activation::ActivationKind;
use windows::ApplicationModel::{AppInstance, StartupTask, StartupTaskState};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, APPMODEL_ERROR_NO_PACKAGE, ERROR_ALREADY_EXISTS, ERROR_CANCELLED,
    ERROR_FILE_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER, ERROR_MORE_DATA,
    ERROR_SUCCESS, HANDLE, HWND, LPARAM, LRESULT, RPC_E_CHANGED_MODE, S_FALSE, S_OK, WIN32_ERROR,
    WPARAM,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::{
    GetPerformanceInfo, GetProcessMemoryInfo, PERFORMANCE_INFORMATION, PROCESS_MEMORY_COUNTERS,
    PROCESS_MEMORY_COUNTERS_EX, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE,
    REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileSaveDialog, IFileSaveDialog, SHQueryUserNotificationState, FOS_FORCEFILESYSTEM,
    FOS_OVERWRITEPROMPT, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_QUIET_TIME,
    QUNS_RUNNING_D3D_FULL_SCREEN, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW,
    GetForegroundWindow, GetMessageW, GetWindowLongPtrW, GetWindowThreadProcessId, PostMessageW,
    PostQuitMessage, RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow,
    TranslateMessage, GWLP_USERDATA, MB_OK, MSG, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND,
    PBT_APMSUSPEND, SW_RESTORE, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_NCDESTROY, WM_POWERBROADCAST,
    WM_WTSSESSION_CHANGE, WNDCLASSW, WS_OVERLAPPED, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessMemory {
    pub commit_bytes: u64,
    pub private_ws_bytes: u64,
    pub working_set_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessMemoryStatus {
    Ok(ProcessMemory),
    AccessDenied,
    Exited,
}

struct ProcessHandle(HANDLE);

impl ProcessHandle {
    fn open_limited(pid: u32) -> Result<Self, ProcessMemoryStatus> {
        if pid == 0 {
            return Err(ProcessMemoryStatus::AccessDenied);
        }
        // SAFETY: `OpenProcess` is called with least-privilege `PROCESS_QUERY_LIMITED_INFORMATION`
        // and no inheritance. Any non-error return yields a valid handle owned by `ProcessHandle`
        // until `Drop`.
        match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
            Ok(handle) if !handle.is_invalid() => Ok(Self(handle)),
            Ok(_) => Err(ProcessMemoryStatus::AccessDenied),
            Err(err) => {
                if err.code() == ERROR_INVALID_PARAMETER.to_hresult() {
                    Err(ProcessMemoryStatus::Exited)
                } else {
                    Err(ProcessMemoryStatus::AccessDenied)
                }
            }
        }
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

pub fn read_process_memory_status(pid: u32) -> ProcessMemoryStatus {
    let handle = match ProcessHandle::open_limited(pid) {
        Ok(handle) => handle,
        Err(status) => return status,
    };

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
        return ProcessMemoryStatus::Ok(ProcessMemory {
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
    let ex_ok = unsafe {
        GetProcessMemoryInfo(
            handle.0,
            (&mut ex as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(),
            ex.cb,
        )
    }
    .is_ok();

    if ex_ok {
        ProcessMemoryStatus::Ok(ProcessMemory {
            commit_bytes: to_u64(ex.PrivateUsage),
            private_ws_bytes: to_u64(ex.WorkingSetSize),
            working_set_bytes: to_u64(ex.WorkingSetSize),
        })
    } else {
        ProcessMemoryStatus::AccessDenied
    }
}

#[cfg(test)]
pub fn read_process_memory(pid: u32) -> Option<ProcessMemory> {
    match read_process_memory_status(pid) {
        ProcessMemoryStatus::Ok(mem) => Some(mem),
        ProcessMemoryStatus::AccessDenied | ProcessMemoryStatus::Exited => None,
    }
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
    for fallback in [(0x0409, 0x04B0), (0x0409, 0x04E4)] {
        if !candidates.contains(&fallback) {
            candidates.push(fallback);
        }
    }

    for (lang, codepage) in candidates {
        if let Some(company) = query_company_name(&block, lang, codepage) {
            return Some(company);
        }
    }

    None
}

const AUTOSTART_RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AUTOSTART_VALUE_NAME: &str = "Tidemark";
const MSIX_STARTUP_TASK_ID: &str = "TidemarkStartupTask";

pub struct SingleInstanceGuard(HANDLE);

impl SingleInstanceGuard {
    pub fn acquire(name: &str) -> Result<Option<Self>, PlatformError> {
        let wide_name = wide_z(name);
        // SAFETY: `wide_name` is NUL-terminated UTF-16 and `CreateMutexW` returns either an
        // owned handle (possibly pre-existing) or an error. We immediately inspect `GetLastError`.
        let handle = unsafe { CreateMutexW(None, false, PCWSTR::from_raw(wide_name.as_ptr())) }
            .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;
        if handle.is_invalid() {
            return Err(PlatformError::SystemMetrics(
                "CreateMutexW returned an invalid handle".to_string(),
            ));
        }
        // SAFETY: `GetLastError` reads the calling thread's last-error code set by `CreateMutexW`.
        let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if already_exists {
            // SAFETY: `handle` is open and not returned to the caller, so we close it immediately.
            let _ = unsafe { CloseHandle(handle) };
            return Ok(None);
        }
        Ok(Some(Self(handle)))
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is an open mutex handle owned exclusively by this guard.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

pub fn focus_existing_window(title: &str) -> bool {
    let wide_title = wide_z(title);
    // SAFETY: `wide_title` is a valid NUL-terminated UTF-16 string.
    let Ok(hwnd) = (unsafe { FindWindowW(None, PCWSTR::from_raw(wide_title.as_ptr())) }) else {
        return false;
    };
    if hwnd.is_invalid() {
        return false;
    }
    // SAFETY: `hwnd` is a non-null top-level window returned by `FindWindowW`.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let _ = SetForegroundWindow(hwnd);
    }
    true
}

#[derive(Default)]
struct PowerSessionShared {
    suspended: AtomicBool,
    locked: AtomicBool,
    warmup_drops: AtomicU8,
}

#[derive(Clone)]
pub struct PowerSessionHandle {
    shared: Arc<PowerSessionShared>,
}

impl PowerSessionHandle {
    pub fn is_suspended_or_locked(&self) -> bool {
        self.shared.suspended.load(Ordering::Acquire) || self.shared.locked.load(Ordering::Acquire)
    }

    pub fn consume_warmup_drop(&self) -> bool {
        let mut current = self.shared.warmup_drops.load(Ordering::Acquire);
        while let Some(next) = current.checked_sub(1) {
            match self.shared.warmup_drops.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return true,
                Err(actual) => current = actual,
            }
        }
        false
    }
}

pub struct PowerSessionMonitor {
    shared: Arc<PowerSessionShared>,
    hwnd_raw: isize,
    thread: Option<JoinHandle<()>>,
}

impl PowerSessionMonitor {
    pub fn start() -> Result<Self, PlatformError> {
        let shared = Arc::new(PowerSessionShared::default());
        let thread_shared = Arc::clone(&shared);
        let (tx, rx) = mpsc::sync_channel::<Result<isize, String>>(1);

        let handle = thread::Builder::new()
            .name("tidemark-power-events".to_string())
            .spawn(move || {
                let class_name = wide_z("TidemarkPowerSessionMonitorClass");
                // SAFETY: `GetModuleHandleW(None)` retrieves the current executable HINSTANCE.
                let Ok(hinstance) = (unsafe { GetModuleHandleW(None) }) else {
                    let _ = tx.send(Err("GetModuleHandleW failed".to_string()));
                    return;
                };

                let wc = WNDCLASSW {
                    lpfnWndProc: Some(power_wnd_proc),
                    hInstance: hinstance.into(),
                    lpszClassName: PCWSTR::from_raw(class_name.as_ptr()),
                    ..Default::default()
                };
                // SAFETY: `wc` references a valid window proc and NUL-terminated UTF-16 class name.
                unsafe {
                    let _ = RegisterClassW(&wc);
                }

                // A hidden top-level zero-size `WS_OVERLAPPED` window is required because
                // `HWND_MESSAGE` message-only windows do not receive `WM_POWERBROADCAST`.
                // SAFETY: Valid class name, zero bounds, hidden top-level window owned by this thread.
                let Ok(hwnd) = (unsafe {
                    CreateWindowExW(
                        Default::default(),
                        PCWSTR::from_raw(class_name.as_ptr()),
                        PCWSTR::null(),
                        WS_OVERLAPPED,
                        0,
                        0,
                        0,
                        0,
                        None,
                        None,
                        Some(hinstance.into()),
                        None,
                    )
                }) else {
                    let _ = tx.send(Err("CreateWindowExW failed".to_string()));
                    return;
                };

                let shared_ptr = Arc::into_raw(thread_shared) as isize;
                // SAFETY: `hwnd` was just created on this thread and stores a valid leaked `Arc` raw pointer
                // reclaimed in `WM_NCDESTROY`.
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, shared_ptr);
                    let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
                }

                let _ = tx.send(Ok(hwnd.0 as isize));

                let mut msg = MSG::default();
                // SAFETY: `GetMessageW` drains this thread's message queue until `PostQuitMessage(0)`.
                while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
                    // SAFETY: `msg` was populated by `GetMessageW`.
                    unsafe {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            })
            .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;

        let hwnd_raw = rx
            .recv()
            .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?
            .map_err(PlatformError::SystemMetrics)?;

        Ok(Self {
            shared,
            hwnd_raw,
            thread: Some(handle),
        })
    }

    pub fn handle(&self) -> PowerSessionHandle {
        PowerSessionHandle {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl Drop for PowerSessionMonitor {
    fn drop(&mut self) {
        if self.hwnd_raw != 0 {
            let hwnd = HWND(self.hwnd_raw as *mut c_void);
            // SAFETY: `hwnd_raw` is the live monitor window handle posted `WM_CLOSE` to exit cleanly.
            let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

unsafe extern "system" fn power_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: `GWLP_USERDATA` holds either 0 or an `Arc<PowerSessionShared>` raw pointer
    // stored after `CreateWindowExW` and reclaimed only once in `WM_NCDESTROY`.
    let shared_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const PowerSessionShared;

    match msg {
        WM_POWERBROADCAST => {
            if !shared_ptr.is_null() {
                // SAFETY: `shared_ptr` remains valid until `WM_NCDESTROY`.
                let shared = unsafe { &*shared_ptr };
                match u32::try_from(wparam.0).unwrap_or(u32::MAX) {
                    PBT_APMSUSPEND => {
                        shared.suspended.store(true, Ordering::Release);
                    }
                    PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                        shared.suspended.store(false, Ordering::Release);
                        shared.warmup_drops.store(2, Ordering::Release);
                    }
                    _ => {}
                }
            }
            LRESULT(1)
        }
        WM_WTSSESSION_CHANGE => {
            if !shared_ptr.is_null() {
                // SAFETY: `shared_ptr` remains valid until `WM_NCDESTROY`.
                let shared = unsafe { &*shared_ptr };
                match u32::try_from(wparam.0).unwrap_or(u32::MAX) {
                    WTS_SESSION_LOCK => {
                        shared.locked.store(true, Ordering::Release);
                    }
                    WTS_SESSION_UNLOCK => {
                        shared.locked.store(false, Ordering::Release);
                        shared.warmup_drops.store(2, Ordering::Release);
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            // SAFETY: `hwnd` is owned by this thread's message loop.
            let _ = unsafe { DestroyWindow(hwnd) };
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: Unregister matching the registration done on creation and quit the loop.
            unsafe {
                let _ = WTSUnRegisterSessionNotification(hwnd);
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_NCDESTROY => {
            if !shared_ptr.is_null() {
                // SAFETY: Reclaims the single leaked `Arc::into_raw` reference on final destruction.
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    drop(Arc::from_raw(shared_ptr));
                }
            }
            // SAFETY: Standard window destruction forwarding.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        // SAFETY: Unhandled messages are forwarded to `DefWindowProcW`.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

const UNPACKED_TOAST_AUMID: &str = "dev.tidemark.app";

struct WinRtMtaGuard {
    should_uninit: bool,
}

impl WinRtMtaGuard {
    fn init() -> Result<Self, PlatformError> {
        // SAFETY: `RoInitialize` initializes the WinRT apartment on the current thread.
        // We call `RoUninitialize` on drop only when `RoInitialize` returned `S_OK` or `S_FALSE`.
        let hr = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        match hr {
            Ok(()) => Ok(Self {
                should_uninit: true,
            }),
            Err(err) if err.code() == S_FALSE => Ok(Self {
                should_uninit: true,
            }),
            Err(err) if err.code() == RPC_E_CHANGED_MODE => Ok(Self {
                should_uninit: false,
            }),
            Err(err) => Err(PlatformError::SystemMetrics(err.to_string())),
        }
    }
}

impl Drop for WinRtMtaGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: Matches a successful `RoInitialize` on this thread.
            unsafe { RoUninitialize() };
        }
    }
}

struct ComStaGuard {
    should_uninit: bool,
}

impl ComStaGuard {
    fn init() -> Result<Self, PlatformError> {
        // SAFETY: Initializes COM as STA on the current thread for Shell file dialogs.
        // Only calls `CoUninitialize` on drop when `S_OK` or `S_FALSE` was returned.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        if hr == S_OK || hr == S_FALSE {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self {
                should_uninit: false,
            })
        } else {
            Err(PlatformError::SystemMetrics(format!(
                "CoInitializeEx failed (HRESULT 0x{:08x})",
                hr.0
            )))
        }
    }
}

impl Drop for ComStaGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: Matches a successful `CoInitializeEx` on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

fn run_on_winrt_mta<T, F>(work: F) -> Result<T, PlatformError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, PlatformError> + Send + 'static,
{
    let handle = thread::Builder::new()
        .name("tidemark-winrt-mta".to_string())
        .spawn(move || {
            let _guard = WinRtMtaGuard::init()?;
            work()
        })
        .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;

    handle
        .join()
        .map_err(|_| PlatformError::SystemMetrics("WinRT worker thread panicked".to_string()))?
}

pub fn play_quiet_chime() {
    // SAFETY: `MessageBeep(MB_OK)` plays the user's standard system alert chime and takes no pointers.
    unsafe {
        let _ = MessageBeep(MB_OK);
    }
}

fn pick_save_path(
    default_filename: &str,
    filter_name: &'static str,
    filter_spec: &'static str,
    default_ext: &'static str,
) -> Result<Option<PathBuf>, PlatformError> {
    let default_name = default_filename.to_string();
    let handle = thread::Builder::new()
        .name("tidemark-save-dialog".to_string())
        .spawn(move || {
            let _com = ComStaGuard::init()?;
            // SAFETY: COM is initialized on this dedicated STA thread, all pointers are valid
            // stack/UTF-16 buffers, and the `IShellItem::GetDisplayName` allocation is freed
            // with `CoTaskMemFree`.
            unsafe {
                let dialog: IFileSaveDialog =
                    CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL)
                        .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;

                let mut flags = dialog
                    .GetOptions()
                    .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;
                flags |= FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM;
                dialog
                    .SetOptions(flags)
                    .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;

                let filter_name_w = wide_z(filter_name);
                let filter_spec_w = wide_z(filter_spec);
                let filters = [
                    COMDLG_FILTERSPEC {
                        pszName: PCWSTR::from_raw(filter_name_w.as_ptr()),
                        pszSpec: PCWSTR::from_raw(filter_spec_w.as_ptr()),
                    },
                    COMDLG_FILTERSPEC {
                        pszName: w!("All files (*.*)"),
                        pszSpec: w!("*.*"),
                    },
                ];
                dialog
                    .SetFileTypes(&filters)
                    .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;
                dialog
                    .SetFileTypeIndex(1)
                    .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;
                let default_ext_w = wide_z(default_ext);
                dialog
                    .SetDefaultExtension(PCWSTR::from_raw(default_ext_w.as_ptr()))
                    .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;

                let default_name_w = wide_z(&default_name);
                dialog
                    .SetFileName(PCWSTR::from_raw(default_name_w.as_ptr()))
                    .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;

                match dialog.Show(None) {
                    Ok(()) => {}
                    Err(err) if err.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
                    Err(err) => return Err(PlatformError::SystemMetrics(err.to_string())),
                }

                let item = dialog
                    .GetResult()
                    .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;
                let pwstr = item
                    .GetDisplayName(SIGDN_FILESYSPATH)
                    .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;
                let path_result = pwstr.to_string();
                CoTaskMemFree(Some(pwstr.0.cast()));
                let path_str =
                    path_result.map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;
                if path_str.trim().is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(PathBuf::from(path_str)))
                }
            }
        })
        .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;

    handle.join().map_err(|_| {
        PlatformError::SystemMetrics("Save dialog worker thread panicked".to_string())
    })?
}

pub fn pick_csv_save_path(default_filename: &str) -> Result<Option<PathBuf>, PlatformError> {
    pick_save_path(default_filename, "CSV files (*.csv)", "*.csv", "csv")
}

pub fn pick_text_save_path(default_filename: &str) -> Result<Option<PathBuf>, PlatformError> {
    pick_save_path(default_filename, "Text files (*.txt)", "*.txt", "txt")
}

fn extract_exe_name_from_command(cmd: &str) -> Option<String> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }
    let raw_target = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next()?
    } else if let Some(exe_idx) = trimmed.to_ascii_lowercase().find(".exe") {
        &trimmed[..exe_idx + 4]
    } else {
        trimmed.split_whitespace().next()?
    };
    let basename = raw_target
        .rsplit(['\\', '/'])
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let lower = basename.to_ascii_lowercase();
    if lower.ends_with(".lnk") || lower.ends_with(".cmd") || lower.ends_with(".bat") {
        let stem = lower
            .rsplit_once('.')
            .map(|(head, _)| head)
            .unwrap_or(&lower);
        (!stem.is_empty()).then(|| stem.to_string())
    } else {
        Some(lower)
    }
}

fn enum_run_key_entries(root: HKEY, source_label: &str) -> Vec<(String, String, String)> {
    let subkey = wide_z(AUTOSTART_RUN_SUBKEY);
    let mut key = HKEY::default();
    // SAFETY: `root` is a predefined registry root key (`HKEY_CURRENT_USER` / `HKEY_LOCAL_MACHINE`),
    // `subkey` is NUL-terminated UTF-16, and `key` is a valid out-parameter.
    let status = unsafe {
        RegOpenKeyExW(
            root,
            PCWSTR::from_raw(subkey.as_ptr()),
            Some(0),
            KEY_QUERY_VALUE,
            &mut key,
        )
    };
    if status != ERROR_SUCCESS {
        return Vec::new();
    }
    let key_guard = RegKeyHandle(key);
    let mut entries = Vec::new();

    for index in 0..512_u32 {
        let mut name_buf = vec![0u16; 512];
        let mut name_len = u32::try_from(name_buf.len()).unwrap_or(512);
        let mut val_type = 0_u32;
        let mut data_buf = vec![0u8; 2048];
        let mut data_len = u32::try_from(data_buf.len()).unwrap_or(2048);

        // SAFETY: `key_guard.0` is open with `KEY_QUERY_VALUE`; buffers and lengths match.
        let enum_status = unsafe {
            RegEnumValueW(
                key_guard.0,
                index,
                Some(windows::core::PWSTR::from_raw(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                Some(&mut val_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            )
        };
        if enum_status != ERROR_SUCCESS {
            break;
        }
        let vt = REG_VALUE_TYPE(val_type);
        let valid_data_len = usize::try_from(data_len).unwrap_or(0).min(data_buf.len());
        if (vt != REG_SZ && vt != REG_EXPAND_SZ) || valid_data_len == 0 {
            continue;
        }
        let valid_name_len = usize::try_from(name_len).unwrap_or(0).min(name_buf.len());
        let name = String::from_utf16_lossy(&name_buf[..valid_name_len])
            .trim()
            .to_string();
        if name.is_empty() {
            continue;
        }
        let Some(cmd) = decode_reg_sz_bytes(&data_buf[..valid_data_len]) else {
            continue;
        };
        let Some(exe_name) = extract_exe_name_from_command(&cmd) else {
            continue;
        };
        entries.push((name, exe_name, source_label.to_string()));
    }

    entries
}

pub fn list_user_startup_apps() -> Vec<(String, String, String)> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();

    for (name, exe, source) in enum_run_key_entries(HKEY_CURRENT_USER, "User startup") {
        if seen.insert(exe.clone()) {
            out.push((name, exe, source));
        }
    }
    for (name, exe, source) in enum_run_key_entries(HKEY_LOCAL_MACHINE, "Windows startup") {
        if seen.insert(exe.clone()) {
            out.push((name, exe, source));
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let startup_dir = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup");
        if let Ok(read_dir) = std::fs::read_dir(startup_dir) {
            for item in read_dir.flatten() {
                let path = item.path();
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default();
                if !matches!(ext.as_str(), "lnk" | "exe" | "cmd" | "bat") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let display = stem.trim().to_string();
                let key = display.to_ascii_lowercase();
                if !display.is_empty() && seen.insert(key.clone()) {
                    let exe_name = if ext == "exe" {
                        format!("{key}.exe")
                    } else {
                        key
                    };
                    out.push((display, exe_name, "Startup folder".to_string()));
                }
            }
        }
    }

    out
}

pub fn is_packaged_msix() -> bool {
    let mut len: u32 = 0;
    // SAFETY: Passing `None` buffer with `len = 0` queries whether current process has package identity.
    let status = unsafe { GetCurrentPackageFullName(&mut len, None) };
    status != APPMODEL_ERROR_NO_PACKAGE
        && (status == ERROR_INSUFFICIENT_BUFFER || status == ERROR_SUCCESS)
}

pub fn is_startup_task_activation() -> bool {
    if !is_packaged_msix() {
        return false;
    }
    run_on_winrt_mta(|| {
        let Ok(args) = AppInstance::GetActivatedEventArgs() else {
            return Ok(false);
        };
        Ok(args
            .Kind()
            .map(|kind| kind == ActivationKind::StartupTask)
            .unwrap_or(false))
    })
    .unwrap_or(false)
}

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_control() && !matches!(ch, '\t' | '\n' | '\r') {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn build_leak_toast_xml(title: &str, body: &str) -> String {
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        escape_xml(title),
        escape_xml(body)
    )
}

pub fn show_leak_toast<F>(title: &str, body: &str, on_activate: F) -> Result<(), PlatformError>
where
    F: Fn() + Send + Sync + 'static,
{
    let doc = XmlDocument::new().map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;
    let xml = HSTRING::from(build_leak_toast_xml(title, body));
    doc.LoadXml(&xml)
        .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;

    let toast = ToastNotification::CreateToastNotification(&doc)
        .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;

    let handler = TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, _| {
        on_activate();
        Ok(())
    });
    toast
        .Activated(&handler)
        .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;

    let notifier = if is_packaged_msix() {
        ToastNotificationManager::CreateToastNotifier()
    } else {
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(UNPACKED_TOAST_AUMID))
    }
    .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;

    notifier
        .Show(&toast)
        .map_err(|err| PlatformError::SystemMetrics(err.to_string()))
}

fn set_packaged_autostart(enabled: bool) -> Result<(), PlatformError> {
    run_on_winrt_mta(move || {
        let task_id = HSTRING::from(MSIX_STARTUP_TASK_ID);
        let task = StartupTask::GetAsync(&task_id)
            .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?
            .join()
            .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;

        if enabled {
            let state = task
                .RequestEnableAsync()
                .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?
                .join()
                .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;
            match state {
                StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy => Ok(()),
                StartupTaskState::DisabledByUser => Err(PlatformError::SystemMetrics(
                    "Startup is disabled by user in Windows Startup Apps settings".to_string(),
                )),
                StartupTaskState::DisabledByPolicy => Err(PlatformError::SystemMetrics(
                    "Startup is disabled by Windows group policy".to_string(),
                )),
                _ => Err(PlatformError::SystemMetrics(
                    "Windows did not enable the startup task".to_string(),
                )),
            }
        } else {
            task.Disable()
                .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;
            Ok(())
        }
    })
}

fn is_packaged_autostart_enabled() -> Result<bool, PlatformError> {
    run_on_winrt_mta(|| {
        let task_id = HSTRING::from(MSIX_STARTUP_TASK_ID);
        let task = StartupTask::GetAsync(&task_id)
            .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?
            .join()
            .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;
        let state = task
            .State()
            .map_err(|err| PlatformError::SystemMetrics(err.to_string()))?;
        Ok(matches!(
            state,
            StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy
        ))
    })
}

pub fn remove_hkcu_run_autostart() -> Result<(), PlatformError> {
    let Some(key) = RegKeyHandle::open_hkcu_run(KEY_SET_VALUE)? else {
        return Ok(());
    };
    let value_name = wide_z(AUTOSTART_VALUE_NAME);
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
    if is_packaged_msix() {
        return set_packaged_autostart(enabled);
    }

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
    if is_packaged_msix() {
        return is_packaged_autostart_enabled();
    }

    let Some(key) = RegKeyHandle::open_hkcu_run(KEY_QUERY_VALUE)? else {
        return Ok(false);
    };
    let value_name = wide_z(AUTOSTART_VALUE_NAME);
    let mut value_type = REG_VALUE_TYPE::default();
    let mut buf = vec![0u8; 1024];
    let mut buf_len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
    let mut status = ERROR_MORE_DATA;

    for _ in 0..3 {
        // SAFETY: `key.0` is an open HKCU Run key with `KEY_QUERY_VALUE`, `value_name` is
        // NUL-terminated UTF-16, and `buf` provides `buf_len` writable bytes.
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
        if status != ERROR_MORE_DATA {
            break;
        }
        let needed = usize::try_from(buf_len).unwrap_or(0);
        if needed == 0 || needed > 65_536 {
            return Ok(false);
        }
        buf.resize(needed, 0);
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

    #[test]
    fn escapes_xml_special_chars_and_control_bytes_in_toast_payload() {
        let xml = build_leak_toast_xml(
            "Foo & <Bar> \"Baz\"",
            "Line\x00one\x07 'quoted' & <tag>\nLine two",
        );
        assert_eq!(
            xml,
            "<toast><visual><binding template=\"ToastGeneric\"><text>Foo &amp; &lt;Bar&gt; &quot;Baz&quot;</text><text>Lineone &apos;quoted&apos; &amp; &lt;tag&gt;\nLine two</text></binding></visual></toast>"
        );
    }

    #[test]
    fn is_startup_task_activation_returns_false_when_unpacked() {
        assert!(!is_packaged_msix());
        assert!(!is_startup_task_activation());
    }

    #[test]
    fn extracts_exe_names_from_startup_commands() {
        assert_eq!(
            extract_exe_name_from_command(
                r#""C:\Program Files\Discord\Discord.exe" --start-minimized"#
            )
            .as_deref(),
            Some("discord.exe")
        );
        assert_eq!(
            extract_exe_name_from_command(r"C:\Tools\Helper.exe /silent").as_deref(),
            Some("helper.exe")
        );
        assert_eq!(
            extract_exe_name_from_command(r"C:\Users\dev\OneDrive.lnk").as_deref(),
            Some("onedrive")
        );
        assert_eq!(extract_exe_name_from_command("   "), None);
    }
}
