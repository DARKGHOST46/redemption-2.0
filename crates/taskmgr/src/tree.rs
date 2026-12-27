//! Process grouping, filtering, and sorting view-model builder.

use crate::safety::{SafetyTier, classify_process};
use std::collections::BTreeMap;
use velvet_core::models::ProcessSample;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProcessSort {
    #[default]
    CpuDesc,
    MemoryDesc,
    NameAsc,
    PidAsc,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProcessGroup {
    pub name: String,
    pub safety: SafetyTier,
    pub total_cpu_percent: f32,
    pub total_memory_bytes: u64,
    pub total_disk_bps: u64,
    pub total_network_bps: u64,
    pub instances: Vec<ProcessSample>,
}

/// Filters processes by substring query, groups them by image name, and sorts deterministically.
pub fn build_process_groups(
    samples: &[ProcessSample],
    query: &str,
    sort: ProcessSort,
    self_pid: u32,
) -> Vec<ProcessGroup> {
    let q = query.trim().to_ascii_lowercase();
    let mut map: BTreeMap<String, Vec<ProcessSample>> = BTreeMap::new();

    for sample in samples {
        if !q.is_empty()
            && !sample.name.to_ascii_lowercase().contains(&q)
            && !sample.pid.to_string().contains(&q)
        {
            continue;
        }
        map.entry(sample.name.clone()).or_default().push(sample.clone());
    }

    let mut groups: Vec<ProcessGroup> = map
        .into_iter()
        .map(|(name, mut instances)| {
            instances.sort_by_key(|p| p.pid);
            let safety = instances
                .iter()
                .map(|p| classify_process(&p.name, p.pid, self_pid))
                .min_by_key(|tier| match tier {
                    SafetyTier::ProtectedCritical => 0,
                    SafetyTier::SystemWarning => 1,
                    SafetyTier::Normal => 2,
                })
                .unwrap_or(SafetyTier::Normal);

            let total_cpu_percent = instances.iter().map(|p| p.cpu_percent).sum();
            let total_memory_bytes = instances.iter().map(|p| p.memory_bytes).sum();
            let total_disk_bps = instances.iter().map(|p| p.disk_bps).sum();
            let total_network_bps = instances.iter().map(|p| p.network_bps).sum();

            ProcessGroup {
                name,
                safety,
                total_cpu_percent,
                total_memory_bytes,
                total_disk_bps,
                total_network_bps,
                instances,
            }
        })
        .collect();

    match sort {
        ProcessSort::CpuDesc => {
            groups.sort_by(|a, b| b.total_cpu_percent.total_cmp(&a.total_cpu_percent));
        }
        ProcessSort::MemoryDesc => {
            groups.sort_by_key(|g| std::cmp::Reverse(g.total_memory_bytes));
        }
        ProcessSort::NameAsc => {
            groups.sort_by_key(|g| g.name.to_ascii_lowercase());
        }
        ProcessSort::PidAsc => {
            groups.sort_by_key(|g| g.instances.first().map_or(u32::MAX, |p| p.pid));
        }
    }

    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, name: &str, cpu: f32, mem: u64) -> ProcessSample {
        ProcessSample {
            pid,
            parent_pid: 0,
            name: name.to_string(),
            cpu_percent: cpu,
            memory_bytes: mem,
            disk_bps: 0,
            gpu_percent: 0.0,
            network_bps: 0,
            elevated: false,
            exe_path: None,
        }
    }

    #[test]
    fn groups_filters_and_sorts_processes() {
        let samples = vec![
            proc(200, "chrome.exe", 12.0, 400),
            proc(205, "chrome.exe", 8.0, 600),
            proc(100, "csrss.exe", 1.0, 50),
            proc(300, "code.exe", 35.0, 900),
        ];

        let by_cpu = build_process_groups(&samples, "", ProcessSort::CpuDesc, 9999);
        assert_eq!(by_cpu[0].name, "code.exe");
        assert_eq!(by_cpu[1].name, "chrome.exe");
        assert_eq!(by_cpu[1].instances.len(), 2);
        assert!((by_cpu[1].total_cpu_percent - 20.0).abs() < 1e-4);

        let by_mem = build_process_groups(&samples, "", ProcessSort::MemoryDesc, 9999);
        assert_eq!(by_mem[0].name, "chrome.exe");
        assert_eq!(by_mem[0].total_memory_bytes, 1000);

        let filtered = build_process_groups(&samples, "csr", ProcessSort::NameAsc, 9999);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].safety, SafetyTier::ProtectedCritical);
    }
}
