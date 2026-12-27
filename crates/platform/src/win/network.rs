//! Safe read-only Wi-Fi and Bluetooth helpers for Redemption 2.0's inline tray flyouts.
//!
//! Zero admin elevation required:
//! - Wi-Fi calls `netsh wlan show networks mode=bssid` (`CREATE_NO_WINDOW`). On Windows 11 systems
//!   where Location permission is disabled, it transparently falls back to saved profiles via
//!   `netsh wlan show profiles` and reports `location_blocked = true`.
//! - Bluetooth reads paired device names directly from `HKLM\...\BTHPORT\Parameters\Devices`
//!   (no subprocess, zero shell bloat).

use crate::PlatformError;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use windows::Win32::Foundation::ERROR_NO_MORE_ITEMS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_BINARY, REG_VALUE_TYPE, RegCloseKey, RegEnumKeyExW,
    RegOpenKeyExW, RegQueryValueExW,
};
use windows_core::{HSTRING, PWSTR, w};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub detail: String,
    pub saved_only: bool,
}

fn run_netsh(args: &[&str]) -> Result<String, PlatformError> {
    let output = Command::new("netsh")
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| PlatformError::Other(format!("netsh failed: {e}")))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Lists live available Wi-Fi networks when permitted, or falls back to saved profiles if Windows
/// Location permission is disabled. Returns `(entries, location_blocked)`.
pub fn list_wifi_networks() -> (Vec<WifiNetwork>, bool) {
    if let Ok(out) = run_netsh(&["wlan", "show", "networks", "mode=bssid"]) {
        let low = out.to_ascii_lowercase();
        if !low.contains("location permission") && !low.contains("requires elevation") {
            let live = parse_live_networks(&out);
            if !live.is_empty() {
                return (live, false);
            }
        } else if let Ok(prof_out) = run_netsh(&["wlan", "show", "profiles"]) {
            return (parse_saved_profiles(&prof_out), true);
        }
    }
    if let Ok(prof_out) = run_netsh(&["wlan", "show", "profiles"]) {
        return (parse_saved_profiles(&prof_out), true);
    }
    (Vec::new(), true)
}

/// Connects to an already-known Wi-Fi SSID (rejects control characters and invalid names).
pub fn connect_wifi_ssid(ssid: &str) -> Result<(), PlatformError> {
    let clean = ssid.trim();
    if clean.is_empty() || clean.len() > 64 || clean.chars().any(|c| c.is_control() || c == '"') {
        return Err(PlatformError::Other("invalid Wi-Fi SSID".to_string()));
    }
    let name_arg = format!("name={clean}");
    let out = Command::new("netsh")
        .args(["wlan", "connect", &name_arg])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| PlatformError::Other(format!("netsh connect failed: {e}")))?;
    if out.status.success() {
        Ok(())
    } else {
        let msg = String::from_utf8_lossy(&out.stdout);
        let first = msg
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("connect failed");
        Err(PlatformError::Other(first.trim().to_string()))
    }
}

/// Enumerates paired Bluetooth device names from `HKLM\...\BTHPORT\Parameters\Devices` (read-only).
pub fn list_bluetooth_devices() -> Vec<String> {
    let root_path = HSTRING::from(r"SYSTEM\CurrentControlSet\Services\BTHPORT\Parameters\Devices");
    let mut root_key = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &root_path, Some(0), KEY_READ, &mut root_key) }.is_err() {
        return Vec::new();
    }

    let mut devices = Vec::new();
    let mut index = 0u32;
    let mut sub_buf = [0u16; 128];
    loop {
        let mut sub_len = sub_buf.len() as u32;
        let st = unsafe {
            RegEnumKeyExW(
                root_key,
                index,
                Some(PWSTR(sub_buf.as_mut_ptr())),
                &mut sub_len,
                None,
                None,
                None,
                None,
            )
        };
        index += 1;
        if st == ERROR_NO_MORE_ITEMS {
            break;
        }
        if !st.is_ok() {
            continue;
        }
        let sub_name = String::from_utf16_lossy(&sub_buf[..sub_len as usize]);
        let sub_w = HSTRING::from(sub_name);
        let mut dev_key = HKEY::default();
        if unsafe { RegOpenKeyExW(root_key, &sub_w, Some(0), KEY_READ, &mut dev_key) }.is_ok() {
            let mut val_type = REG_VALUE_TYPE(0);
            let mut data = [0u8; 256];
            let mut data_len = data.len() as u32;
            let qok = unsafe {
                RegQueryValueExW(
                    dev_key,
                    w!("Name"),
                    None,
                    Some(&mut val_type),
                    Some(data.as_mut_ptr()),
                    Some(&mut data_len),
                )
            };
            unsafe {
                let _ = RegCloseKey(dev_key);
            }
            if qok.is_ok() && val_type == REG_BINARY {
                let end = data[..data_len as usize]
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(data_len as usize);
                let name = String::from_utf8_lossy(&data[..end]).trim().to_string();
                if !name.is_empty() && !devices.contains(&name) {
                    devices.push(name);
                }
            }
        }
        if devices.len() >= 8 {
            break;
        }
    }
    unsafe {
        let _ = RegCloseKey(root_key);
    }
    devices
}

fn parse_live_networks(output: &str) -> Vec<WifiNetwork> {
    let mut out = Vec::new();
    let mut current_ssid: Option<String> = None;
    let mut current_sig: Option<String> = None;
    for line in output.lines() {
        let t = line.trim();
        if t.starts_with("SSID ")
            && let Some((_, val)) = t.split_once(':')
        {
            if let Some(ssid) = current_ssid.take()
                && !ssid.is_empty()
            {
                out.push(WifiNetwork {
                    ssid,
                    detail: current_sig.take().unwrap_or_else(|| "Available".to_string()),
                    saved_only: false,
                });
            }
            current_ssid = Some(val.trim().to_string());
            current_sig = None;
        } else if t.starts_with("Signal")
            && current_sig.is_none()
            && let Some((_, val)) = t.split_once(':')
        {
            current_sig = Some(format!("Signal {}", val.trim()));
        }
    }
    if let Some(ssid) = current_ssid
        && !ssid.is_empty()
    {
        out.push(WifiNetwork {
            ssid,
            detail: current_sig.unwrap_or_else(|| "Available".to_string()),
            saved_only: false,
        });
    }
    out.truncate(8);
    out
}

fn parse_saved_profiles(output: &str) -> Vec<WifiNetwork> {
    let mut out = Vec::new();
    for line in output.lines() {
        let t = line.trim();
        if (t.contains("All User Profile") || t.contains("User Profile"))
            && let Some((_, val)) = t.split_once(':')
        {
            let ssid = val.trim().to_string();
            if !ssid.is_empty() && !out.iter().any(|n: &WifiNetwork| n.ssid == ssid) {
                out.push(WifiNetwork {
                    ssid,
                    detail: "Saved · Click".to_string(),
                    saved_only: true,
                });
            }
        }
        if out.len() >= 8 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_live_wifi_and_saved_profiles() {
        let live =
            "SSID 1 : HomeFiber\n    Signal             : 84%\nSSID 2 : Cafe\n    Signal             : 52%\n";
        let parsed = parse_live_networks(live);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].ssid, "HomeFiber");
        assert_eq!(parsed[0].detail, "Signal 84%");

        let profs = "    All User Profile     : GT Neo 5\n    All User Profile     : D-Link\n";
        let saved = parse_saved_profiles(profs);
        assert_eq!(saved.len(), 2);
        assert_eq!(saved[1].ssid, "D-Link");
        assert!(saved[1].saved_only);
    }
}
