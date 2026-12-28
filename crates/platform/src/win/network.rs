//! Live read-only Wi-Fi and Bluetooth helpers for Redemption 2.0's inline tray flyouts.
//!
//! Zero admin elevation required:
//! - Wi-Fi detects the **currently connected** network via `netsh wlan show interfaces` (falling
//!   back to `Get-NetConnectionProfile` when Windows Location permission blocks `WlanQueryInterface`)
//!   and lists **all actively detected, unconnected networks** from `netsh wlan show networks mode=bssid`
//!   (sorted by signal strength descending, never dumping unrelated saved profiles).
//! - Bluetooth enumerates **connected**, **discovered nearby**, and **paired** devices via Win32
//!   `BluetoothFindFirstDevice` / `BluetoothFindNextDevice`, with an async inquiry helper so the
//!   flyout opens instantaneously while discovering nearby devices in the background.

use crate::PlatformError;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use windows::Win32::Devices::Bluetooth::{
    BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS, BluetoothFindDeviceClose,
    BluetoothFindFirstDevice, BluetoothFindNextDevice,
};
use windows::Win32::Foundation::ERROR_NO_MORE_ITEMS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_BINARY, REG_VALUE_TYPE, RegCloseKey, RegEnumKeyExW,
    RegOpenKeyExW, RegQueryValueExW,
};
use windows_core::{BOOL, HSTRING, PWSTR, w};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub detail: String,
    pub connected: bool,
    pub saved_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BluetoothDeviceEntry {
    pub name: String,
    pub detail: String,
    pub connected: bool,
    pub discovered: bool,
}

fn run_cmd(program: &str, args: &[&str]) -> Result<String, PlatformError> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| PlatformError::Other(format!("{program} failed: {e}")))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn run_netsh(args: &[&str]) -> Result<String, PlatformError> {
    run_cmd("netsh", args)
}

/// Returns the currently connected Wi-Fi `(ssid, signal_opt)` using `netsh` when permitted,
/// falling back to `Get-NetConnectionProfile` when Windows Location blocks `WlanQueryInterface`.
pub fn current_wifi_connection() -> Option<(String, Option<String>)> {
    if let Ok(out) = run_netsh(&["wlan", "show", "interfaces"])
        && let Some(conn) = parse_connected_interface(&out)
    {
        return Some(conn);
    }
    if let Ok(out) = run_cmd(
        "powershell",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-NetConnectionProfile -ErrorAction SilentlyContinue | Where-Object { $_.InterfaceAlias -like '*Wi-Fi*' -or $_.InterfaceAlias -like '*Wireless*' -or $_.InterfaceAlias -like '*WLAN*' } | Select-Object -First 1 -ExpandProperty Name",
        ],
    ) {
        let name = out.lines().map(str::trim).find(|l| !l.is_empty());
        if let Some(ssid) = name {
            return Some((ssid.to_string(), None));
        }
    }
    None
}

/// Lists the currently connected Wi-Fi network first followed by all actively detected unconnected
/// networks sorted by signal strength descending. Does **not** dump disconnected saved profiles.
/// Returns `(entries, location_blocked)`.
pub fn list_wifi_networks() -> (Vec<WifiNetwork>, bool) {
    let connected = current_wifi_connection();
    let mut results = Vec::new();
    let mut location_blocked = false;

    if let Some((ref ssid, ref sig)) = connected {
        let detail = match sig {
            Some(s) => format!("Connected · {s}"),
            None => "Connected".to_string(),
        };
        results.push(WifiNetwork {
            ssid: ssid.clone(),
            detail,
            connected: true,
            saved_only: false,
        });
    }

    if let Ok(out) = run_netsh(&["wlan", "show", "networks", "mode=bssid"]) {
        let low = out.to_ascii_lowercase();
        if low.contains("location permission") || low.contains("requires elevation") {
            location_blocked = true;
        } else {
            let mut live = parse_live_networks(&out);
            live.retain(|n| {
                connected
                    .as_ref()
                    .is_none_or(|(cs, _)| !cs.eq_ignore_ascii_case(&n.ssid))
            });
            live.sort_by_key(|n| std::cmp::Reverse(parse_signal_pct(&n.detail)));
            for n in live {
                if !results.iter().any(|r| r.ssid.eq_ignore_ascii_case(&n.ssid)) {
                    results.push(n);
                }
            }
        }
    } else {
        location_blocked = true;
    }

    results.truncate(10);
    (results, location_blocked)
}

/// Connects to a detected or known Wi-Fi SSID (rejects control characters and invalid names).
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

/// Enumerates connected, discovered, and paired Bluetooth devices via Win32 `BluetoothFindFirstDevice`.
/// Pass `active_inquiry = true` on a background thread to scan for nearby unconnected devices.
pub fn list_bluetooth_devices_ex(active_inquiry: bool) -> Vec<BluetoothDeviceEntry> {
    let mut devices = Vec::new();
    let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: BOOL(1),
        fReturnRemembered: BOOL(1),
        fReturnUnknown: BOOL(1),
        fReturnConnected: BOOL(1),
        fIssueInquiry: BOOL(i32::from(active_inquiry)),
        cTimeoutMultiplier: if active_inquiry { 2 } else { 0 },
        hRadio: windows::Win32::Foundation::HANDLE::default(),
    };
    let mut info = BLUETOOTH_DEVICE_INFO {
        dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
        ..Default::default()
    };

    if let Ok(handle) = unsafe { BluetoothFindFirstDevice(&params, &mut info) } {
        loop {
            let end = info
                .szName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szName.len());
            let name = String::from_utf16_lossy(&info.szName[..end]).trim().to_string();
            if !name.is_empty() && !devices.iter().any(|d: &BluetoothDeviceEntry| d.name == name) {
                let connected = info.fConnected.as_bool();
                let paired = info.fAuthenticated.as_bool() || info.fRemembered.as_bool();
                let (detail, discovered) = if connected {
                    ("Connected".to_string(), false)
                } else if !paired {
                    ("Available".to_string(), true)
                } else {
                    ("Paired".to_string(), false)
                };
                devices.push(BluetoothDeviceEntry {
                    name,
                    detail,
                    connected,
                    discovered,
                });
            }
            if unsafe { BluetoothFindNextDevice(handle, &mut info) }.is_err() {
                break;
            }
        }
        unsafe {
            let _ = BluetoothFindDeviceClose(handle);
        }
    }

    if devices.is_empty() {
        for name in read_bt_registry_devices() {
            devices.push(BluetoothDeviceEntry {
                name,
                detail: "Paired".to_string(),
                connected: false,
                discovered: false,
            });
        }
    }

    // Order: Connected first -> Available (discovered nearby) -> Paired (not connected).
    devices.sort_by_key(|d| {
        if d.connected {
            0u8
        } else if d.discovered {
            1u8
        } else {
            2u8
        }
    });
    devices.truncate(10);
    devices
}

/// Fast non-blocking Bluetooth snapshot (connected + cached/paired devices).
pub fn list_bluetooth_devices() -> Vec<BluetoothDeviceEntry> {
    list_bluetooth_devices_ex(false)
}

fn read_bt_registry_devices() -> Vec<String> {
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

fn parse_connected_interface(output: &str) -> Option<(String, Option<String>)> {
    let mut is_connected = false;
    let mut ssid: Option<String> = None;
    let mut signal: Option<String> = None;
    for line in output.lines() {
        let t = line.trim();
        if t.starts_with("State")
            && let Some((_, val)) = t.split_once(':')
        {
            is_connected = val.trim().eq_ignore_ascii_case("connected");
        } else if t.starts_with("SSID")
            && !t.starts_with("BSSID")
            && let Some((_, val)) = t.split_once(':')
        {
            let s = val.trim();
            if !s.is_empty() {
                ssid = Some(s.to_string());
            }
        } else if t.starts_with("Signal")
            && let Some((_, val)) = t.split_once(':')
        {
            let s = val.trim();
            if !s.is_empty() {
                signal = Some(s.to_string());
            }
        }
    }
    if is_connected {
        ssid.map(|s| (s, signal))
    } else {
        None
    }
}

fn parse_signal_pct(detail: &str) -> u32 {
    detail
        .split(|c: char| !c.is_ascii_digit())
        .find(|s| !s.is_empty())
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0)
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
                    connected: false,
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
            connected: false,
            saved_only: false,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_connected_interface_and_live_unconnected_networks() {
        let iface = "    State                  : connected\n    SSID                   : HomeFiber\n    BSSID                  : aa:bb:cc:dd:ee:ff\n    Signal                 : 92%\n";
        let conn = parse_connected_interface(iface).expect("connected iface");
        assert_eq!(conn.0, "HomeFiber");
        assert_eq!(conn.1.as_deref(), Some("92%"));

        let live = "SSID 1 : HomeFiber\n    Signal             : 92%\nSSID 2 : Cafe\n    Signal             : 52%\nSSID 3 : Office-5G\n    Signal             : 78%\n";
        let mut parsed = parse_live_networks(live);
        parsed.retain(|n| n.ssid != conn.0);
        parsed.sort_by_key(|n| std::cmp::Reverse(parse_signal_pct(&n.detail)));
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].ssid, "Office-5G");
        assert_eq!(parsed[0].detail, "Signal 78%");
        assert_eq!(parsed[1].ssid, "Cafe");
    }
}
