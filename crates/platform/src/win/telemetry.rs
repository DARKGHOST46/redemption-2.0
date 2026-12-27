//! Live CPU, RAM, and process telemetry using documented Win32 APIs.

use crate::PlatformError;
use crate::win::{OwnedHandle, is_process_elevated, process_image_path, utf16_to_string};
use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};
use velvet_core::models::{ProcessSample, SystemSnapshot};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, FILETIME};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetProcessTimes, GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_TERMINATE, PROCESS_VM_READ, TerminateProcess,
};

#[derive(Default)]
pub(crate) struct CpuSampleState {
    prev_system: Option<(u64, u64, u64)>,
    prev_procs: HashMap<u32, (u64, u64)>,
    path_cache: HashMap<u32, Option<String>>,
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn system_times() -> Option<(u64, u64, u64)> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
    Some((
        filetime_to_u64(idle),
        filetime_to_u64(kernel),
        filetime_to_u64(user),
    ))
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(crate) fn read_snapshot(state: &mut CpuSampleState) -> Result<SystemSnapshot, PlatformError> {
    let mut mem = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut mem) }
        .map_err(|e| PlatformError::Other(format!("GlobalMemoryStatusEx failed: {e}")))?;

    let cpu_total_percent = if let Some(cur @ (idle, kernel, user)) = system_times() {
        let pct = if let Some((p_idle, p_kernel, p_user)) = state.prev_system {
            let d_idle = idle.saturating_sub(p_idle);
            let d_total = kernel
                .saturating_sub(p_kernel)
                .saturating_add(user.saturating_sub(p_user));
            if d_total > 0 {
                ((d_total.saturating_sub(d_idle)) as f64 / d_total as f64 * 100.0).clamp(0.0, 100.0) as f32
            } else {
                0.0
            }
        } else {
            0.0
        };
        state.prev_system = Some(cur);
        pct
    } else {
        0.0
    };

    Ok(SystemSnapshot {
        timestamp_unix: now_unix(),
        cpu_total_percent,
        memory_used_bytes: mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys),
        memory_total_bytes: mem.ullTotalPhys,
        disk_bps: 0,
        network_bps: 0,
        gpu_percent: 0.0,
    })
}

pub(crate) fn read_processes(state: &mut CpuSampleState) -> Result<Vec<ProcessSample>, PlatformError> {
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .map_err(|e| PlatformError::Other(format!("CreateToolhelp32Snapshot failed: {e}")))?;
    let snap_guard = OwnedHandle(snap);

    let sys_total = system_times().map(|(_, k, u)| k.saturating_add(u)).unwrap_or(0);
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut alive = HashSet::new();
    let mut out = Vec::new();

    let mut has_entry = unsafe { Process32FirstW(snap_guard.0, &mut entry).is_ok() };
    while has_entry {
        let pid = entry.th32ProcessID;
        alive.insert(pid);
        let name = utf16_to_string(&entry.szExeFile);

        let (memory_bytes, cpu_percent) = read_process_metrics(pid, sys_total, &mut state.prev_procs);
        // Cache executable path per PID via limited-info query (no memory reads, zero Defender risk).
        let exe_path = state
            .path_cache
            .entry(pid)
            .or_insert_with(|| process_image_path(pid))
            .clone();
        out.push(ProcessSample {
            pid,
            parent_pid: entry.th32ParentProcessID,
            name,
            cpu_percent,
            memory_bytes,
            disk_bps: 0,
            gpu_percent: 0.0,
            network_bps: 0,
            elevated: is_process_elevated(pid),
            exe_path,
        });
        has_entry = unsafe { Process32NextW(snap_guard.0, &mut entry).is_ok() };
    }

    state.prev_procs.retain(|pid, _| alive.contains(pid));
    state.path_cache.retain(|pid, _| alive.contains(pid));
    Ok(out)
}

fn read_process_metrics(pid: u32, sys_total: u64, prev_procs: &mut HashMap<u32, (u64, u64)>) -> (u64, f32) {
    if pid == 0 {
        return (0, 0.0);
    }
    let handle = unsafe {
        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, pid)
            .or_else(|_| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid))
    };
    let Ok(raw) = handle else {
        return (0, 0.0);
    };
    let guard = OwnedHandle(raw);

    let mut pmc = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    let memory_bytes = if unsafe {
        GetProcessMemoryInfo(guard.0, &mut pmc, size_of::<PROCESS_MEMORY_COUNTERS>() as u32).is_ok()
    } {
        pmc.WorkingSetSize as u64
    } else {
        0
    };

    let (mut creation, mut exit, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    let cpu_percent =
        if unsafe { GetProcessTimes(guard.0, &mut creation, &mut exit, &mut kernel, &mut user).is_ok() }
            && sys_total > 0
        {
            let proc_time = filetime_to_u64(kernel).saturating_add(filetime_to_u64(user));
            let pct = if let Some((prev_proc, prev_sys)) = prev_procs.get(&pid) {
                let d_proc = proc_time.saturating_sub(*prev_proc);
                let d_sys = sys_total.saturating_sub(*prev_sys);
                if d_sys > 0 {
                    (d_proc as f64 / d_sys as f64 * 100.0).clamp(0.0, 100.0) as f32
                } else {
                    0.0
                }
            } else {
                0.0
            };
            prev_procs.insert(pid, (proc_time, sys_total));
            pct
        } else {
            0.0
        };

    (memory_bytes, cpu_percent)
}

pub(crate) fn terminate_process(pid: u32) -> Result<(), PlatformError> {
    // Defense in depth: never allow kernel idle/System or the shell host to terminate itself here.
    let self_pid = unsafe { GetCurrentProcessId() };
    if pid == 0 || pid == 4 || pid == self_pid {
        return Err(PlatformError::AccessDenied);
    }
    let handle = unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) }.map_err(|e| {
        if e.code() == ERROR_ACCESS_DENIED.to_hresult() {
            PlatformError::AccessDenied
        } else {
            PlatformError::NotFound(format!("pid {pid}: {e}"))
        }
    })?;
    let guard = OwnedHandle(handle);
    unsafe { TerminateProcess(guard.0, 1) }.map_err(|e| {
        if e.code() == ERROR_ACCESS_DENIED.to_hresult() {
            PlatformError::AccessDenied
        } else {
            PlatformError::Other(format!("TerminateProcess({pid}) failed: {e}"))
        }
    })
}
