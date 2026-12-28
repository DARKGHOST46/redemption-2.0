//! Safe universal Windows app discovery (`FOLDERID_AppsFolder`, Start Menu `.lnk`, and Registry
//! `App Paths`) plus `ShellExecuteW` launching for apps, files, folders, and `https://` URLs.

use crate::PlatformError;
use crate::win::ComGuard;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use velvet_core::models::InstalledApp;
use windows::Win32::Foundation::{ERROR_NO_MORE_ITEMS, WIN32_ERROR};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE, REG_EXPAND_SZ,
    REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT, SHGetKnownFolderItem,
    SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows_core::{HSTRING, PWSTR, w};

const BLOCKED_LAUNCH_STEMS: &[&str] = &[
    "cmd",
    "powershell",
    "pwsh",
    "regedit",
    "wscript",
    "cscript",
    "mshta",
    "rundll32",
];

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

fn take_pwstr_free(ptr: PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let s = unsafe { ptr.to_string() }.unwrap_or_default();
    unsafe {
        CoTaskMemFree(Some(ptr.0.cast()));
    }
    s
}

fn is_noise_app_name(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    low.is_empty()
        || low.contains("uninstall")
        || low.contains("readme")
        || low.contains("documentation")
        || BLOCKED_LAUNCH_STEMS
            .iter()
            .any(|b| low == *b || low == format!("{b}.exe"))
}

fn collect_apps_folder(seen: &mut HashSet<String>, out: &mut Vec<InstalledApp>) {
    let Ok(_com) = ComGuard::init_sta() else {
        return;
    };
    let Ok(folder) =
        (unsafe { SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) })
    else {
        return;
    };
    let Ok(enumerator) = (unsafe { folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) })
    else {
        return;
    };

    let mut batch: [Option<IShellItem>; 1] = [None];
    loop {
        let mut fetched = 0u32;
        let res = unsafe { enumerator.Next(&mut batch, Some(&mut fetched)) };
        if res.is_err() || fetched == 0 {
            break;
        }
        if let Some(item) = batch[0].take() {
            let name = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }
                .map(take_pwstr_free)
                .unwrap_or_default()
                .trim()
                .to_string();
            let aumid = unsafe { item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING) }
                .map(take_pwstr_free)
                .unwrap_or_default()
                .trim()
                .to_string();
            if aumid.is_empty() || is_noise_app_name(&name) {
                continue;
            }
            if !seen.insert(name.to_ascii_lowercase()) {
                continue;
            }
            let aumid_low = aumid.to_ascii_lowercase();
            let source = if aumid.contains('!') {
                if aumid_low.contains("windows")
                    || aumid.starts_with("Microsoft.ScreenSketch")
                    || aumid.starts_with("Microsoft.Paint")
                {
                    "Windows"
                } else {
                    "Store"
                }
            } else {
                "Desktop"
            };
            out.push(InstalledApp {
                name,
                launch_target: format!(r"shell:AppsFolder\{aumid}"),
                source: source.to_string(),
            });
        }
    }
}

fn expand_env_vars_simple(raw: &str) -> String {
    let mut s = raw.trim().trim_matches('"').to_string();
    for var in [
        "SystemRoot",
        "WINDIR",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "LOCALAPPDATA",
    ] {
        if let Some(val) = std::env::var_os(var) {
            let val_s = val.to_string_lossy();
            let token = format!("%{var}%");
            if let Some(idx) = s.to_ascii_lowercase().find(&token.to_ascii_lowercase()) {
                s.replace_range(idx..idx + token.len(), &val_s);
            }
        }
    }
    s
}

fn collect_registry_app_paths(root: HKEY, seen: &mut HashSet<String>, out: &mut Vec<InstalledApp>) {
    let base = w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths");
    let mut hkey = HKEY::default();
    if unsafe {
        RegOpenKeyExW(
            root,
            base,
            Some(0),
            KEY_ENUMERATE_SUB_KEYS | KEY_QUERY_VALUE,
            &mut hkey,
        )
    }
    .is_err()
    {
        return;
    }

    let mut index = 0u32;
    let mut name_buf = [0u16; 260];
    let mut data_buf = [0u8; 1024];
    loop {
        let mut name_len = name_buf.len() as u32;
        let status: WIN32_ERROR = unsafe {
            RegEnumKeyExW(
                hkey,
                index,
                Some(PWSTR(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                None,
                None,
            )
        };
        index += 1;
        if status == ERROR_NO_MORE_ITEMS {
            break;
        }
        if !status.is_ok() {
            continue;
        }
        let sub_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
        let stem = Path::new(&sub_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .trim();
        let stem_low = stem.to_ascii_lowercase();
        if stem.is_empty()
            || is_noise_app_name(stem)
            || stem_low.contains("setup")
            || stem_low.contains("update")
        {
            continue;
        }
        let sub_w = HSTRING::from(&sub_name);
        let mut sub_key = HKEY::default();
        if unsafe { RegOpenKeyExW(hkey, &sub_w, Some(0), KEY_QUERY_VALUE, &mut sub_key) }.is_err() {
            continue;
        }
        let mut data_len = data_buf.len() as u32;
        let mut val_type = REG_VALUE_TYPE::default();
        let q_ok = unsafe {
            RegQueryValueExW(
                sub_key,
                None,
                None,
                Some(&mut val_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            )
        }
        .is_ok();
        unsafe {
            let _ = RegCloseKey(sub_key);
        }
        if !q_ok || (val_type != REG_SZ && val_type != REG_EXPAND_SZ) || data_len < 2 {
            continue;
        }
        let words: Vec<u16> = data_buf[..(data_len as usize / 2) * 2]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_le_bytes(*p))
            .collect();
        let end = words.iter().position(|&c| c == 0).unwrap_or(words.len());
        let raw_exe = String::from_utf16_lossy(&words[..end]);
        let exe = expand_env_vars_simple(&raw_exe);
        if !Path::new(&exe).is_file() {
            continue;
        }
        if !seen.insert(stem_low) {
            continue;
        }
        let mut chars = stem.chars();
        let display = match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            None => continue,
        };
        out.push(InstalledApp {
            name: display,
            launch_target: exe,
            source: "Desktop".to_string(),
        });
    }

    unsafe {
        let _ = RegCloseKey(hkey);
    }
}

/// Discovers all installed Windows, Microsoft Store, and Desktop applications on any Windows PC,
/// deduplicated case-insensitively and sorted strictly A–Z.
pub fn discover_all_installed_apps() -> Vec<InstalledApp> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    // 1. Canonical Windows shell virtual folder (Windows built-ins + Store/MSIX + Win32 shortcuts).
    collect_apps_folder(&mut seen, &mut out);

    // 2. User + system Start Menu `.lnk` shortcuts.
    for app in discover_start_menu_apps() {
        if is_noise_app_name(&app.name) || !seen.insert(app.name.to_ascii_lowercase()) {
            continue;
        }
        out.push(InstalledApp {
            name: app.name,
            launch_target: app.path.to_string_lossy().into_owned(),
            source: "Desktop".to_string(),
        });
    }

    // 3. Registry App Paths (HKLM & HKCU) for classic desktop executables.
    collect_registry_app_paths(HKEY_LOCAL_MACHINE, &mut seen, &mut out);
    collect_registry_app_paths(HKEY_CURRENT_USER, &mut seen, &mut out);

    out.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

/// Safely launches an installed app by `shell:AppsFolder\<AUMID>` or local `.lnk`/`.exe` path.
pub fn launch_installed_app(target: &str) -> Result<(), PlatformError> {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.contains("..") {
        return Err(PlatformError::Other("invalid app launch target".to_string()));
    }
    let low = trimmed.to_ascii_lowercase();
    let stem = Path::new(trimmed)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&low)
        .to_ascii_lowercase();
    if BLOCKED_LAUNCH_STEMS
        .iter()
        .any(|b| stem == *b || low == *b || low == format!("{b}.exe"))
    {
        return Err(PlatformError::AccessDenied);
    }

    if trimmed.starts_with(r"shell:AppsFolder\") {
        let wide = HSTRING::from(trimmed);
        let ret = unsafe { ShellExecuteW(None, w!("open"), &wide, None, None, SW_SHOWNORMAL) };
        if (ret.0 as isize) > 32 {
            return Ok(());
        }
        let fb = unsafe { ShellExecuteW(None, w!("open"), w!("explorer.exe"), &wide, None, SW_SHOWNORMAL) };
        if (fb.0 as isize) <= 32 {
            return Err(PlatformError::Other(format!(
                "ShellExecuteW failed for {trimmed} (code {})",
                fb.0 as isize
            )));
        }
        return Ok(());
    }

    open_path(Path::new(trimmed))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_installed_apps_sorted_alphabetically() {
        let apps = discover_all_installed_apps();
        assert!(!apps.is_empty(), "expected installed apps on Windows host");
        for pair in apps.windows(2) {
            let a = pair[0].name.to_ascii_lowercase();
            let b = pair[1].name.to_ascii_lowercase();
            assert!(
                a <= b,
                "apps not sorted alphabetically: '{}' before '{}'",
                pair[0].name,
                pair[1].name
            );
        }
        assert!(launch_installed_app("powershell.exe").is_err());
        assert!(launch_installed_app(r"C:\..\Windows\cmd.exe").is_err());
    }
}
