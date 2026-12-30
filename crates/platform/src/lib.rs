//! Audited OS boundary traits isolating all future Win32/WinRT FFI from upper UI crates.
//!
//! Phase 2 will implement concrete Windows backends (PerMonitorV2 DPI, `SHAppBarMessage`,
//! `IFileOperation`, DPAPI `CryptProtectData`, PDH/DXGI/ToolHelp telemetry, WinRT notifications)
//! inside this crate behind these safe Rust interfaces.

use std::path::{Path, PathBuf};
use thiserror::Error;
use velvet_core::config::Edge;
use velvet_core::models::{
    DriveInfo, DriveKind, FileEntry, FileOpKind, MonitorInfo, ProcessSample, SystemSnapshot, WindowSummary,
};
use velvet_core::squircle::Rect;

#[cfg(windows)]
pub mod win;

#[cfg(windows)]
pub use win::{
    BluetoothDeviceEntry, DiscoveredApp, HiddenTrayApp, MediaCommand, MediaMonitor, SingleInstanceGuard,
    WifiNetwork, WindowsPlatform, acquire_single_instance, autostart_enabled, classify_media_source,
    connect_wifi_ssid, current_wifi_connection, default_user_name, disable_user_startup_app,
    discover_all_installed_apps, discover_start_menu_apps, ensure_explorer_taskbar_hidden,
    execute_power_action, explorer_taskbar_hidden, extract_shell_app_icon, extract_window_icon,
    foreground_window_id, hide_explorer_taskbar, http_get_loopback, http_post_loopback, https_get,
    init_process_dpi, is_hibernate_supported, launch_installed_app, list_bluetooth_devices,
    list_bluetooth_devices_ex, list_hidden_tray_apps, list_user_startup_apps, list_wifi_networks,
    load_avatar_bitmap, local_clock_strings, open_https_url, open_path, open_settings_uri,
    optimize_safe_temp, pick_image_file, play_ping_sound, play_whoosh_sound, play_zing_sound,
    restore_explorer_taskbar, set_autostart, toggle_system_mute, upgrade_browser_youtube, volume_step,
};

#[cfg(not(windows))]
pub fn init_process_dpi() {}

#[cfg(not(windows))]
pub fn local_clock_strings() -> (String, String) {
    ("00:00".to_string(), "Local".to_string())
}

#[cfg(not(windows))]
pub struct SingleInstanceGuard;

#[cfg(not(windows))]
pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    Some(SingleInstanceGuard)
}

#[cfg(not(windows))]
pub fn extract_window_icon(
    _hwnd_id: u64,
    _exe_path: Option<&str>,
) -> Option<velvet_core::models::IconBitmap> {
    None
}

#[cfg(not(windows))]
pub fn foreground_window_id() -> Option<u64> {
    None
}

#[cfg(not(windows))]
pub fn open_settings_uri(_uri: &str) -> Result<(), PlatformError> {
    Ok(())
}

#[cfg(not(windows))]
pub fn list_user_startup_apps() -> Vec<velvet_core::models::StartupAppInfo> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn disable_user_startup_app(_name: &str) -> Result<(), PlatformError> {
    Ok(())
}

#[cfg(not(windows))]
pub fn optimize_safe_temp() -> (usize, u64) {
    (0, 0)
}

#[cfg(not(windows))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub detail: String,
    pub connected: bool,
    pub saved_only: bool,
}

#[cfg(not(windows))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BluetoothDeviceEntry {
    pub name: String,
    pub detail: String,
    pub connected: bool,
    pub discovered: bool,
}

#[cfg(not(windows))]
pub fn list_wifi_networks() -> (Vec<WifiNetwork>, bool) {
    (Vec::new(), true)
}

#[cfg(not(windows))]
pub fn current_wifi_connection() -> Option<(String, Option<String>)> {
    None
}

#[cfg(not(windows))]
pub fn connect_wifi_ssid(_ssid: &str) -> Result<(), PlatformError> {
    Ok(())
}

#[cfg(not(windows))]
pub fn list_bluetooth_devices() -> Vec<BluetoothDeviceEntry> {
    Vec::new()
}

#[cfg(not(windows))]
#[derive(Clone, Debug, PartialEq)]
pub struct HiddenTrayApp {
    pub name: String,
    pub exe_key: String,
    pub target: String,
    pub detail: String,
    pub icon: Option<std::sync::Arc<velvet_core::models::IconBitmap>>,
}

#[cfg(not(windows))]
pub fn list_hidden_tray_apps() -> Vec<HiddenTrayApp> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn toggle_system_mute() {}

#[cfg(not(windows))]
pub fn volume_step(_up: bool) {}

#[cfg(not(windows))]
pub fn list_bluetooth_devices_ex(_active_inquiry: bool) -> Vec<BluetoothDeviceEntry> {
    Vec::new()
}

#[cfg(not(windows))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaCommand {
    TogglePlayPause,
    Next,
    Previous,
}

#[cfg(not(windows))]
#[derive(Default)]
pub struct MediaMonitor;

#[cfg(not(windows))]
impl MediaMonitor {
    pub fn new() -> Self {
        Self
    }

    pub fn current(&self) -> Option<velvet_core::models::MediaSessionInfo> {
        None
    }

    pub fn send(&self, _cmd: MediaCommand) {}
}

#[cfg(not(windows))]
pub fn upgrade_browser_youtube(_info: &mut velvet_core::models::MediaSessionInfo, _window_titles: &[String]) {
}

#[cfg(not(windows))]
pub fn play_whoosh_sound() {}

#[cfg(not(windows))]
pub fn extract_shell_app_icon(_launch_target: &str) -> Option<velvet_core::models::IconBitmap> {
    None
}

#[cfg(not(windows))]
pub fn discover_all_installed_apps() -> Vec<velvet_core::models::InstalledApp> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn launch_installed_app(_target: &str) -> Result<(), PlatformError> {
    Ok(())
}

#[cfg(not(windows))]
pub fn play_ping_sound() {}

#[cfg(not(windows))]
pub fn load_avatar_bitmap(_path: &Path) -> Option<velvet_core::models::IconBitmap> {
    None
}

#[cfg(not(windows))]
pub fn pick_image_file() -> Option<PathBuf> {
    None
}

#[cfg(not(windows))]
pub fn default_user_name() -> String {
    "User".to_string()
}

#[cfg(not(windows))]
pub fn is_hibernate_supported() -> bool {
    false
}

#[cfg(not(windows))]
pub fn execute_power_action(_action: velvet_core::models::PowerAction) -> Result<(), PlatformError> {
    Ok(())
}

#[cfg(not(windows))]
pub fn play_zing_sound() {}

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("operation denied by privilege level (UAC required)")]
    AccessDenied,
    #[error("target not found: {0}")]
    NotFound(String),
    #[error("platform error: {0}")]
    Other(String),
}

pub trait MonitorProvider {
    fn monitors(&self) -> Result<Vec<MonitorInfo>, PlatformError>;
}

pub trait WindowController {
    fn list_windows(&self) -> Result<Vec<WindowSummary>, PlatformError>;
    fn activate(&self, window_id: u64) -> Result<(), PlatformError>;
    fn minimize(&self, window_id: u64) -> Result<(), PlatformError>;
    fn close(&self, window_id: u64) -> Result<(), PlatformError>;
    fn is_fullscreen_active(&self, monitor_id: &str) -> Result<bool, PlatformError>;
}

pub trait ProcessTelemetry {
    fn snapshot(&self) -> Result<SystemSnapshot, PlatformError>;
    fn processes(&self) -> Result<Vec<ProcessSample>, PlatformError>;
    fn terminate(&self, pid: u32) -> Result<(), PlatformError>;
}

/// Documented `IFileOperation`-backed bridge for Windows-compliant file management.
pub trait FileOperationBridge {
    fn list_drives(&self) -> Result<Vec<DriveInfo>, PlatformError>;
    fn list_dir(&self, dir: &Path) -> Result<Vec<FileEntry>, PlatformError>;
    fn execute(
        &self,
        kind: FileOpKind,
        sources: &[PathBuf],
        destination: Option<&Path>,
    ) -> Result<(), PlatformError>;
}

/// Encryption-at-rest boundary (Windows DPAPI in Phase 2).
pub trait SecretStore {
    fn protect(&self, plaintext: &[u8]) -> Result<Vec<u8>, PlatformError>;
    fn unprotect(&self, ciphertext: &[u8]) -> Result<Vec<u8>, PlatformError>;
}

/// Safe taskbar coexistence contract (`--try` side-by-side by default, atomic restore always).
pub trait ShellCoexistence {
    fn reserve_app_bar(&mut self, monitor_id: &str, edge: Edge, thickness: f32) -> Result<(), PlatformError>;
    fn release_app_bars(&mut self) -> Result<(), PlatformError>;
    fn restore_native_shell(&mut self) -> Result<(), PlatformError>;
}

/// Deterministic in-memory mock platform for cross-platform unit testing of all feature crates.
#[derive(Clone, Debug, Default)]
pub struct MockPlatform {
    pub monitors: Vec<MonitorInfo>,
    pub windows: Vec<WindowSummary>,
    pub processes: Vec<ProcessSample>,
    pub snapshot: SystemSnapshot,
    pub reserved_bars: Vec<(String, Edge, f32)>,
}

impl MockPlatform {
    pub fn single_1080p() -> Self {
        Self {
            monitors: vec![MonitorInfo {
                id: "DISPLAY1".to_string(),
                bounds: Rect::new(0.0, 0.0, 1920.0, 1080.0),
                work_area: Rect::new(0.0, 0.0, 1920.0, 1032.0),
                scale_factor: 1.0,
                primary: true,
            }],
            ..Self::default()
        }
    }
}

impl MonitorProvider for MockPlatform {
    fn monitors(&self) -> Result<Vec<MonitorInfo>, PlatformError> {
        Ok(self.monitors.clone())
    }
}

impl WindowController for MockPlatform {
    fn list_windows(&self) -> Result<Vec<WindowSummary>, PlatformError> {
        Ok(self.windows.clone())
    }

    fn activate(&self, window_id: u64) -> Result<(), PlatformError> {
        self.windows
            .iter()
            .any(|w| w.id == window_id)
            .then_some(())
            .ok_or_else(|| PlatformError::NotFound(window_id.to_string()))
    }

    fn minimize(&self, window_id: u64) -> Result<(), PlatformError> {
        self.activate(window_id)
    }

    fn close(&self, window_id: u64) -> Result<(), PlatformError> {
        self.activate(window_id)
    }

    fn is_fullscreen_active(&self, _monitor_id: &str) -> Result<bool, PlatformError> {
        Ok(false)
    }
}

impl ProcessTelemetry for MockPlatform {
    fn snapshot(&self) -> Result<SystemSnapshot, PlatformError> {
        Ok(self.snapshot.clone())
    }

    fn processes(&self) -> Result<Vec<ProcessSample>, PlatformError> {
        Ok(self.processes.clone())
    }

    fn terminate(&self, pid: u32) -> Result<(), PlatformError> {
        self.processes
            .iter()
            .any(|p| p.pid == pid)
            .then_some(())
            .ok_or_else(|| PlatformError::NotFound(pid.to_string()))
    }
}

impl FileOperationBridge for MockPlatform {
    fn list_drives(&self) -> Result<Vec<DriveInfo>, PlatformError> {
        Ok(vec![
            DriveInfo {
                root: PathBuf::from(r"C:\"),
                letter: "C".to_string(),
                label: "Windows".to_string(),
                kind: DriveKind::Fixed,
                total_bytes: 512 * 1_073_741_824,
                free_bytes: 210 * 1_073_741_824,
            },
            DriveInfo {
                root: PathBuf::from(r"D:\"),
                letter: "D".to_string(),
                label: "Data".to_string(),
                kind: DriveKind::Fixed,
                total_bytes: 1024 * 1_073_741_824,
                free_bytes: 640 * 1_073_741_824,
            },
        ])
    }

    fn list_dir(&self, _dir: &Path) -> Result<Vec<FileEntry>, PlatformError> {
        Ok(Vec::new())
    }

    fn execute(
        &self,
        _kind: FileOpKind,
        _sources: &[PathBuf],
        _destination: Option<&Path>,
    ) -> Result<(), PlatformError> {
        Ok(())
    }
}

impl ShellCoexistence for MockPlatform {
    fn reserve_app_bar(&mut self, monitor_id: &str, edge: Edge, thickness: f32) -> Result<(), PlatformError> {
        self.reserved_bars.push((monitor_id.to_string(), edge, thickness));
        Ok(())
    }

    fn release_app_bars(&mut self) -> Result<(), PlatformError> {
        self.reserved_bars.clear();
        Ok(())
    }

    fn restore_native_shell(&mut self) -> Result<(), PlatformError> {
        self.reserved_bars.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_platform_reserves_and_releases_app_bars() {
        let mut mock = MockPlatform::single_1080p();
        assert_eq!(mock.monitors().unwrap().len(), 1);
        mock.reserve_app_bar("DISPLAY1", Edge::Bottom, 52.0).unwrap();
        assert_eq!(mock.reserved_bars.len(), 1);
        mock.release_app_bars().unwrap();
        assert!(mock.reserved_bars.is_empty());
    }
}
