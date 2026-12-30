//! Multi-monitor enumeration with Per-Monitor V2 effective DPI scaling.

use crate::PlatformError;
use crate::win::utf16_to_string;
use velvet_core::models::MonitorInfo;
use velvet_core::squircle::Rect;
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetDC, GetDeviceCaps, GetMonitorInfoW, HDC, HMONITOR, LOGPIXELSX,
    MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromWindow, ReleaseDC,
};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows_core::{BOOL, s, w};

fn effective_scale_factor(hmon: HMONITOR) -> f32 {
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    unsafe {
        if let Ok(shcore) = LoadLibraryW(w!("shcore.dll"))
            && let Some(func) = GetProcAddress(shcore, s!("GetDpiForMonitor"))
        {
            let get_dpi: unsafe extern "system" fn(HMONITOR, i32, *mut u32, *mut u32) -> i32 =
                std::mem::transmute(func);
            let mut dpi_x = 96u32;
            let mut dpi_y = 96u32;
            // MDT_EFFECTIVE_DPI = 0
            if get_dpi(hmon, 0, &mut dpi_x, &mut dpi_y) == 0 && dpi_x > 0 {
                return dpi_x as f32 / 96.0;
            }
        }
        // Windows 7 fallback: system logical DPI from primary DC.
        let hdc = GetDC(None);
        let dpi_x = if !hdc.is_invalid() {
            let d = GetDeviceCaps(Some(hdc), LOGPIXELSX);
            let _ = ReleaseDC(None, hdc);
            d
        } else {
            96
        };
        if dpi_x > 0 { dpi_x as f32 / 96.0 } else { 1.0 }
    }
}

fn rect_from_win32(r: RECT) -> Rect {
    Rect::new(
        r.left as f32,
        r.top as f32,
        (r.right - r.left).max(0) as f32,
        (r.bottom - r.top).max(0) as f32,
    )
}

pub(crate) fn monitor_info_ex(hmon: HMONITOR) -> Option<MONITORINFOEXW> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let ok = unsafe { GetMonitorInfoW(hmon, &mut info.monitorInfo as *mut _).as_bool() };
    ok.then_some(info)
}

pub(crate) fn monitor_id_from_info(info: &MONITORINFOEXW) -> String {
    let id = utf16_to_string(&info.szDevice);
    if id.is_empty() { "DISPLAY".to_string() } else { id }
}

pub(crate) fn monitor_id_for_hwnd(hwnd: windows::Win32::Foundation::HWND) -> String {
    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    monitor_info_ex(hmon)
        .map(|info| monitor_id_from_info(&info))
        .unwrap_or_else(|| "DISPLAY".to_string())
}

pub(crate) fn enumerate_monitors() -> Result<Vec<MonitorInfo>, PlatformError> {
    unsafe extern "system" fn callback(hmon: HMONITOR, _hdc: HDC, _rect: *mut RECT, data: LPARAM) -> BOOL {
        let out = unsafe { &mut *(data.0 as *mut Vec<MonitorInfo>) };
        if let Some(info) = monitor_info_ex(hmon) {
            let scale_factor = effective_scale_factor(hmon);
            out.push(MonitorInfo {
                id: monitor_id_from_info(&info),
                bounds: rect_from_win32(info.monitorInfo.rcMonitor),
                work_area: rect_from_win32(info.monitorInfo.rcWork),
                scale_factor,
                primary: (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
            });
        }
        BOOL(1)
    }

    let mut monitors: Vec<MonitorInfo> = Vec::new();
    let ok = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(callback),
            LPARAM((&mut monitors as *mut Vec<MonitorInfo>) as isize),
        )
        .as_bool()
    };
    if !ok && monitors.is_empty() {
        return Err(PlatformError::Other("EnumDisplayMonitors failed".to_string()));
    }
    Ok(monitors)
}
