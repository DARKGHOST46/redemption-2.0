//! Discovers running background / system-tray applications (Windows Defender, Steam, Epic Games
//! Launcher, Discord, Spotify, OneDrive, etc.) so Redemption 2.0's Hidden Tray Icons flyout (`^`)
//! mirrors the Windows notification-area overflow popup with clickable miniature icons.

use crate::win::telemetry;
use velvet_core::models::IconBitmap;

#[derive(Clone, Debug, PartialEq)]
pub struct HiddenTrayApp {
    pub name: String,
    pub exe_key: String,
    pub target: String,
    pub detail: String,
    pub icon: Option<std::sync::Arc<IconBitmap>>,
}

struct KnownTraySpec {
    exe_lower: &'static str,
    name: &'static str,
    exe_key: &'static str,
    target: &'static str,
    detail: &'static str,
}

const KNOWN_TRAY_APPS: &[KnownTraySpec] = &[
    KnownTraySpec {
        exe_lower: "securityhealthsystray.exe",
        name: "Windows Security",
        exe_key: "defender",
        target: "windowsdefender:",
        detail: "Protection active",
    },
    KnownTraySpec {
        exe_lower: "msmpeng.exe",
        name: "Windows Defender",
        exe_key: "defender",
        target: "windowsdefender:",
        detail: "Real-time shield",
    },
    KnownTraySpec {
        exe_lower: "steam.exe",
        name: "Steam",
        exe_key: "steam",
        target: "steam://open/main",
        detail: "Gaming client",
    },
    KnownTraySpec {
        exe_lower: "epicgameslauncher.exe",
        name: "Epic Games",
        exe_key: "epic",
        target: "com.epicgames.launcher://",
        detail: "Launcher running",
    },
    KnownTraySpec {
        exe_lower: "discord.exe",
        name: "Discord",
        exe_key: "discord",
        target: "discord://",
        detail: "Voice & chat",
    },
    KnownTraySpec {
        exe_lower: "spotify.exe",
        name: "Spotify",
        exe_key: "spotify",
        target: "spotify:",
        detail: "Music player",
    },
    KnownTraySpec {
        exe_lower: "onedrive.exe",
        name: "OneDrive",
        exe_key: "onedrive",
        target: "odopen://",
        detail: "Cloud sync",
    },
    KnownTraySpec {
        exe_lower: "nvidia share.exe",
        name: "NVIDIA Overlay",
        exe_key: "nvidia",
        target: "nvidia:",
        detail: "GPU overlay",
    },
    KnownTraySpec {
        exe_lower: "nvcontainer.exe",
        name: "NVIDIA Settings",
        exe_key: "nvidia",
        target: "nvidia:",
        detail: "Driver tray",
    },
    KnownTraySpec {
        exe_lower: "obs64.exe",
        name: "OBS Studio",
        exe_key: "obs",
        target: "obs64.exe",
        detail: "Recorder",
    },
    KnownTraySpec {
        exe_lower: "riotclientservices.exe",
        name: "Riot Client",
        exe_key: "riot",
        target: "riotclient:",
        detail: "Launcher running",
    },
    KnownTraySpec {
        exe_lower: "battle.net.exe",
        name: "Battle.net",
        exe_key: "battlenet",
        target: "battlenet://",
        detail: "Launcher running",
    },
    KnownTraySpec {
        exe_lower: "ubisoftconnect.exe",
        name: "Ubisoft Connect",
        exe_key: "ubisoft",
        target: "uplay://",
        detail: "Launcher running",
    },
    KnownTraySpec {
        exe_lower: "telegram.exe",
        name: "Telegram",
        exe_key: "telegram",
        target: "tg://",
        detail: "Messaging",
    },
    KnownTraySpec {
        exe_lower: "whatsapp.exe",
        name: "WhatsApp",
        exe_key: "whatsapp",
        target: "whatsapp://",
        detail: "Messaging",
    },
    KnownTraySpec {
        exe_lower: "everything.exe",
        name: "Everything",
        exe_key: "everything",
        target: "es:",
        detail: "File indexer",
    },
    KnownTraySpec {
        exe_lower: "qbittorrent.exe",
        name: "qBittorrent",
        exe_key: "qbittorrent",
        target: "qbittorrent.exe",
        detail: "Downloads",
    },
];

/// Returns running background/tray applications (deduplicated, with Windows Security / Defender
/// always surfaced first so the hidden-icons popup matches Windows 11).
pub fn list_hidden_tray_apps() -> Vec<HiddenTrayApp> {
    let mut state = telemetry::CpuSampleState::default();
    let running = telemetry::read_processes(&mut state).unwrap_or_default();
    let running_names: Vec<String> = running.iter().map(|p| p.name.to_ascii_lowercase()).collect();

    let mut out = Vec::new();
    let mut seen_keys = Vec::new();

    for spec in KNOWN_TRAY_APPS {
        if seen_keys.contains(&spec.exe_key) {
            continue;
        }
        let is_running = running_names.iter().any(|n| n == spec.exe_lower);
        if is_running {
            seen_keys.push(spec.exe_key);
            out.push(HiddenTrayApp {
                name: spec.name.to_string(),
                exe_key: spec.exe_key.to_string(),
                target: spec.target.to_string(),
                detail: spec.detail.to_string(),
                icon: None,
            });
        }
    }

    // Ensure Windows Security always appears as the primary quick shield even in restricted sandboxes.
    if !seen_keys.contains(&"defender") {
        out.insert(
            0,
            HiddenTrayApp {
                name: "Windows Security".to_string(),
                exe_key: "defender".to_string(),
                target: "windowsdefender:".to_string(),
                detail: "Open Security".to_string(),
                icon: None,
            },
        );
    }

    out
}
