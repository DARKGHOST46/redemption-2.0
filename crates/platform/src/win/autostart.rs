//! Standard-user autostart registry toggle (`HKCU\...\Run\RedemptionShell`).
//!
//! Never writes to HKLM, never requires administrator rights, and is completely reversible.

use crate::PlatformError;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use velvet_core::models::StartupAppInfo;
use velvet_core::store::write_atomic;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegDeleteValueW,
    RegEnumValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows_core::{HSTRING, PWSTR, w};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "RedemptionShell";
const LEGACY_VALUE_NAME: &str = "VelvetShell";

fn backup_file_path() -> Option<PathBuf> {
    let dir = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(dir)
            .join("Redemption")
            .join("disabled-startup.json"),
    )
}

/// Enumerates standard-user startup apps under `HKCU\...\Run` (read-only, zero admin rights).
pub fn list_user_startup_apps() -> Vec<StartupAppInfo> {
    let subkey = HSTRING::from(RUN_KEY);
    let mut hkey = windows::Win32::System::Registry::HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &subkey, Some(0), KEY_QUERY_VALUE, &mut hkey) }.is_err() {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut index = 0u32;
    let mut name_buf = [0u16; 260];
    let mut data_buf = [0u8; 2048];
    loop {
        let mut name_len = name_buf.len() as u32;
        let mut data_len = data_buf.len() as u32;
        let mut val_type = 0u32;
        let status = unsafe {
            RegEnumValueW(
                hkey,
                index,
                Some(PWSTR(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                Some(&mut val_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            )
        };
        index += 1;
        if status == ERROR_NO_MORE_ITEMS {
            break;
        }
        if !status.is_ok() {
            continue;
        }
        let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
        let command = if val_type == REG_SZ.0 || val_type == 2 {
            let u16_count = (data_len as usize) / 2;
            let words: Vec<u16> = data_buf[..u16_count * 2]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            let end = words.iter().position(|&c| c == 0).unwrap_or(words.len());
            String::from_utf16_lossy(&words[..end])
        } else {
            String::new()
        };
        if !name.is_empty() {
            out.push(StartupAppInfo {
                name,
                command,
                source: "HKCU Run".to_string(),
                enabled: true,
            });
        }
    }
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    out
}

/// Safely disables a non-critical `HKCU\...\Run` startup entry after backing up its command.
pub fn disable_user_startup_app(name: &str) -> Result<(), PlatformError> {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "redemptionshell" || lower.contains("securityhealth") {
        return Err(PlatformError::AccessDenied);
    }
    let existing_cmd = list_user_startup_apps()
        .into_iter()
        .find(|a| a.name.eq_ignore_ascii_case(name))
        .map(|a| a.command)
        .unwrap_or_default();

    if let Some(backup_path) = backup_file_path() {
        let mut map: BTreeMap<String, String> = fs::read_to_string(&backup_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        map.insert(name.to_string(), existing_cmd);
        if let Ok(json) = serde_json::to_vec_pretty(&map) {
            let _ = write_atomic(&backup_path, &json);
        }
    }

    let subkey = HSTRING::from(RUN_KEY);
    let mut hkey = windows::Win32::System::Registry::HKEY::default();
    unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &subkey, Some(0), KEY_SET_VALUE, &mut hkey) }
        .ok()
        .map_err(|e| PlatformError::Other(format!("RegOpenKeyExW(Run): {e}")))?;
    let val = HSTRING::from(name);
    let status = unsafe { RegDeleteValueW(hkey, &val) };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if status.is_ok() || status == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(PlatformError::Other(format!(
            "RegDeleteValueW({name}): {status:?}"
        )))
    }
}

pub fn autostart_enabled() -> bool {
    let subkey = HSTRING::from(RUN_KEY);
    let mut hkey = windows::Win32::System::Registry::HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &subkey, Some(0), KEY_QUERY_VALUE, &mut hkey) }.is_err() {
        return false;
    }
    let name = w!("RedemptionShell");
    let mut kind = REG_VALUE_TYPE::default();
    let mut size = 0u32;
    let exists = unsafe { RegQueryValueExW(hkey, name, None, Some(&mut kind), None, Some(&mut size)) }
        .is_ok()
        && kind == REG_SZ
        && size >= 2;
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    exists
}

pub fn set_autostart(enabled: bool) -> Result<(), PlatformError> {
    let subkey = HSTRING::from(RUN_KEY);
    let mut hkey = windows::Win32::System::Registry::HKEY::default();
    unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &subkey, Some(0), KEY_SET_VALUE, &mut hkey) }
        .ok()
        .map_err(|e| PlatformError::Other(format!("RegOpenKeyExW(Run): {e}")))?;

    let name = HSTRING::from(VALUE_NAME);
    let legacy = HSTRING::from(LEGACY_VALUE_NAME);
    let _ = unsafe { RegDeleteValueW(hkey, &legacy) };
    let res = if enabled {
        let exe = std::env::current_exe().map_err(|e| PlatformError::Other(format!("current_exe: {e}")))?;
        let command = format!("\"{}\"", exe.display());
        let utf16: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = unsafe {
            std::slice::from_raw_parts(utf16.as_ptr().cast::<u8>(), utf16.len() * size_of::<u16>())
        };
        unsafe { RegSetValueExW(hkey, &name, Some(0), REG_SZ, Some(bytes)) }
            .ok()
            .map_err(|e| PlatformError::Other(format!("RegSetValueExW(Run): {e}")))
    } else {
        let status = unsafe { RegDeleteValueW(hkey, &name) };
        if status.is_ok() || status == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(PlatformError::Other(format!("RegDeleteValueW(Run): {status:?}")))
        }
    };

    unsafe {
        let _ = RegCloseKey(hkey);
    }
    res
}
