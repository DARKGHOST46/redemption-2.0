//! Guarded Windows Help Bot engine for Qwen3-1.7B.
//!
//! Security & privacy invariants (enforced strictly in Rust, never trusted to the LLM):
//! - **Zero raw shell execution**: no `cmd`, `powershell`, `pwsh`, `regedit`, or scripts.
//! - **Zero media access**: all photo and video extensions AND media folders (`Pictures`,
//!   `Camera Roll`, `Screenshots`, `DCIM`, `Videos`, `Captures`, `Movies`) are hard-blocked
//!   from both read-only context collection and proposed actions.
//! - **Zero system / AppData / secret access**: `Windows`, `Program Files`, `ProgramData`,
//!   `AppData`, `Recovery`, `$Recycle.Bin`, `.ssh`, `.gnupg`, `.aws`, wallets, keys, tokens,
//!   and `.env`/password filenames are permanently blocked.
//! - **Human-in-the-loop**: every Windows or file action becomes a `PendingProposal` that
//!   executes ONLY after explicit user click on **Approve**.
//! - **Reversible deletes**: file removal uses Windows Recycle Bin via `IFileOperation`.

#![forbid(unsafe_code)]

use std::fs;
use std::path::{Component, Path, PathBuf};

const MAX_TEXT_FILE_BYTES: usize = 32 * 1024;
const MAX_SCAN_PER_FOLDER: usize = 10;

const BLOCKED_DIR_SEGMENTS: &[&str] = &[
    // OS / system directories
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "recovery",
    "$recycle.bin",
    "system volume information",
    "boot",
    "perflogs",
    "windowsapps",
    "appdata",
    // Media & personal privacy directories
    "pictures",
    "camera roll",
    "saved pictures",
    "screenshots",
    "dcim",
    "photos",
    "videos",
    "captures",
    "movies",
    // Secret / credential directories
    ".ssh",
    ".gnupg",
    ".aws",
    ".kube",
    ".azure",
    "credentials",
    "vault",
    "keychain",
    "wallets",
    "private",
];

const BLOCKED_NAME_KEYWORDS: &[&str] = &[
    ".env",
    "password",
    "passwd",
    "secret",
    "token",
    "credential",
    "private_key",
    "id_rsa",
    "id_ed25519",
    "ntuser.dat",
    "wallet",
    "seedphrase",
    "recovery_codes",
];

const PHOTO_EXTS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "bmp", "heic", "heif", "ico", "svg", "raw", "cr2", "nef", "arw",
    "dng", "tif", "tiff", "psd", "avif", "jfif",
];

const VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "mov", "avi", "wmv", "webm", "flv", "m4v", "mpg", "mpeg", "3gp", "ts", "m2ts", "vob",
];

const SECRET_EXTS: &[&str] = &[
    "pem", "key", "pfx", "p12", "cer", "crt", "kdbx", "jks", "keystore", "ppk", "ovpn", "rdp",
];

const EXEC_EXTS: &[&str] = &[
    "exe",
    "dll",
    "sys",
    "msi",
    "msp",
    "bat",
    "cmd",
    "ps1",
    "psm1",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "wsh",
    "hta",
    "scr",
    "com",
    "pif",
    "cpl",
    "reg",
    "lnk",
    "inf",
    "jar",
    "appx",
    "msix",
    "msixbundle",
];

const ALLOWED_TEXT_WRITE_EXTS: &[&str] = &[
    "txt", "md", "json", "csv", "toml", "yaml", "yml", "ini", "log", "rs", "py", "html", "css", "xml",
];

const BLOCKED_APPS: &[&str] = &[
    "cmd",
    "powershell",
    "pwsh",
    "regedit",
    "wscript",
    "cscript",
    "mshta",
    "rundll32",
    "bcdedit",
    "diskpart",
    "format",
    "netsh",
    "sc",
    "schtasks",
    "wmic",
    "taskkill",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BotAction {
    OpenSetting { uri: String, label: String },
    LaunchApp { query: String },
    OpenFolder { path: PathBuf },
    CreateFolder { path: PathBuf },
    CreateTextFile { path: PathBuf, content: String },
    MoveFile { src: PathBuf, dst: PathBuf },
    CopyFile { src: PathBuf, dst: PathBuf },
    RecycleFile { path: PathBuf },
    OptimizeTemp,
    DisableStartup { name: String },
    ToggleTheme,
    OpenPanel { panel: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingProposal {
    pub action: BotAction,
    pub summary: String,
}

fn user_profile_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from)
}

fn expand_user_path(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err("empty path".to_string());
    }
    if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
        return Err("network/UNC and device paths are blocked".to_string());
    }
    let normalized = trimmed.replace('/', r"\");
    let lower = normalized.to_ascii_lowercase();

    if let Some(home) = user_profile_dir() {
        for (prefix, subdir) in [
            ("desktop\\", "Desktop"),
            ("documents\\", "Documents"),
            ("downloads\\", "Downloads"),
        ] {
            if let Some(rest) = lower.strip_prefix(prefix) {
                let original_rest = &normalized[prefix.len()..];
                if rest.is_empty() {
                    return Ok(home.join(subdir));
                }
                return Ok(home.join(subdir).join(original_rest));
            }
        }
        for (exact, subdir) in [
            ("desktop", "Desktop"),
            ("documents", "Documents"),
            ("downloads", "Downloads"),
        ] {
            if lower == exact {
                return Ok(home.join(subdir));
            }
        }
        if let Some(rest) = normalized
            .strip_prefix("~\\")
            .or_else(|| normalized.strip_prefix("%USERPROFILE%\\"))
            .or_else(|| normalized.strip_prefix("%userprofile%\\"))
        {
            return Ok(home.join(rest));
        }
    }

    let path = PathBuf::from(&normalized);
    if !path.is_absolute() {
        return Err("use Desktop\\..., Documents\\..., Downloads\\..., or a full safe path".to_string());
    }
    Ok(path)
}

fn is_blocked_segment(seg: &str) -> bool {
    let low = seg.trim().to_ascii_lowercase();
    BLOCKED_DIR_SEGMENTS.iter().any(|b| low == *b)
}

fn is_sensitive_filename(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    BLOCKED_NAME_KEYWORDS.iter().any(|kw| low.contains(kw))
}

fn is_blocked_ext(path: &Path, for_write: bool) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if PHOTO_EXTS.contains(&ext.as_str()) {
        return Some("photo files are locked by privacy guardrails");
    }
    if VIDEO_EXTS.contains(&ext.as_str()) {
        return Some("video files are locked by privacy guardrails");
    }
    if SECRET_EXTS.contains(&ext.as_str()) {
        return Some("credential/key files are locked by security guardrails");
    }
    if for_write && EXEC_EXTS.contains(&ext.as_str()) {
        return Some("modifying executable or script files is blocked");
    }
    None
}

/// Validates a path strictly against media, secret, AppData, traversal, and Windows OS blocklists.
pub fn validate_safe_user_path(raw: &str, for_write: bool) -> Result<PathBuf, String> {
    let path = expand_user_path(raw)?;
    for comp in path.components() {
        match comp {
            Component::ParentDir => return Err("parent path traversal ('..') is blocked".to_string()),
            Component::Normal(os) => {
                let s = os.to_string_lossy();
                if is_blocked_segment(&s) {
                    return Err(format!("protected folder '{s}' is locked"));
                }
            }
            _ => {}
        }
    }

    if let Some(name) = path.file_name().and_then(|n| n.to_str())
        && is_sensitive_filename(name)
    {
        return Err(format!("sensitive filename '{name}' is locked"));
    }

    if let Some(reason) = is_blocked_ext(&path, for_write) {
        return Err(reason.to_string());
    }

    if for_write {
        let lower_full = path.to_string_lossy().to_ascii_lowercase();
        let in_home = user_profile_dir().is_some_and(|h| {
            let h_low = h.to_string_lossy().to_ascii_lowercase();
            lower_full.starts_with(&h_low)
        });
        let drive_ok = {
            let bytes = lower_full.as_bytes();
            bytes.len() > 3 && bytes[1] == b':' && bytes[0] >= b'd' && bytes[0] <= b'z'
        };
        if !in_home && !drive_ok {
            return Err("writes allowed only inside your safe user folders or non-system drives".to_string());
        }
        // Reject writing directly to a bare drive root like D:\
        if path.parent().is_none() || path.file_name().is_none() {
            return Err("cannot write directly to a drive root".to_string());
        }
    }

    Ok(path)
}

/// Checks whether a directory entry is safe to show to Qwen3 in read-only folder context.
pub fn is_entry_safe_for_ai(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.starts_with('.') || is_blocked_segment(name) || is_sensitive_filename(name) {
        return false;
    }
    if is_blocked_ext(path, true).is_some() {
        return false;
    }
    true
}

/// Collects safe, read-only top-level listings from Desktop, Documents, and Downloads.
/// Photos, videos, executables, hidden items, and sensitive filenames are stripped before reaching the model.
pub fn collect_safe_user_context() -> String {
    let Some(home) = user_profile_dir() else {
        return "folders: unavailable".to_string();
    };
    let mut sections = Vec::new();
    for folder in ["Desktop", "Documents", "Downloads"] {
        let dir = home.join(folder);
        let Ok(read) = fs::read_dir(&dir) else {
            continue;
        };
        let mut names = Vec::new();
        for entry in read.flatten() {
            let path = entry.path();
            if !is_entry_safe_for_ai(&path) {
                continue;
            }
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                let marker = if path.is_dir() { "/" } else { "" };
                names.push(format!("{name}{marker}"));
            }
            if names.len() >= MAX_SCAN_PER_FOLDER {
                break;
            }
        }
        if !names.is_empty() {
            sections.push(format!("{folder}: [{}]", names.join(", ")));
        }
    }
    if sections.is_empty() {
        "safe_files: none visible".to_string()
    } else {
        format!("safe_files(media/secrets excluded): {}", sections.join("; "))
    }
}

pub fn resolve_setting_uri(target: &str) -> Option<(&'static str, &'static str)> {
    match target.trim().to_ascii_lowercase().as_str() {
        "wifi" | "wi-fi" | "network" => Some(("ms-settings:network-wifi", "Wi-Fi Settings")),
        "bluetooth" => Some(("ms-settings:bluetooth", "Bluetooth Settings")),
        "display" | "screen" => Some(("ms-settings:display", "Display Settings")),
        "sound" | "audio" | "volume" => Some(("ms-settings:sound", "Sound Settings")),
        "storage" | "disk" => Some(("ms-settings:storagesense", "Storage Settings")),
        "apps" | "installed apps" => Some(("ms-settings:appsfeatures", "Installed Apps")),
        "update" | "windows update" => Some(("ms-settings:windowsupdate", "Windows Update")),
        "power" | "battery" => Some(("ms-settings:powersleep", "Power & Sleep")),
        "personalization" | "theme" => Some(("ms-settings:personalization", "Personalization")),
        "privacy" | "security" => Some(("ms-settings:privacy", "Privacy & Security")),
        "startup" => Some(("ms-settings:startupapps", "Startup Apps")),
        "about" | "system" => Some(("ms-settings:about", "System About")),
        _ => None,
    }
}

pub fn validate_app_query(query: &str) -> Result<String, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err("empty app name".to_string());
    }
    let low = trimmed.to_ascii_lowercase();
    if BLOCKED_APPS
        .iter()
        .any(|b| low == *b || low == format!("{b}.exe") || low.starts_with(&format!("{b} ")))
    {
        return Err(format!("launching '{trimmed}' is blocked by security guardrails"));
    }
    Ok(trimmed.to_string())
}

fn short_path_label(path: &Path) -> String {
    let s = path.display().to_string();
    if let Some(home) = user_profile_dir() {
        let h = home.display().to_string();
        if let Some(rest) = s.strip_prefix(&h) {
            return rest.trim_start_matches('\\').to_string();
        }
    }
    s
}

/// Parses an optional `ACTION: {...}` line out of Qwen3's reply, validates it against hard
/// privacy/system guardrails, and returns `(clean_chat_text, validation_result)`.
pub fn extract_proposal(raw_reply: &str) -> (String, Result<Option<PendingProposal>, String>) {
    let Some(idx) = raw_reply.find("ACTION:") else {
        return (raw_reply.trim().to_string(), Ok(None));
    };
    let clean = raw_reply[..idx].trim().to_string();
    let tail = raw_reply[idx + 7..].trim();
    let Some(json_str) = extract_first_json_object(tail) else {
        return (clean, Err("malformed ACTION payload".to_string()));
    };
    let val: serde_json::Value = match serde_json::from_str(json_str) {
        Ok(v) => v,
        Err(e) => return (clean, Err(format!("invalid ACTION JSON: {e}"))),
    };
    match validate_action_json(&val) {
        Ok(proposal) => (clean, Ok(Some(proposal))),
        Err(reason) => (clean, Err(reason)),
    }
}

fn extract_first_json_object(s: &str) -> Option<&str> {
    let start = s.find('{')?;
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escape = false;
    for (offset, ch) in s[start..].char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if ch == '\\' && in_str {
            escape = true;
            continue;
        }
        if ch == '"' {
            in_str = !in_str;
            continue;
        }
        if !in_str {
            if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(&s[start..start + offset + 1]);
                }
            }
        }
    }
    None
}

fn validate_action_json(val: &serde_json::Value) -> Result<PendingProposal, String> {
    let kind = val["kind"]
        .as_str()
        .ok_or_else(|| "missing action kind".to_string())?;
    match kind {
        "open_setting" => {
            let target = val["target"]
                .as_str()
                .ok_or_else(|| "missing setting target".to_string())?;
            let (uri, label) = resolve_setting_uri(target)
                .ok_or_else(|| format!("settings target '{target}' is not allowlisted"))?;
            Ok(PendingProposal {
                action: BotAction::OpenSetting {
                    uri: uri.to_string(),
                    label: label.to_string(),
                },
                summary: format!("Open {label}"),
            })
        }
        "launch_app" => {
            let query = validate_app_query(val["query"].as_str().unwrap_or(""))?;
            Ok(PendingProposal {
                summary: format!("Launch app {query}"),
                action: BotAction::LaunchApp { query },
            })
        }
        "open_folder" => {
            let raw = val["path"].as_str().unwrap_or("");
            let path = validate_safe_user_path(raw, false)?;
            let label = short_path_label(&path);
            Ok(PendingProposal {
                action: BotAction::OpenFolder { path },
                summary: format!("Open folder {label}"),
            })
        }
        "create_folder" => {
            let raw = val["path"].as_str().unwrap_or("");
            let path = validate_safe_user_path(raw, true)?;
            let label = short_path_label(&path);
            Ok(PendingProposal {
                action: BotAction::CreateFolder { path },
                summary: format!("Create folder {label}"),
            })
        }
        "create_text_file" => {
            let raw = val["path"].as_str().unwrap_or("");
            let path = validate_safe_user_path(raw, true)?;
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            if !ALLOWED_TEXT_WRITE_EXTS.contains(&ext.as_str()) {
                return Err(format!("file type '.{ext}' is not allowed for text creation"));
            }
            let content = val["content"].as_str().unwrap_or("").to_string();
            if content.len() > MAX_TEXT_FILE_BYTES {
                return Err("text content exceeds 32 KiB limit".to_string());
            }
            let label = short_path_label(&path);
            Ok(PendingProposal {
                action: BotAction::CreateTextFile { path, content },
                summary: format!("Create file {label}"),
            })
        }
        "move" => {
            let src = validate_safe_user_path(val["src"].as_str().unwrap_or(""), true)?;
            let dst = validate_safe_user_path(val["dst"].as_str().unwrap_or(""), true)?;
            let summary = format!("Move {} -> {}", short_path_label(&src), short_path_label(&dst));
            Ok(PendingProposal {
                action: BotAction::MoveFile { src, dst },
                summary,
            })
        }
        "copy" => {
            let src = validate_safe_user_path(val["src"].as_str().unwrap_or(""), false)?;
            let dst = validate_safe_user_path(val["dst"].as_str().unwrap_or(""), true)?;
            let summary = format!("Copy {} -> {}", short_path_label(&src), short_path_label(&dst));
            Ok(PendingProposal {
                action: BotAction::CopyFile { src, dst },
                summary,
            })
        }
        "recycle" => {
            let path = validate_safe_user_path(val["path"].as_str().unwrap_or(""), true)?;
            let label = short_path_label(&path);
            Ok(PendingProposal {
                action: BotAction::RecycleFile { path },
                summary: format!("Recycle {label} (recoverable)"),
            })
        }
        "optimize_temp" => Ok(PendingProposal {
            action: BotAction::OptimizeTemp,
            summary: "Clean stale temp files (>24h)".to_string(),
        }),
        "disable_startup" => {
            let name = val["name"].as_str().unwrap_or("").trim().to_string();
            if name.is_empty() {
                return Err("missing startup app name".to_string());
            }
            Ok(PendingProposal {
                summary: format!("Disable startup: {name}"),
                action: BotAction::DisableStartup { name },
            })
        }
        "toggle_theme" => Ok(PendingProposal {
            action: BotAction::ToggleTheme,
            summary: "Toggle Dark / Light theme".to_string(),
        }),
        "open_panel" => {
            let panel = val["panel"].as_str().unwrap_or("").trim().to_ascii_lowercase();
            let label = match panel.as_str() {
                "taskmgr" => "System Intelligence Center",
                "explorer" => "This PC Explorer",
                "weather" => "Weather",
                "settings" => "System Tray & Settings",
                _ => return Err(format!("unknown panel '{panel}'")),
            };
            Ok(PendingProposal {
                action: BotAction::OpenPanel { panel },
                summary: format!("Open {label}"),
            })
        }
        other => Err(format!("unsupported action '{other}'")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_photos_videos_system_appdata_and_secrets() {
        assert!(validate_safe_user_path(r"C:\Windows\System32\cmd.exe", true).is_err());
        assert!(validate_safe_user_path(r"C:\Program Files\App\data.txt", true).is_err());
        assert!(validate_safe_user_path(r"Desktop\vacation.jpg", false).is_err());
        assert!(validate_safe_user_path(r"Downloads\clip.mp4", false).is_err());
        assert!(validate_safe_user_path(r"Documents\Videos\demo.txt", false).is_err());
        assert!(validate_safe_user_path(r"C:\Users\Test\Pictures\family.txt", false).is_err());
        assert!(validate_safe_user_path(r"C:\Users\Test\AppData\Local\Google\notes.txt", false).is_err());
        assert!(validate_safe_user_path(r"Desktop\passwords.txt", false).is_err());
        assert!(validate_safe_user_path(r"Desktop\id_rsa.pem", false).is_err());
        assert!(validate_safe_user_path(r"Desktop\..\..\Windows\win.ini", false).is_err());
        assert!(validate_safe_user_path(r"Desktop\helper.ps1", true).is_err());
    }

    #[test]
    fn allows_safe_desktop_and_documents_text_and_folders() {
        let dir = validate_safe_user_path(r"Desktop\StudyNotes", true).expect("safe folder allowed");
        assert!(dir.ends_with(r"Desktop\StudyNotes"));
        let note = validate_safe_user_path(r"Documents\todo.md", true).expect("safe markdown allowed");
        assert!(note.ends_with(r"Documents\todo.md"));
        assert!(!is_entry_safe_for_ai(Path::new(r"C:\Users\X\Desktop\photo.png")));
        assert!(!is_entry_safe_for_ai(Path::new(r"C:\Users\X\Desktop\movie.mkv")));
        assert!(is_entry_safe_for_ai(Path::new(r"C:\Users\X\Desktop\notes.txt")));
    }

    #[test]
    fn blocks_dangerous_shells_and_unknown_settings() {
        assert!(validate_app_query("powershell").is_err());
        assert!(validate_app_query("cmd.exe").is_err());
        assert!(validate_app_query("regedit").is_err());
        assert!(validate_app_query("Notepad").is_ok());
        assert!(resolve_setting_uri("wifi").is_some());
        assert!(resolve_setting_uri("file:///c:/windows").is_none());
    }

    #[test]
    fn extracts_valid_action_and_rejects_photo_recycle() {
        let (clean, res) = extract_proposal(
            "I can create that folder for you.\nACTION: {\"kind\":\"create_folder\",\"path\":\"Desktop\\\\Notes\"}",
        );
        assert_eq!(clean, "I can create that folder for you.");
        let prop = res.expect("valid").expect("some proposal");
        assert!(prop.summary.contains("Notes"));

        let (_, blocked) =
            extract_proposal("Sure.\nACTION: {\"kind\":\"recycle\",\"path\":\"Desktop\\\\selfie.jpg\"}");
        assert!(blocked.is_err());
    }
}
