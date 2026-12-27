//! Safe Start Menu app discovery and `ShellExecuteW` launching (files, shortcuts, and `https://` URLs).

use crate::PlatformError;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows_core::{HSTRING, w};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredApp {
    pub name: String,
    pub path: PathBuf,
}

fn scan_shortcuts(dir: &Path, depth: usize, seen: &mut HashSet<String>, out: &mut Vec<DiscoveredApp>) {
    if depth > 4 || !dir.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_shortcuts(&path, depth + 1, seen, out);
            continue;
        }
        let is_lnk = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        if !is_lnk {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let lower = stem.to_ascii_lowercase();
        if lower.contains("uninstall") || lower.contains("readme") || !seen.insert(lower) {
            continue;
        }
        out.push(DiscoveredApp {
            name: stem.to_string(),
            path,
        });
    }
}

/// Discovers installed user and system Start Menu applications via standard `.lnk` shortcuts.
pub fn discover_start_menu_apps() -> Vec<DiscoveredApp> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    if let Some(app_data) = std::env::var_os("APPDATA") {
        scan_shortcuts(
            &PathBuf::from(app_data).join(r"Microsoft\Windows\Start Menu\Programs"),
            0,
            &mut seen,
            &mut out,
        );
    }
    if let Some(prog_data) = std::env::var_os("ProgramData") {
        scan_shortcuts(
            &PathBuf::from(prog_data).join(r"Microsoft\Windows\Start Menu\Programs"),
            0,
            &mut seen,
            &mut out,
        );
    }
    out.sort_by_key(|a| a.name.to_ascii_lowercase());
    out
}

/// Opens a local file/shortcut/folder via documented `ShellExecuteW`.
pub fn open_path(path: &Path) -> Result<(), PlatformError> {
    let wide = HSTRING::from(path.as_os_str());
    let ret = unsafe { ShellExecuteW(None, w!("open"), &wide, None, None, SW_SHOWNORMAL) };
    if (ret.0 as isize) <= 32 {
        return Err(PlatformError::Other(format!(
            "ShellExecuteW failed for {} (code {})",
            path.display(),
            ret.0 as isize
        )));
    }
    Ok(())
}

/// Opens an `https://` URL in the user's default browser (rejects unsafe schemes).
pub fn open_https_url(url: &str) -> Result<(), PlatformError> {
    if !url.starts_with("https://") {
        return Err(PlatformError::Other("refusing to open non-HTTPS URL".to_string()));
    }
    let wide = HSTRING::from(url);
    let ret = unsafe { ShellExecuteW(None, w!("open"), &wide, None, None, SW_SHOWNORMAL) };
    if (ret.0 as isize) <= 32 {
        return Err(PlatformError::Other(format!(
            "ShellExecuteW failed (code {})",
            ret.0 as isize
        )));
    }
    Ok(())
}

/// Opens a Windows Settings page via an allowlisted `ms-settings:` URI (`Wi-Fi`, `Bluetooth`, etc.).
pub fn open_settings_uri(uri: &str) -> Result<(), PlatformError> {
    if !uri.starts_with("ms-settings:") {
        return Err(PlatformError::Other(
            "refusing to open non-ms-settings URI".to_string(),
        ));
    }
    let wide = HSTRING::from(uri);
    let ret = unsafe { ShellExecuteW(None, w!("open"), &wide, None, None, SW_SHOWNORMAL) };
    if (ret.0 as isize) <= 32 {
        return Err(PlatformError::Other(format!(
            "ShellExecuteW failed (code {})",
            ret.0 as isize
        )));
    }
    Ok(())
}
