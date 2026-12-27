//! Safe, documented Windows AppBar registration (`SHAppBarMessage`) and reversible taskbar
//! visibility helpers (zero `Shell_TrayWnd` spoofing, zero hidden detached watchdog processes).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use velvet_core::config::Edge;
use velvet_core::squircle::Rect;
use velvet_core::store::write_atomic;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_TOP, ABM_GETSTATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_SETSTATE,
    ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, IsWindowVisible, SW_HIDE, SW_SHOWNA, ShowWindowAsync,
};
use windows_core::w;

#[derive(Clone, Debug)]
pub(crate) struct RegisteredBar {
    pub hwnd: isize,
    #[allow(dead_code)]
    pub monitor_id: String,
    #[allow(dead_code)]
    pub edge: Edge,
    #[allow(dead_code)]
    pub thickness: f32,
}

fn app_bar_data(hwnd: isize) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: HWND(hwnd as *mut _),
        ..Default::default()
    }
}

fn state_note_path() -> Option<PathBuf> {
    let dir = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(dir).join("Redemption").join("taskbar-state.txt"))
}

fn legacy_state_note_path() -> Option<PathBuf> {
    let dir = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(dir).join("VelvetShell").join("taskbar-state.txt"))
}

fn explorer_taskbars() -> Vec<HWND> {
    let mut out = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut after = None;
        while let Ok(h) = unsafe { FindWindowExW(None, after, class, None) } {
            if !h.is_invalid() {
                out.push(h);
            }
            after = Some(h);
        }
    }
    out
}

static HIDE_DESIRED: AtomicBool = AtomicBool::new(false);
static TASKBAR_OP_LOCK: Mutex<()> = Mutex::new(());
static TASKBAR_WORKER: OnceLock<Sender<Box<dyn FnOnce() + Send>>> = OnceLock::new();

fn spawn_taskbar_op(job: impl FnOnce() + Send + 'static) {
    let tx = TASKBAR_WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
        let _ = std::thread::Builder::new()
            .name("redemption-taskbar".to_string())
            .spawn(move || {
                while let Ok(task) = rx.recv() {
                    task();
                }
            });
        tx
    });
    let _ = tx.send(Box::new(job));
}

pub fn explorer_taskbar_hidden() -> bool {
    HIDE_DESIRED.load(Ordering::SeqCst)
        || state_note_path().is_some_and(|p| p.exists())
        || legacy_state_note_path().is_some_and(|p| p.exists())
}

/// Re-hides Explorer's taskbar windows if Explorer showed them again while replaced.
pub fn ensure_explorer_taskbar_hidden() {
    if !explorer_taskbar_hidden() {
        return;
    }
    for h in explorer_taskbars() {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                let _ = ShowWindowAsync(h, SW_HIDE);
            }
        }
    }
}

/// Opt-in taskbar replacement: runs `SHAppBarMessage` + `ShowWindowAsync` on a dedicated
/// background worker thread so startup and toggles never stall the UI thread.
pub fn hide_explorer_taskbar() {
    HIDE_DESIRED.store(true, Ordering::SeqCst);
    spawn_taskbar_op(|| {
        let _guard = TASKBAR_OP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if !HIDE_DESIRED.load(Ordering::SeqCst) {
            return;
        }
        let Some(note) = state_note_path() else {
            return;
        };
        if !note.exists() {
            let mut d = app_bar_data(0);
            let prev = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut d) } as u32;
            if !HIDE_DESIRED.load(Ordering::SeqCst) {
                return;
            }
            if write_atomic(&note, prev.to_string().as_bytes()).is_err() {
                return;
            }
        }
        if !HIDE_DESIRED.load(Ordering::SeqCst) {
            return;
        }
        let bars = explorer_taskbars();
        if let Some(primary) = bars.first() {
            let mut d = app_bar_data(primary.0 as isize);
            d.lParam = LPARAM(ABS_AUTOHIDE as isize);
            unsafe {
                SHAppBarMessage(ABM_SETSTATE, &mut d);
            }
        }
        if !HIDE_DESIRED.load(Ordering::SeqCst) {
            return;
        }
        for h in bars {
            unsafe {
                let _ = ShowWindowAsync(h, SW_HIDE);
            }
        }
    });
}

/// Restores Explorer's taskbar visibility and original state synchronously so exit/panic always finishes.
pub fn restore_explorer_taskbar() {
    HIDE_DESIRED.store(false, Ordering::SeqCst);
    let _guard = TASKBAR_OP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let note = state_note_path()
        .filter(|p| p.exists())
        .or_else(|| legacy_state_note_path().filter(|p| p.exists()));
    let Some(note) = note else {
        return;
    };
    let Ok(saved) = fs::read_to_string(&note) else {
        return;
    };
    let bars = explorer_taskbars();
    if bars.is_empty() {
        return;
    }
    let prev_state: u32 = saved.trim().parse().unwrap_or(0);
    for h in &bars {
        unsafe {
            let _ = ShowWindowAsync(*h, SW_SHOWNA);
        }
    }
    if let Some(primary) = bars.first() {
        let mut d = app_bar_data(primary.0 as isize);
        d.lParam = LPARAM(prev_state as isize);
        unsafe {
            SHAppBarMessage(ABM_SETSTATE, &mut d);
        }
    }
    let _ = fs::remove_file(&note);
    if let Some(legacy) = legacy_state_note_path()
        && legacy.exists()
    {
        let _ = fs::remove_file(legacy);
    }
}

/// Registers an application bar reservation using documented `SHAppBarMessage` APIs.
#[allow(dead_code)]
pub(crate) fn register_hwnd_app_bar(
    hwnd: isize,
    callback_msg: u32,
    monitor_bounds: Rect,
    edge: Edge,
    thickness: i32,
) {
    let mut data = app_bar_data(hwnd);
    data.uCallbackMessage = callback_msg;
    unsafe {
        SHAppBarMessage(ABM_NEW, &mut data);
    }

    data.uEdge = match edge {
        Edge::Top => ABE_TOP,
        Edge::Bottom => ABE_BOTTOM,
    };
    let (top, bottom) = match edge {
        Edge::Top => (monitor_bounds.y as i32, monitor_bounds.y as i32 + thickness),
        Edge::Bottom => (
            monitor_bounds.bottom() as i32 - thickness,
            monitor_bounds.bottom() as i32,
        ),
    };
    data.rc = RECT {
        left: monitor_bounds.x as i32,
        top,
        right: monitor_bounds.right() as i32,
        bottom,
    };
    unsafe {
        SHAppBarMessage(ABM_QUERYPOS, &mut data);
        SHAppBarMessage(ABM_SETPOS, &mut data);
    }
}

pub(crate) fn unregister_hwnd_app_bar(hwnd: isize) {
    let mut data = app_bar_data(hwnd);
    unsafe {
        SHAppBarMessage(ABM_REMOVE, &mut data);
    }
}
