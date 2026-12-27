//! Safety guardrails preventing accidental termination of critical Windows processes.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SafetyTier {
    /// Kernel, session, security, or shell-host process: termination strictly blocked.
    ProtectedCritical,
    /// Core desktop/system service process: requires explicit user confirmation warning.
    SystemWarning,
    /// Ordinary user or background application.
    Normal,
}

const CRITICAL_IMAGES: &[&str] = &[
    "system",
    "system idle process",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "lsaiso.exe",
    "fontdrvhost.exe",
    "secure system",
];

const WARNING_IMAGES: &[&str] = &[
    "dwm.exe",
    "explorer.exe",
    "svchost.exe",
    "sihost.exe",
    "taskhostw.exe",
];

/// Classifies a process by executable image name, PID, and the current shell host PID.
pub fn classify_process(name: &str, pid: u32, self_pid: u32) -> SafetyTier {
    if pid == 0 || pid == 4 || pid == self_pid {
        return SafetyTier::ProtectedCritical;
    }
    let lower = name.trim().to_ascii_lowercase();
    if CRITICAL_IMAGES.contains(&lower.as_str()) {
        return SafetyTier::ProtectedCritical;
    }
    if WARNING_IMAGES.contains(&lower.as_str()) {
        return SafetyTier::SystemWarning;
    }
    SafetyTier::Normal
}

/// Returns whether the Task Manager UI may offer termination for this process.
pub fn can_terminate(name: &str, pid: u32, self_pid: u32) -> bool {
    classify_process(name, pid, self_pid) != SafetyTier::ProtectedCritical
}

/// Lightweight, read-only heuristic risk classification (zero memory reads, zero AV-risk APIs).
/// Flags suspicious locations/names for user review and highlights RAM/CPU hogs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProcessRisk {
    #[default]
    Normal,
    HighMemory,
    HighCpu,
    Suspicious,
}

impl ProcessRisk {
    pub fn alert_tier(self, is_protected: bool) -> u8 {
        match self {
            Self::Suspicious => 3,
            Self::HighMemory | Self::HighCpu => 2,
            Self::Normal if is_protected => 1,
            Self::Normal => 0,
        }
    }
}

const SYSTEM_ROOT_ONLY: &[&str] = &[
    "svchost.exe",
    "csrss.exe",
    "lsass.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "smss.exe",
    "fontdrvhost.exe",
    "dwm.exe",
    "explorer.exe",
    "taskhostw.exe",
    "sihost.exe",
];

const LOOKALIKE_NAMES: &[&str] = &[
    "svch0st.exe",
    "scvhost.exe",
    "svchosl.exe",
    "csrs.exe",
    "cssrs.exe",
    "lsas.exe",
    "lssas.exe",
    "expl0rer.exe",
    "exp1orer.exe",
    "winlog0n.exe",
    "taskh0stw.exe",
    "windefend.exe",
];

const SUSPICIOUS_SUFFIXES: &[&str] = &[
    ".pdf.exe",
    ".doc.exe",
    ".docx.exe",
    ".xls.exe",
    ".xlsx.exe",
    ".jpg.exe",
    ".jpeg.exe",
    ".png.exe",
    ".gif.exe",
    ".mp4.exe",
    ".mp3.exe",
    ".zip.exe",
    ".rar.exe",
    ".txt.exe",
    ".bat.exe",
    ".cmd.exe",
    ".vbs.exe",
    ".scr",
    ".pif",
];

const HIGH_MEMORY_ABS_BYTES: u64 = 1_610_612_736; // 1.5 GiB
const HIGH_MEMORY_SHARE: f64 = 0.12; // 12% of total RAM
const HIGH_CPU_PERCENT: f32 = 25.0;

/// Inspects passive process metadata (`name`, `exe_path`, CPU, RAM) to flag anomalies or hogs.
/// Never replaces Windows Defender; highlights unusual items so the user can check them quickly.
pub fn inspect_process(
    name: &str,
    pid: u32,
    cpu_percent: f32,
    memory_bytes: u64,
    total_ram_bytes: u64,
    exe_path: Option<&str>,
) -> (ProcessRisk, &'static str) {
    if pid == 0 || pid == 4 {
        return (ProcessRisk::Normal, "");
    }
    let lower_name = name.trim().to_ascii_lowercase();

    if LOOKALIKE_NAMES.contains(&lower_name.as_str()) {
        return (ProcessRisk::Suspicious, "LOOKALIKE");
    }
    if SUSPICIOUS_SUFFIXES.iter().any(|s| lower_name.ends_with(s)) {
        return (ProcessRisk::Suspicious, "ODD FILE");
    }

    if let Some(raw_path) = exe_path {
        let lower_path = raw_path.trim().to_ascii_lowercase();
        if !lower_path.is_empty() {
            if SYSTEM_ROOT_ONLY.contains(&lower_name.as_str())
                && !lower_path.starts_with(r"c:\windows\")
                && !lower_path.starts_with(r"\systemroot\")
            {
                return (ProcessRisk::Suspicious, "FAKE PATH");
            }
            if lower_path.contains(r"\appdata\local\temp\") || lower_path.contains(r"\windows\temp\") {
                return (ProcessRisk::Suspicious, "TEMP DIR");
            }
            if lower_path.contains(r"\users\public\") {
                return (ProcessRisk::Suspicious, "PUBLIC DIR");
            }
            if lower_path.contains(r"\downloads\") {
                return (ProcessRisk::Suspicious, "DOWNLOADS");
            }
        }
    }

    let ram_share = if total_ram_bytes > 0 {
        memory_bytes as f64 / total_ram_bytes as f64
    } else {
        0.0
    };
    if memory_bytes >= HIGH_MEMORY_ABS_BYTES || ram_share >= HIGH_MEMORY_SHARE {
        return (ProcessRisk::HighMemory, "HIGH RAM");
    }
    if cpu_percent >= HIGH_CPU_PERCENT {
        return (ProcessRisk::HighCpu, "HIGH CPU");
    }

    (ProcessRisk::Normal, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_critical_windows_processes_and_self() {
        assert_eq!(
            classify_process("csrss.exe", 612, 9999),
            SafetyTier::ProtectedCritical
        );
        assert_eq!(
            classify_process("LSASS.EXE", 780, 9999),
            SafetyTier::ProtectedCritical
        );
        assert_eq!(classify_process("System", 4, 9999), SafetyTier::ProtectedCritical);
        assert_eq!(
            classify_process("Redemption.exe", 9999, 9999),
            SafetyTier::ProtectedCritical
        );
        assert!(!can_terminate("wininit.exe", 500, 9999));

        assert_eq!(classify_process("dwm.exe", 1120, 9999), SafetyTier::SystemWarning);
        assert_eq!(
            classify_process("explorer.exe", 2340, 9999),
            SafetyTier::SystemWarning
        );
        assert!(can_terminate("explorer.exe", 2340, 9999));

        assert_eq!(classify_process("notepad.exe", 4200, 9999), SafetyTier::Normal);
        assert!(can_terminate("notepad.exe", 4200, 9999));
    }

    #[test]
    fn detects_suspicious_paths_lookalikes_and_resource_hogs() {
        let ram = 16 * 1_073_741_824u64;
        assert_eq!(
            inspect_process(
                "svchost.exe",
                1200,
                0.2,
                20_000_000,
                ram,
                Some(r"C:\Windows\System32\svchost.exe")
            )
            .0,
            ProcessRisk::Normal
        );
        assert_eq!(
            inspect_process(
                "svchost.exe",
                1201,
                0.2,
                20_000_000,
                ram,
                Some(r"C:\Users\Dark\Desktop\svchost.exe")
            ),
            (ProcessRisk::Suspicious, "FAKE PATH")
        );
        assert_eq!(
            inspect_process("svch0st.exe", 1202, 0.1, 10_000_000, ram, None),
            (ProcessRisk::Suspicious, "LOOKALIKE")
        );
        assert_eq!(
            inspect_process("invoice.pdf.exe", 1203, 0.1, 10_000_000, ram, None),
            (ProcessRisk::Suspicious, "ODD FILE")
        );
        assert_eq!(
            inspect_process(
                "helper.exe",
                1204,
                0.1,
                10_000_000,
                ram,
                Some(r"C:\Users\Dark\AppData\Local\Temp\helper.exe")
            ),
            (ProcessRisk::Suspicious, "TEMP DIR")
        );
        assert_eq!(
            inspect_process("chrome.exe", 1205, 5.0, 2_200_000_000, ram, None),
            (ProcessRisk::HighMemory, "HIGH RAM")
        );
        assert_eq!(
            inspect_process("rustc.exe", 1206, 42.0, 300_000_000, ram, None),
            (ProcessRisk::HighCpu, "HIGH CPU")
        );
        assert_eq!(
            inspect_process("notepad.exe", 1207, 0.1, 20_000_000, ram, None).0,
            ProcessRisk::Normal
        );
    }
}
