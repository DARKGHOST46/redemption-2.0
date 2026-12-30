//! Real Windows 11 backend implementing the safe traits of `velvet-platform`.
//!
//! Uses only documented Win32/COM/WinRT APIs, standard-user integrity, explicit RAII cleanup,
//! and strict defense-in-depth guards on privileged operations.

pub mod autostart;
pub mod coexistence;
pub mod dpapi;
pub mod files;
pub mod http;
pub mod icons;
pub mod launcher;
pub mod media;
pub mod monitors;
pub mod network;
pub mod power;
pub mod sound;
pub mod telemetry;
pub mod tray;
pub mod windows;

pub use autostart::{autostart_enabled, disable_user_startup_app, list_user_startup_apps, set_autostart};
pub use coexistence::{
    ensure_explorer_taskbar_hidden, explorer_taskbar_hidden, hide_explorer_taskbar, restore_explorer_taskbar,
};
pub use files::optimize_safe_temp;
pub use http::{http_get_loopback, http_post_loopback, https_get};
pub use icons::{
    default_user_name, extract_shell_app_icon, extract_window_icon, load_avatar_bitmap, pick_image_file,
};
pub use launcher::{
    DiscoveredApp, discover_all_installed_apps, discover_start_menu_apps, launch_installed_app,
    open_https_url, open_path, open_settings_uri,
};
pub use media::{MediaCommand, MediaMonitor, classify_media_source, upgrade_browser_youtube};
pub use network::{
    BluetoothDeviceEntry, WifiNetwork, connect_wifi_ssid, current_wifi_connection, list_bluetooth_devices,
    list_bluetooth_devices_ex, list_wifi_networks,
};
pub use power::{execute_power_action, is_hibernate_supported};
pub use sound::{
    build_ping_wav, build_whoosh_wav, build_zing_wav, play_ping_sound, play_whoosh_sound, play_zing_sound,
    toggle_system_mute, volume_step,
};
pub use tray::{HiddenTrayApp, list_hidden_tray_apps};
pub use windows::foreground_window_id;

use crate::{
    FileOperationBridge, MonitorProvider, PlatformError, ProcessTelemetry, SecretStore, ShellCoexistence,
    WindowController,
};
use ::windows::Win32::Foundation::{CloseHandle, HANDLE, RPC_E_CHANGED_MODE, S_FALSE, S_OK};
use ::windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use ::windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use ::windows::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use velvet_core::config::Edge;
use velvet_core::models::{
    DriveInfo, FileEntry, FileOpKind, MonitorInfo, ProcessSample, SystemSnapshot, WindowSummary,
};
use windows_core::{HRESULT, PWSTR};

/// Opts the current process into the best available DPI awareness level across Windows 7–11:
/// `SetProcessDpiAwarenessContext` (Win10 1703+) -> `SetProcessDpiAwareness` (Win8.1+) ->
/// `SetProcessDPIAware` (Win7+).
/// Uses runtime `GetProcAddress` so older Windows versions never fail at loader time.
pub fn init_process_dpi() {
    use ::windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows_core::{s, w};

    unsafe {
        if let Ok(user32) = LoadLibraryW(w!("user32.dll"))
            && let Some(func) = GetProcAddress(user32, s!("SetProcessDpiAwarenessContext"))
        {
            let set_ctx: unsafe extern "system" fn(isize) -> i32 = std::mem::transmute(func);
            // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4
            if set_ctx(-4) != 0 {
                return;
            }
        }
        if let Ok(shcore) = LoadLibraryW(w!("shcore.dll"))
            && let Some(func) = GetProcAddress(shcore, s!("SetProcessDpiAwareness"))
        {
            let set_aware: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(func);
            // PROCESS_PER_MONITOR_DPI_AWARE = 2
            if set_aware(2) == 0 {
                return;
            }
        }
        if let Ok(user32) = LoadLibraryW(w!("user32.dll"))
            && let Some(func) = GetProcAddress(user32, s!("SetProcessDPIAware"))
        {
            let set_legacy: unsafe extern "system" fn() -> i32 = std::mem::transmute(func);
            let _ = set_legacy();
        }
    }
}

/// Holds a process-lifetime named mutex so only one Redemption 2.0 bar runs at a time.
pub struct SingleInstanceGuard(#[allow(dead_code)] OwnedHandle);

/// Attempts to acquire the single-instance mutex (`None` if another instance is already running).
pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    use ::windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use ::windows::Win32::System::Threading::CreateMutexW;
    use windows_core::w;

    let handle = unsafe { CreateMutexW(None, false, w!("Local\\RedemptionShellInstance")).ok()? };
    let owned = OwnedHandle(handle);
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        None
    } else {
        Some(SingleInstanceGuard(owned))
    }
}

/// Returns the current local `(HH:MM, "Day, Mon D")` strings via Win32 `GetLocalTime`.
pub fn local_clock_strings() -> (String, String) {
    const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let st = unsafe { ::windows::Win32::System::SystemInformation::GetLocalTime() };
    let time = format!("{:02}:{:02}", st.wHour, st.wMinute);
    let weekday = WEEKDAYS[(st.wDayOfWeek as usize).min(6)];
    let month = MONTHS[usize::from(st.wMonth).saturating_sub(1).min(11)];
    let date = format!("{weekday}, {month} {}", st.wDay);
    (time, date)
}

/// RAII wrapper ensuring Win32 `HANDLE` values are always closed on drop.
pub(crate) struct OwnedHandle(pub HANDLE);

impl OwnedHandle {
    pub(crate) fn is_valid(&self) -> bool {
        !self.0.is_invalid()
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if self.is_valid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// RAII guard for single-threaded apartment COM initialization on the calling thread.
///
/// Handles `RPC_E_CHANGED_MODE` cleanly by reusing the existing apartment without uninitializing it.
pub(crate) struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    pub(crate) fn init_sta() -> Result<Self, PlatformError> {
        let hr: HRESULT = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr == S_OK || hr == S_FALSE {
            Ok(Self { should_uninit: true })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self { should_uninit: false })
        } else {
            Err(PlatformError::Other(format!("CoInitializeEx failed: {hr:?}")))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

/// Converts a NUL-terminated UTF-16 buffer into a Rust `String`.
pub(crate) fn utf16_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Queries the executable image path of `pid` using limited-information access.
pub(crate) fn process_image_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let handle = unsafe { OwnedHandle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?) };
    let mut buf = vec![0u16; 512];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(handle.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok()
    };
    ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

/// Returns `true` if `pid` runs elevated or if access is denied (conservative UIPI assumption).
pub(crate) fn is_process_elevated(pid: u32) -> bool {
    if pid == 0 {
        return true;
    }
    let Ok(proc_h) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return true;
    };
    let proc_guard = OwnedHandle(proc_h);
    let mut token = HANDLE::default();
    let opened = unsafe { OpenProcessToken(proc_guard.0, TOKEN_QUERY, &mut token).is_ok() };
    if !opened {
        return true;
    }
    let token_guard = OwnedHandle(token);
    let mut elevation = TOKEN_ELEVATION::default();
    let mut ret_len = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            token_guard.0,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok()
    };
    !ok || elevation.TokenIsElevated != 0
}

/// Live Windows 11 platform implementation.
pub struct WindowsPlatform {
    cpu_state: Mutex<telemetry::CpuSampleState>,
    app_bars: Mutex<Vec<coexistence::RegisteredBar>>,
}

impl Default for WindowsPlatform {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsPlatform {
    pub fn new() -> Self {
        Self {
            cpu_state: Mutex::new(telemetry::CpuSampleState::default()),
            app_bars: Mutex::new(Vec::new()),
        }
    }

    /// Executes a file operation silently (used by automated integration tests on temp paths).
    pub fn execute_silent(
        &self,
        kind: FileOpKind,
        sources: &[PathBuf],
        destination: Option<&Path>,
    ) -> Result<(), PlatformError> {
        files::execute_file_op(kind, sources, destination, true)
    }
}

impl MonitorProvider for WindowsPlatform {
    fn monitors(&self) -> Result<Vec<MonitorInfo>, PlatformError> {
        monitors::enumerate_monitors()
    }
}

impl WindowController for WindowsPlatform {
    fn list_windows(&self) -> Result<Vec<WindowSummary>, PlatformError> {
        windows::list_windows()
    }

    fn activate(&self, window_id: u64) -> Result<(), PlatformError> {
        windows::activate_window(window_id)
    }

    fn minimize(&self, window_id: u64) -> Result<(), PlatformError> {
        windows::minimize_window(window_id)
    }

    fn close(&self, window_id: u64) -> Result<(), PlatformError> {
        windows::close_window(window_id)
    }

    fn is_fullscreen_active(&self, monitor_id: &str) -> Result<bool, PlatformError> {
        windows::is_fullscreen_active(monitor_id)
    }
}

impl ProcessTelemetry for WindowsPlatform {
    fn snapshot(&self) -> Result<SystemSnapshot, PlatformError> {
        let mut state = self
            .cpu_state
            .lock()
            .map_err(|_| PlatformError::Other("telemetry lock poisoned".to_string()))?;
        telemetry::read_snapshot(&mut state)
    }

    fn processes(&self) -> Result<Vec<ProcessSample>, PlatformError> {
        let mut state = self
            .cpu_state
            .lock()
            .map_err(|_| PlatformError::Other("telemetry lock poisoned".to_string()))?;
        telemetry::read_processes(&mut state)
    }

    fn terminate(&self, pid: u32) -> Result<(), PlatformError> {
        telemetry::terminate_process(pid)
    }
}

impl FileOperationBridge for WindowsPlatform {
    fn list_drives(&self) -> Result<Vec<DriveInfo>, PlatformError> {
        files::list_drives()
    }

    fn list_dir(&self, dir: &Path) -> Result<Vec<FileEntry>, PlatformError> {
        files::list_directory(dir)
    }

    fn execute(
        &self,
        kind: FileOpKind,
        sources: &[PathBuf],
        destination: Option<&Path>,
    ) -> Result<(), PlatformError> {
        files::execute_file_op(kind, sources, destination, false)
    }
}

impl SecretStore for WindowsPlatform {
    fn protect(&self, plaintext: &[u8]) -> Result<Vec<u8>, PlatformError> {
        dpapi::protect_bytes(plaintext)
    }

    fn unprotect(&self, ciphertext: &[u8]) -> Result<Vec<u8>, PlatformError> {
        dpapi::unprotect_bytes(ciphertext)
    }
}

impl ShellCoexistence for WindowsPlatform {
    fn reserve_app_bar(&mut self, monitor_id: &str, edge: Edge, thickness: f32) -> Result<(), PlatformError> {
        let mut bars = self
            .app_bars
            .lock()
            .map_err(|_| PlatformError::Other("app-bar lock poisoned".to_string()))?;
        bars.push(coexistence::RegisteredBar {
            hwnd: 0,
            monitor_id: monitor_id.to_string(),
            edge,
            thickness,
        });
        Ok(())
    }

    fn release_app_bars(&mut self) -> Result<(), PlatformError> {
        let mut bars = self
            .app_bars
            .lock()
            .map_err(|_| PlatformError::Other("app-bar lock poisoned".to_string()))?;
        for bar in bars.drain(..) {
            if bar.hwnd != 0 {
                coexistence::unregister_hwnd_app_bar(bar.hwnd);
            }
        }
        Ok(())
    }

    fn restore_native_shell(&mut self) -> Result<(), PlatformError> {
        coexistence::restore_explorer_taskbar();
        self.release_app_bars()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn monitors_detect_primary_display() {
        let platform = WindowsPlatform::new();
        let list = platform.monitors().expect("enumerate monitors");
        assert!(!list.is_empty(), "expected at least one display");
        assert!(list.iter().any(|m| m.primary), "expected one primary display");
        for m in &list {
            assert!(m.bounds.w > 0.0 && m.bounds.h > 0.0);
            assert!(m.work_area.w > 0.0 && m.work_area.h > 0.0);
            assert!(m.scale_factor >= 0.5);
        }
    }

    #[test]
    fn telemetry_reads_live_memory_and_blocks_critical_terminate() {
        let platform = WindowsPlatform::new();
        let snap = platform.snapshot().expect("snapshot");
        assert!(snap.memory_total_bytes > 0);
        assert!(snap.memory_used_bytes <= snap.memory_total_bytes);

        let procs = platform.processes().expect("process list");
        assert!(!procs.is_empty());
        assert!(procs.iter().any(|p| p.pid == std::process::id()));

        assert!(matches!(platform.terminate(0), Err(PlatformError::AccessDenied)));
        assert!(matches!(platform.terminate(4), Err(PlatformError::AccessDenied)));
        assert!(matches!(
            platform.terminate(std::process::id()),
            Err(PlatformError::AccessDenied)
        ));
    }

    #[test]
    fn dpapi_roundtrip_and_tamper_rejection() {
        let platform = WindowsPlatform::new();
        let secret = b"velvet-shell-secret-payload-v1";
        let encrypted = platform.protect(secret).expect("dpapi protect");
        assert_ne!(encrypted.as_slice(), secret);

        let decrypted = platform.unprotect(&encrypted).expect("dpapi unprotect");
        assert_eq!(decrypted.as_slice(), secret);

        let mut tampered = encrypted;
        if let Some(last) = tampered.last_mut() {
            *last ^= 0xFF;
        }
        assert!(platform.unprotect(&tampered).is_err());
    }

    #[test]
    fn single_instance_guard_and_fullscreen_probe() {
        let first = acquire_single_instance().expect("first mutex acquire should succeed");
        assert!(
            acquire_single_instance().is_none(),
            "second acquire should detect active instance"
        );
        drop(first);
        assert!(
            acquire_single_instance().is_some(),
            "re-acquire after drop should succeed"
        );

        let platform = WindowsPlatform::new();
        let monitors = platform.monitors().expect("monitors");
        let _ = platform
            .is_fullscreen_active(&monitors[0].id)
            .expect("fullscreen check");
    }

    #[test]
    fn local_clock_formats_hh_mm_and_date() {
        let (time, date) = local_clock_strings();
        assert_eq!(time.len(), 5, "expected HH:MM, got {time:?}");
        assert_eq!(&time[2..3], ":");
        assert!(!date.is_empty());
    }

    #[test]
    fn file_operation_bridge_lists_and_copies_renames_deletes_in_temp_dir() {
        let platform = WindowsPlatform::new();
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("velvet-ifileop-{}-{nonce}", std::process::id()));
        let sub = dir.join("dest");
        fs::create_dir_all(&sub).expect("create temp dirs");

        let src = dir.join("hello.txt");
        fs::write(&src, b"velvet windows IFileOperation test").expect("write source");

        let entries = platform.list_dir(&dir).expect("list_dir");
        assert!(entries.iter().any(|e| e.name == "hello.txt" && !e.is_dir));
        assert!(entries.iter().any(|e| e.name == "dest" && e.is_dir));

        platform
            .execute_silent(FileOpKind::Copy, std::slice::from_ref(&src), Some(&sub))
            .expect("IFileOperation copy");
        let copied = sub.join("hello.txt");
        assert!(copied.exists());

        let renamed = sub.join("renamed.txt");
        platform
            .execute_silent(FileOpKind::Rename, std::slice::from_ref(&copied), Some(&renamed))
            .expect("IFileOperation rename");
        assert!(renamed.exists() && !copied.exists());

        platform
            .execute_silent(FileOpKind::DeletePermanent, std::slice::from_ref(&renamed), None)
            .expect("IFileOperation delete");
        assert!(!renamed.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_drives_returns_windows_volume() {
        let platform = WindowsPlatform::new();
        let drives = platform.list_drives().expect("list drives");
        assert!(!drives.is_empty(), "expected at least one logical drive");
        assert!(
            drives.iter().any(|d| !d.letter.is_empty() && d.total_bytes > 0),
            "expected at least one mounted drive with capacity"
        );
    }

    #[test]
    fn startup_apps_enum_and_protect_redemption_shell() {
        let _ = list_user_startup_apps();
        assert!(matches!(
            disable_user_startup_app("RedemptionShell"),
            Err(PlatformError::AccessDenied)
        ));
    }
}
