//! System Intelligence Engine: composite impact scoring, resource spike explanation,
//! sustained memory-leak trend detection, startup-app impact analysis, and risk classifications.
//!
//! Pure safe Rust (`#![forbid(unsafe_code)]`) operating solely on passive process & HKCU metadata.

use crate::safety::{ProcessRisk, SafetyTier, inspect_process};
use crate::tree::ProcessGroup;
use std::collections::{HashMap, VecDeque};
use velvet_core::models::StartupAppInfo;

const MAX_RAM_HISTORY: usize = 6;
const SPIKE_CPU_DELTA: f32 = 12.0;
const SPIKE_MEM_DELTA_BYTES: u64 = 120 * 1_048_576; // 120 MiB
const LEAK_MIN_SAMPLES: usize = 4;
const LEAK_MIN_GROWTH_BYTES: u64 = 24 * 1_048_576; // 24 MiB

/// Explicit risk tier attached to every optimization or process recommendation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionRisk {
    Safe,
    Caution,
    Protected,
}

/// Per-process-group intelligence insight shown inside the System Intelligence Center.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessInsight {
    pub impact_score: u8,
    pub risk: ProcessRisk,
    pub action_risk: ActionRisk,
    pub alert_tier: u8,
    pub badge_tag: String,
    pub reason: String,
}

/// Startup application impact & safety recommendation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupInsight {
    pub app: StartupAppInfo,
    pub impact_level: u8,
    pub action_risk: ActionRisk,
    pub recommendation: String,
}

/// Tracks recent per-group RAM and CPU history to detect spikes and sustained memory leaks.
#[derive(Clone, Debug, Default)]
pub struct ProcessIntelligenceTracker {
    ram_history: HashMap<String, VecDeque<u64>>,
    prev_cpu: HashMap<String, f32>,
    prev_total_cpu: f32,
}

impl ProcessIntelligenceTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn analyze(
        &mut self,
        groups: &[ProcessGroup],
        total_ram_bytes: u64,
        total_cpu_percent: f32,
    ) -> (Vec<ProcessInsight>, String) {
        let mut insights = Vec::with_capacity(groups.len());
        let mut spike_headline: Option<(f32, String)> = None;
        let mut leak_headline: Option<(u64, String)> = None;
        let mut anomaly_count = 0usize;
        let mut top_impact: Option<(u8, String)> = None;

        let mut seen_names = std::collections::HashSet::with_capacity(groups.len());

        for g in groups {
            seen_names.insert(g.name.clone());
            let mut worst_risk = ProcessRisk::Normal;
            let mut worst_label = "";
            for inst in &g.instances {
                let (risk, label) = inspect_process(
                    &inst.name,
                    inst.pid,
                    g.total_cpu_percent,
                    g.total_memory_bytes,
                    total_ram_bytes,
                    inst.exe_path.as_deref(),
                );
                if risk > worst_risk {
                    worst_risk = risk;
                    worst_label = label;
                }
            }

            let hist = self.ram_history.entry(g.name.clone()).or_default();
            let prev_mem = hist.back().copied();
            hist.push_back(g.total_memory_bytes);
            if hist.len() > MAX_RAM_HISTORY {
                hist.pop_front();
            }
            let prev_cpu = self.prev_cpu.insert(g.name.clone(), g.total_cpu_percent);

            let cpu_delta = prev_cpu.map_or(0.0, |p| g.total_cpu_percent - p);
            let mem_delta = prev_mem.map_or(0, |p| g.total_memory_bytes.saturating_sub(p));
            let is_cpu_spike = prev_cpu.is_some() && cpu_delta >= SPIKE_CPU_DELTA;
            let is_mem_spike = prev_mem.is_some() && mem_delta >= SPIKE_MEM_DELTA_BYTES;

            let leak_growth = detect_leak_growth(hist);
            let is_leak = leak_growth.is_some();

            let ram_share = if total_ram_bytes > 0 {
                (g.total_memory_bytes as f64 / total_ram_bytes as f64).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let mut score = (g.total_cpu_percent * 1.15 + ram_share * 140.0).round() as i32;
            if is_cpu_spike || is_mem_spike {
                score += 15;
            }
            if is_leak {
                score += 15;
            }
            if worst_risk == ProcessRisk::Suspicious {
                score += 25;
                anomaly_count += 1;
            }
            let impact_score = score.clamp(0, 100) as u8;

            let protected = g.safety == SafetyTier::ProtectedCritical;
            let action_risk = match g.safety {
                SafetyTier::ProtectedCritical => ActionRisk::Protected,
                SafetyTier::SystemWarning => ActionRisk::Caution,
                SafetyTier::Normal => ActionRisk::Safe,
            };

            let (badge_tag, reason, alert_tier) = if worst_risk == ProcessRisk::Suspicious {
                (
                    format!("S{impact_score} {worst_label}"),
                    format!("{} ({worst_label})", g.name),
                    3,
                )
            } else if let Some(growth_bytes) = leak_growth {
                let mb = growth_bytes / 1_048_576;
                if leak_headline
                    .as_ref()
                    .is_none_or(|(best, _)| growth_bytes > *best)
                {
                    leak_headline = Some((growth_bytes, format!("Leak watch: {} (+{mb} MB)", g.name)));
                }
                (
                    format!("S{impact_score} LEAK? +{mb}M"),
                    format!("Sustained RAM climb (+{mb} MB)"),
                    3,
                )
            } else if is_cpu_spike {
                let msg = format!("Spike: {} (+{cpu_delta:.0}% CPU)", g.name);
                if spike_headline.as_ref().is_none_or(|(best, _)| cpu_delta > *best) {
                    spike_headline = Some((cpu_delta, msg));
                }
                (
                    format!("S{impact_score} SPIKE"),
                    format!("+{cpu_delta:.0}% CPU surge"),
                    2,
                )
            } else if is_mem_spike {
                let mb = mem_delta / 1_048_576;
                let msg = format!("Spike: {} (+{mb} MB RAM)", g.name);
                if spike_headline.is_none() {
                    spike_headline = Some((0.0, msg));
                }
                (format!("S{impact_score} SPIKE"), format!("+{mb} MB RAM jump"), 2)
            } else if !worst_label.is_empty() {
                (
                    format!("S{impact_score} {worst_label}"),
                    worst_label.to_string(),
                    worst_risk.alert_tier(protected),
                )
            } else if protected {
                (
                    format!("S{impact_score} LOCK"),
                    "Protected OS process".to_string(),
                    1,
                )
            } else {
                (format!("S{impact_score}"), String::new(), 0)
            };

            if top_impact.as_ref().is_none_or(|(best, _)| impact_score > *best) && !protected {
                top_impact = Some((impact_score, g.name.clone()));
            }

            insights.push(ProcessInsight {
                impact_score,
                risk: worst_risk,
                action_risk,
                alert_tier,
                badge_tag,
                reason,
            });
        }

        self.ram_history.retain(|k, _| seen_names.contains(k));
        self.prev_cpu.retain(|k, _| seen_names.contains(k));
        let total_delta = total_cpu_percent - self.prev_total_cpu;
        self.prev_total_cpu = total_cpu_percent;

        let summary = if anomaly_count > 0 {
            format!("{anomaly_count} anomaly alert(s) · Check crimson rows")
        } else if let Some((_, msg)) = leak_headline {
            msg
        } else if let Some((_, msg)) = spike_headline {
            msg
        } else if total_delta >= SPIKE_CPU_DELTA {
            format!("System CPU spiked +{total_delta:.0}%")
        } else if let Some((score, name)) = top_impact {
            format!("Healthy · Top impact: {name} ({score})")
        } else {
            "Healthy · No anomalies".to_string()
        };

        (insights, summary)
    }
}

fn detect_leak_growth(hist: &VecDeque<u64>) -> Option<u64> {
    if hist.len() < LEAK_MIN_SAMPLES {
        return None;
    }
    let slice: Vec<u64> = hist.iter().copied().collect();
    let tail = &slice[slice.len() - LEAK_MIN_SAMPLES..];
    let strictly_climbing = tail.windows(2).all(|w| w[1] > w[0]);
    if !strictly_climbing {
        return None;
    }
    let growth = tail[tail.len() - 1].saturating_sub(tail[0]);
    (growth >= LEAK_MIN_GROWTH_BYTES).then_some(growth)
}

const PROTECTED_STARTUP: &[&str] = &[
    "redemptionshell",
    "securityhealth",
    "windows defender",
    "defender",
    "nvidia",
    "amd",
    "intel",
    "realtek",
];

const OPTIONAL_STARTUP: &[&str] = &[
    "steam", "discord", "epic", "onedrive", "spotify", "adobe", "teams", "skype", "update", "helper",
    "launcher", "edge", "chrome",
];

/// Classifies HKCU startup apps by boot impact and risk so users can safely trim slow boots.
pub fn analyze_startup_apps(apps: &[StartupAppInfo]) -> Vec<StartupInsight> {
    let mut out = Vec::with_capacity(apps.len());
    for app in apps {
        let lower_n = app.name.to_ascii_lowercase();
        let lower_c = app.command.to_ascii_lowercase();
        let is_protected = PROTECTED_STARTUP
            .iter()
            .any(|k| lower_n.contains(k) || lower_c.contains(k));
        let is_optional = OPTIONAL_STARTUP
            .iter()
            .any(|k| lower_n.contains(k) || lower_c.contains(k));
        let (impact_level, action_risk, recommendation) = if is_protected {
            (1, ActionRisk::Protected, "Keep enabled")
        } else if is_optional {
            (3, ActionRisk::Safe, "Optional · Safe to disable")
        } else {
            (2, ActionRisk::Caution, "Review before disabling")
        };
        out.push(StartupInsight {
            app: app.clone(),
            impact_level,
            action_risk,
            recommendation: recommendation.to_string(),
        });
    }
    out.sort_by_key(|s| std::cmp::Reverse(s.impact_level));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use velvet_core::models::ProcessSample;

    fn make_group(name: &str, pid: u32, cpu: f32, mem_mb: u64, path: Option<&str>) -> ProcessGroup {
        let mem = mem_mb * 1_048_576;
        ProcessGroup {
            name: name.to_string(),
            safety: SafetyTier::Normal,
            total_cpu_percent: cpu,
            total_memory_bytes: mem,
            total_disk_bps: 0,
            total_network_bps: 0,
            instances: vec![ProcessSample {
                pid,
                parent_pid: 0,
                name: name.to_string(),
                cpu_percent: cpu,
                memory_bytes: mem,
                disk_bps: 0,
                gpu_percent: 0.0,
                network_bps: 0,
                elevated: false,
                exe_path: path.map(str::to_string),
            }],
        }
    }

    #[test]
    fn detects_sustained_memory_leak_over_four_samples() {
        let mut tracker = ProcessIntelligenceTracker::new();
        let total_ram = 16 * 1_073_741_824u64;
        let mut last_insights = Vec::new();
        let mut last_summary = String::new();
        for mb in [200u64, 212, 226, 240] {
            let groups = vec![make_group("node.exe", 4000, 4.0, mb, None)];
            let (ins, sum) = tracker.analyze(&groups, total_ram, 10.0);
            last_insights = ins;
            last_summary = sum;
        }
        assert_eq!(last_insights[0].alert_tier, 3);
        assert!(last_insights[0].badge_tag.contains("LEAK?"));
        assert!(last_summary.contains("Leak watch: node.exe"));
    }

    #[test]
    fn explains_cpu_spike_and_ranks_impact() {
        let mut tracker = ProcessIntelligenceTracker::new();
        let total_ram = 16 * 1_073_741_824u64;
        let base = vec![
            make_group("chrome.exe", 100, 3.0, 500, None),
            make_group("notepad.exe", 101, 0.5, 20, None),
        ];
        let _ = tracker.analyze(&base, total_ram, 5.0);

        let spiked = vec![
            make_group("chrome.exe", 100, 28.0, 500, None),
            make_group("notepad.exe", 101, 0.5, 20, None),
        ];
        let (ins, summary) = tracker.analyze(&spiked, total_ram, 30.0);
        assert!(ins[0].impact_score > ins[1].impact_score);
        assert!(ins[0].badge_tag.contains("SPIKE"));
        assert!(summary.contains("Spike: chrome.exe"));
    }

    #[test]
    fn classifies_startup_apps_safely() {
        let apps = vec![
            StartupAppInfo {
                name: "RedemptionShell".to_string(),
                command: r#""C:\Redemption 2.0.exe""#.to_string(),
                source: "HKCU Run".to_string(),
                enabled: true,
            },
            StartupAppInfo {
                name: "Steam".to_string(),
                command: r#""C:\Steam\steam.exe" -silent"#.to_string(),
                source: "HKCU Run".to_string(),
                enabled: true,
            },
            StartupAppInfo {
                name: "CustomTool".to_string(),
                command: r#""C:\Tools\tool.exe""#.to_string(),
                source: "HKCU Run".to_string(),
                enabled: true,
            },
        ];
        let out = analyze_startup_apps(&apps);
        assert_eq!(out[0].app.name, "Steam");
        assert_eq!(out[0].action_risk, ActionRisk::Safe);
        assert!(
            out.iter()
                .any(|s| s.app.name == "RedemptionShell" && s.action_risk == ActionRisk::Protected)
        );
        assert!(
            out.iter()
                .any(|s| s.app.name == "CustomTool" && s.action_risk == ActionRisk::Caution)
        );
    }
}
