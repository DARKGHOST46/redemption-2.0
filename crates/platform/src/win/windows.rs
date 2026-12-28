//! Open window enumeration, safe async window actions, and fullscreen detection.

use crate::PlatformError;
use crate::win::monitors::{monitor_id_for_hwnd, monitor_id_from_info, monitor_info_ex};
use crate::win::{is_process_elevated, process_image_path};
use std::path::Path;
use velvet_core::models::WindowSummary;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromWindow};
use windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindow,
    GetWindowLongW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, IsZoomed, PostMessageW, SC_CLOSE, SW_MINIMIZE, SW_RESTORE, SetForegroundWindow,
    ShowWindowAsync, WINDOW_EX_STYLE, WINDOW_STYLE, WM_SYSCOMMAND, WS_CAPTION, WS_EX_APPWINDOW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP, WS_THICKFRAME,
};
use windows_core::BOOL;

fn hwnd_from_u64(id: u64) -> HWND {
    HWND(id as usize as *mut _)
}

fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

fn window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let res = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
    };
    res.is_ok() && cloaked != 0
}

fn is_shell_class(class: &str) -> bool {
    matches!(
        class,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "XamlExplorerHostIslandWindow"
            | "Windows.UI.Core.CoreWindow"
            | "ForegroundStaging"
            | "MultitaskingViewFrame"
            | "RedemptionBarDisplay"
            | "RedemptionBarInput"
            | "RedemptionGlassHost"
            | "VelvetBarDisplay"
            | "VelvetBarInput"
            | "VelvetGlassHost"
    )
}

fn is_click_through(ex: WINDOW_EX_STYLE) -> bool {
    ex.contains(WS_EX_TRANSPARENT) && ex.contains(WS_EX_LAYERED)
}

fn should_list_window(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || is_cloaked(hwnd) {
            return false;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
        if is_click_through(ex) {
            return false;
        }
        let forced_app = ex.contains(WS_EX_APPWINDOW);
        let has_owner = GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
        if !forced_app && (ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE) || has_owner) {
            return false;
        }
        !is_shell_class(&window_class(hwnd))
    }
}

pub(crate) fn list_windows() -> Result<Vec<WindowSummary>, PlatformError> {
    unsafe extern "system" fn callback(hwnd: HWND, data: LPARAM) -> BOOL {
        if should_list_window(hwnd) {
            let title = window_title(hwnd);
            if !title.is_empty() {
                let mut pid = 0u32;
                unsafe {
                    GetWindowThreadProcessId(hwnd, Some(&mut pid));
                }
                let exe_path = process_image_path(pid);
                let app_id = exe_path
                    .as_deref()
                    .and_then(|p| {
                        Path::new(p)
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_ascii_lowercase())
                    })
                    .unwrap_or_else(|| window_class(hwnd).to_ascii_lowercase());
                let out = unsafe { &mut *(data.0 as *mut Vec<WindowSummary>) };
                out.push(WindowSummary {
                    id: hwnd.0 as usize as u64,
                    pid,
                    title,
                    app_id,
                    monitor_id: monitor_id_for_hwnd(hwnd),
                    minimized: unsafe { IsIconic(hwnd).as_bool() },
                    elevated: is_process_elevated(pid),
                    exe_path,
                });
            }
        }
        BOOL(1)
    }

    let mut out = Vec::new();
    let _ = unsafe {
        EnumWindows(
            Some(callback),
            LPARAM((&mut out as *mut Vec<WindowSummary>) as isize),
        )
    };
    Ok(out)
}

fn ensure_valid(id: u64) -> Result<HWND, PlatformError> {
    let hwnd = hwnd_from_u64(id);
    if !unsafe { IsWindow(Some(hwnd)).as_bool() } {
        return Err(PlatformError::NotFound(format!("window {id}")));
    }
    Ok(hwnd)
}

pub(crate) fn activate_window(id: u64) -> Result<(), PlatformError> {
    let hwnd = ensure_valid(id)?;
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
    Ok(())
}

pub(crate) fn minimize_window(id: u64) -> Result<(), PlatformError> {
    let hwnd = ensure_valid(id)?;
    unsafe {
        let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
    }
    Ok(())
}

pub(crate) fn close_window(id: u64) -> Result<(), PlatformError> {
    let hwnd = ensure_valid(id)?;
    unsafe {
        PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0))
            .map_err(|e| PlatformError::Other(e.to_string()))
    }
}

pub(crate) fn is_fullscreen_active(monitor_id: &str) -> Result<bool, PlatformError> {
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_invalid() || !unsafe { IsWindowVisible(fg).as_bool() } || is_cloaked(fg) {
        return Ok(false);
    }

    let mut fg_pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(fg, Some(&mut fg_pid));
    }
    if fg_pid == unsafe { windows::Win32::System::Threading::GetCurrentProcessId() } {
        return Ok(false);
    }

    let fg_mon = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONULL) };
    let Some(info) = (!fg_mon.is_invalid()).then(|| monitor_info_ex(fg_mon)).flatten() else {
        return Ok(false);
    };
    if monitor_id_from_info(&info) != monitor_id {
        return Ok(false);
    }

    // Only treat true exclusive D3D fullscreen games as fullscreen.
    // `QUNS_BUSY` fires for ordinary Windows 11 apps/states and causes false hiding.
    if unsafe { SHQueryUserNotificationState() }.is_ok_and(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN) {
        return Ok(true);
    }

    let class = window_class(fg);
    if is_shell_class(&class) {
        return Ok(false);
    }

    let ex = WINDOW_EX_STYLE(unsafe { GetWindowLongW(fg, GWL_EXSTYLE) } as u32);
    if is_click_through(ex) || ex.contains(WS_EX_NOACTIVATE) {
        return Ok(false);
    }

    let style = WINDOW_STYLE(unsafe { GetWindowLongW(fg, GWL_STYLE) } as u32);
    let zoomed = unsafe { IsZoomed(fg).as_bool() };
    let resizable = style.contains(WS_THICKFRAME);
    if (zoomed && (resizable || style.contains(WS_CAPTION))) || (resizable && !style.contains(WS_POPUP)) {
        return Ok(false);
    }

    let mut rect = RECT::default();
    if unsafe { GetWindowRect(fg, &mut rect) }.is_err() {
        return Ok(false);
    }
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return Ok(false);
    }
    let m = info.monitorInfo.rcMonitor;
    Ok(rect.left <= m.left && rect.top <= m.top && rect.right >= m.right && rect.bottom >= m.bottom)
}

/// Returns the foreground window handle ID when it belongs to another visible user app window.
pub fn foreground_window_id() -> Option<u64> {
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_invalid() || !unsafe { IsWindowVisible(fg).as_bool() } || is_cloaked(fg) {
        return None;
    }
    let mut fg_pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(fg, Some(&mut fg_pid));
    }
    if fg_pid == unsafe { windows::Win32::System::Threading::GetCurrentProcessId() } {
        return None;
    }
    if is_shell_class(&window_class(fg)) {
        return None;
    }
    Some(fg.0 as usize as u64)
}
