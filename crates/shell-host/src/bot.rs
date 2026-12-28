//! Guarded Windows Help Bot engine for Qwen3-1.7B.
//!
//! Security & privacy invariants (enforced strictly in Rust, never trusted to the LLM):
//! - **Zero raw shell execution**: no `cmd`, `powershell`, `pwsh`, `regedit`, `netsh`, or scripts.
//! - **Zero OS system / executable writes**: `Windows`, `Program Files`, `ProgramData`,
//!   `AppData`, `Recovery`, `$Recycle.Bin`, and executable/script extensions are write-blocked.
//! - **Zero secret/credential access**: `.ssh`, `.gnupg`, `.aws`, wallets, keys, tokens,
//!   `ntuser.dat`, and `.env`/password filenames remain locked for both reads and writes.
//! - **Full productive access (zero confirmation prompts)**: locating apps & files (including
//!   Steam), opening folders/files/pictures in default viewers, reading text & `.docx` files,
//!   writing/appending text files, and creating/modifying Word `.docx` documents execute directly.
//! - **Reversible guardrails**: `RecycleFile` and `DisableStartup` retain a 1-click confirmation.

#![forbid(unsafe_code)]

use std::fs;
use std::path::{Component, Path, PathBuf};

const MAX_TEXT_FILE_BYTES: usize = 64 * 1024;
const MAX_SCAN_PER_FOLDER: usize = 10;

const BLOCKED_WRITE_DIR_SEGMENTS: &[&str] = &[
    // OS / system directories (writes always blocked)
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
];

const BLOCKED_SECRET_DIR_SEGMENTS: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".kube",
    ".azure",
    "credentials",
    "vault",
    "keychain",
    "wallets",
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

const IMAGE_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "bmp", "gif", "heic", "heif", "ico", "tif", "tiff",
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
    OpenSetting {
        uri: String,
        label: String,
    },
    LaunchApp {
        query: String,
    },
    LocateApp {
        query: String,
    },
    OpenFolder {
        path: PathBuf,
    },
    OpenFile {
        path: PathBuf,
    },
    ReadFile {
        path: PathBuf,
    },
    CreateFolder {
        path: PathBuf,
    },
    CreateTextFile {
        path: PathBuf,
        content: String,
        append: bool,
    },
    WriteDocx {
        path: PathBuf,
        content: String,
        append: bool,
    },
    MoveFile {
        src: PathBuf,
        dst: PathBuf,
    },
    CopyFile {
        src: PathBuf,
        dst: PathBuf,
    },
    RecycleFile {
        path: PathBuf,
    },
    OptimizeTemp,
    DisableStartup {
        name: String,
    },
    ToggleTheme,
    OpenPanel {
        panel: String,
    },
}

/// Returns `true` for productive actions that execute directly without a confirmation prompt.
/// Destructive/state-disabling actions (`RecycleFile`, `DisableStartup`) retain a 1-click guard.
pub fn should_auto_execute(action: &BotAction) -> bool {
    !matches!(
        action,
        BotAction::RecycleFile { .. } | BotAction::DisableStartup { .. }
    )
}

pub fn is_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| IMAGE_EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Read-only search for installed app/game folders (e.g. Steam) and user files (docs, `.docx`,
/// pictures, text files) across user directories, `Program Files`, and local drives.
/// Never surfaces secret/credential stores.
pub fn locate_app_dirs(query: &str) -> Vec<PathBuf> {
    let q = query.trim().trim_matches('"').to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut candidates = Vec::new();

    if q.contains("steam") {
        for p in [
            r"C:\Program Files (x86)\Steam",
            r"C:\Program Files\Steam",
            r"D:\Steam",
            r"D:\SteamLibrary",
            r"E:\Steam",
            r"E:\SteamLibrary",
        ] {
            let path = PathBuf::from(p);
            if path.is_dir() && !candidates.contains(&path) {
                candidates.push(path);
            }
        }
    }

    let mut roots: Vec<PathBuf> = vec![
        PathBuf::from(r"C:\Program Files (x86)"),
        PathBuf::from(r"C:\Program Files"),
    ];
    for letter in ['C', 'D', 'E', 'F', 'G'] {
        let drive = PathBuf::from(format!(r"{letter}:\"));
        if drive.is_dir() {
            roots.push(drive.clone());
            let sl = drive.join("SteamLibrary").join("steamapps").join("common");
            if sl.is_dir() {
                roots.push(sl);
            }
        }
    }
    let mut user_roots = Vec::new();
    if let Some(home) = user_profile_dir() {
        for sub in ["Desktop", "Documents", "Downloads", "Pictures", "Videos", "Music"] {
            let d = home.join(sub);
            if d.is_dir() {
                user_roots.push(d.clone());
                roots.push(d);
            }
        }
    }

    let push_if_match = |path: PathBuf, out: &mut Vec<PathBuf>| -> bool {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        if is_sensitive_filename(name) || is_secret_segment(name) || is_secret_ext(&path) {
            return false;
        }
        if name.to_ascii_lowercase().contains(&q) && !out.contains(&path) {
            out.push(path);
        }
        out.len() >= 6
    };

    for root in roots {
        let Ok(read) = fs::read_dir(&root) else {
            continue;
        };
        for entry in read.flatten() {
            if push_if_match(entry.path(), &mut candidates) {
                return candidates;
            }
        }
    }

    // One level deeper inside user folders for files like Documents\Work\report.docx.
    for root in user_roots {
        let Ok(read) = fs::read_dir(&root) else {
            continue;
        };
        for entry in read.flatten() {
            let sub = entry.path();
            if !sub.is_dir() {
                continue;
            }
            if let Some(name) = sub.file_name().and_then(|n| n.to_str())
                && is_secret_segment(name)
            {
                continue;
            }
            let Ok(inner) = fs::read_dir(&sub) else {
                continue;
            };
            for child in inner.flatten() {
                if push_if_match(child.path(), &mut candidates) {
                    return candidates;
                }
            }
        }
    }
    candidates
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
    let trimmed = raw.trim().trim_matches('"').trim_end_matches([',', '.', ';']);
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
            ("pictures\\", "Pictures"),
            ("videos\\", "Videos"),
            ("music\\", "Music"),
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
            ("pictures", "Pictures"),
            ("videos", "Videos"),
            ("music", "Music"),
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
        return Err(
            "use Desktop\\..., Documents\\..., Downloads\\..., Pictures\\..., or a full path".to_string(),
        );
    }
    Ok(path)
}

fn is_secret_segment(seg: &str) -> bool {
    let low = seg.trim().to_ascii_lowercase();
    BLOCKED_SECRET_DIR_SEGMENTS.iter().any(|b| low == *b)
}

fn is_write_blocked_segment(seg: &str) -> bool {
    let low = seg.trim().to_ascii_lowercase();
    BLOCKED_WRITE_DIR_SEGMENTS.iter().any(|b| low == *b)
}

fn is_sensitive_filename(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    BLOCKED_NAME_KEYWORDS.iter().any(|kw| low.contains(kw))
}

fn is_secret_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| SECRET_EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

fn is_exec_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXEC_EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Validates a path against hard security boundaries.
/// - For **reads/opens** (`for_write == false`): allows user folders, pictures, videos, `.docx`,
///   Steam, `Program Files`, and local drives; still blocks secrets, `..` traversal, and UNC.
/// - For **writes** (`for_write == true`): restricts to `USERPROFILE` (excluding `AppData`) or
///   non-system drives (`D:`–`Z:`), and blocks Windows/Program Files/executables/secrets.
pub fn validate_safe_user_path(raw: &str, for_write: bool) -> Result<PathBuf, String> {
    let path = expand_user_path(raw)?;
    let lower_full = path.to_string_lossy().to_ascii_lowercase();

    for comp in path.components() {
        match comp {
            Component::ParentDir => return Err("parent path traversal ('..') is blocked".to_string()),
            Component::Normal(os) => {
                let s = os.to_string_lossy();
                if is_secret_segment(&s) {
                    return Err(format!("credential folder '{s}' is locked"));
                }
                if for_write && is_write_blocked_segment(&s) {
                    return Err(format!("modifying protected folder '{s}' is blocked"));
                }
            }
            _ => {}
        }
    }

    // Even for reads, lock Windows registry hives / System32\config.
    if lower_full.contains(r"\windows\system32\config") || lower_full.contains(r"\windows\syswow64\config") {
        return Err("Windows credential hive path is locked".to_string());
    }

    if let Some(name) = path.file_name().and_then(|n| n.to_str())
        && is_sensitive_filename(name)
    {
        return Err(format!("sensitive filename '{name}' is locked"));
    }

    if is_secret_ext(&path) {
        return Err("credential/key files are locked by security guardrails".to_string());
    }
    if for_write && is_exec_ext(&path) {
        return Err("modifying executable or script files is blocked".to_string());
    }

    if for_write {
        let in_home = user_profile_dir().is_some_and(|h| {
            let h_low = h.to_string_lossy().to_ascii_lowercase();
            lower_full.starts_with(&h_low)
        });
        let drive_ok = {
            let bytes = lower_full.as_bytes();
            bytes.len() > 3 && bytes[1] == b':' && bytes[0] >= b'd' && bytes[0] <= b'z'
        };
        if !in_home && !drive_ok {
            return Err("writes allowed only inside your user folders or non-system drives".to_string());
        }
        if path.parent().is_none() || path.file_name().is_none() {
            return Err("cannot write directly to a drive root".to_string());
        }
    }

    Ok(path)
}

/// Checks whether a directory entry is safe to list in read-only Qwen3 context.
pub fn is_entry_safe_for_ai(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    !(name.starts_with('.') || is_secret_segment(name) || is_sensitive_filename(name) || is_secret_ext(path))
}

/// Collects read-only top-level listings from Desktop, Documents, Downloads, and Pictures.
/// Secret stores and sensitive filenames are stripped before reaching the model.
pub fn collect_safe_user_context() -> String {
    let Some(home) = user_profile_dir() else {
        return "folders: unavailable".to_string();
    };
    let mut sections = Vec::new();
    for folder in ["Desktop", "Documents", "Downloads", "Pictures"] {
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
        "user_files: none visible".to_string()
    } else {
        format!("user_files(secrets excluded): {}", sections.join("; "))
    }
}

/// Reads a text file (up to 64 KiB) or Word `.docx` document safely.
pub fn read_text_or_docx(path: &Path) -> Result<String, String> {
    let validated = validate_safe_user_path(&path.display().to_string(), false)?;
    if validated
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("docx"))
    {
        return crate::docx::read_docx_text(&validated);
    }
    let meta = fs::metadata(&validated).map_err(|e| format!("cannot read '{}': {e}", validated.display()))?;
    if meta.is_dir() {
        let mut items = Vec::new();
        if let Ok(rd) = fs::read_dir(&validated) {
            for e in rd.flatten().take(24) {
                if is_entry_safe_for_ai(&e.path())
                    && let Some(name) = e.file_name().to_str()
                {
                    items.push(name.to_string());
                }
            }
        }
        return Ok(format!(
            "Folder '{}' ({} shown): {}",
            validated.display(),
            items.len(),
            items.join(", ")
        ));
    }
    if meta.len() > MAX_TEXT_FILE_BYTES as u64 {
        let raw = fs::read(&validated).map_err(|e| e.to_string())?;
        let slice = &raw[..MAX_TEXT_FILE_BYTES.min(raw.len())];
        return Ok(format!(
            "{}\n…(truncated at 64 KiB)",
            String::from_utf8_lossy(slice)
        ));
    }
    let bytes = fs::read(&validated).map_err(|e| format!("read failed: {e}"))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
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

fn looks_like_path(raw: &str) -> bool {
    let low = raw.trim().trim_matches('"').to_ascii_lowercase();
    let bytes = low.as_bytes();
    (bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/'))
        || low.starts_with("desktop\\")
        || low.starts_with("documents\\")
        || low.starts_with("downloads\\")
        || low.starts_with("pictures\\")
        || low.starts_with("videos\\")
        || low.starts_with("music\\")
        || low.starts_with("desktop/")
        || low.starts_with("documents/")
        || low.starts_with("downloads/")
        || low.starts_with("pictures/")
        || low.starts_with("~/")
        || low.starts_with("~\\")
        || low.starts_with(r"\\")
}

fn strip_quotes(s: &str) -> &str {
    s.trim().trim_matches('"').trim_matches('\'')
}

fn split_write_target_and_text(body: &str) -> Option<(String, String)> {
    // Pattern A: "<text>" to <path>  OR  <text> to <path>
    if let Some(idx) = body.to_ascii_lowercase().rfind(" to ") {
        let text = strip_quotes(&body[..idx]).to_string();
        let target = strip_quotes(&body[idx + 4..]).to_string();
        if !text.is_empty() && !target.is_empty() {
            return Some((target, text));
        }
    }
    // Pattern B: <path> with <text>  OR  <path> add <text>  OR  <path>: <text>
    for sep in [" with ", " add ", ": "] {
        if let Some(idx) = body.to_ascii_lowercase().find(sep) {
            let target = strip_quotes(&body[..idx]).to_string();
            let text = strip_quotes(&body[idx + sep.len()..]).to_string();
            if !text.is_empty() && !target.is_empty() {
                return Some((target, text));
            }
        }
    }
    None
}

/// Deterministic Rust intent router for unambiguous direct Windows/file/Word/picture commands.
/// Runs **immediately** when the user sends a message so Qwen3-1.7B never fails by omitting
/// `ACTION: {...}` JSON formatting.
/// Returns:
/// - `None`: general chat/question (forward to Qwen3-1.7B)
/// - `Some(Ok(action))`: safe action ready to execute immediately
/// - `Some(Err(reason))`: blocked directly by security guardrails
pub fn detect_direct_intent(user_msg: &str) -> Option<Result<BotAction, String>> {
    let trimmed = user_msg.trim();
    let low = trimmed.to_ascii_lowercase();
    if trimmed.is_empty() || low.starts_with("what ") || low.starts_with("why ") || low.starts_with("how ") {
        return None;
    }

    // Hard-block raw shells / dangerous admin tools if explicitly invoked.
    for verb in ["open ", "run ", "launch ", "start "] {
        if let Some(rest) = low.strip_prefix(verb) {
            let first = rest.split_whitespace().next().unwrap_or("");
            if BLOCKED_APPS
                .iter()
                .any(|b| first == *b || first == format!("{b}.exe"))
            {
                return Some(Err(format!(
                    "launching '{first}' is blocked by security guardrails"
                )));
            }
        }
    }

    // Settings shortcuts ("open wifi settings", "open bluetooth")
    if let Some(rest) = low.strip_prefix("open ").or_else(|| low.strip_prefix("show ")) {
        let cleaned = rest.replace("settings", "").trim().to_string();
        if (rest.contains("setting") || matches!(cleaned.as_str(), "wifi" | "wi-fi" | "bluetooth"))
            && let Some((uri, label)) = resolve_setting_uri(&cleaned)
        {
            return Some(Ok(BotAction::OpenSetting {
                uri: uri.to_string(),
                label: label.to_string(),
            }));
        }
    }

    // Steam quick locate ("locate steam", "find steam files", "open steam folder", "go to steam")
    if (low.contains("steam")
        && (low.contains("locate")
            || low.contains("find")
            || low.contains("open")
            || low.contains("go to")
            || low.contains("where")))
        && !looks_like_path(trimmed)
    {
        return Some(Ok(BotAction::LocateApp {
            query: "steam".to_string(),
        }));
    }

    // Create folder: "create folder Desktop\Notes" / "make folder ..."
    for prefix in ["create folder ", "make folder ", "new folder "] {
        if low.starts_with(prefix) {
            let raw = &trimmed[prefix.len()..];
            return Some(validate_safe_user_path(raw, true).map(|path| BotAction::CreateFolder { path }));
        }
    }

    // Append / modify Word or text file: "append X to path", "modify path add X"
    for prefix in ["append ", "modify ", "edit ", "update "] {
        if low.starts_with(prefix) {
            let body = &trimmed[prefix.len()..];
            if let Some((target_raw, content)) = split_write_target_and_text(body)
                && (target_raw.to_ascii_lowercase().contains(".docx")
                    || looks_like_path(&target_raw)
                    || target_raw.contains('.'))
            {
                let res = validate_safe_user_path(&target_raw, true).and_then(|path| {
                    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("docx"))
                        || low.contains("word")
                    {
                        Ok(BotAction::WriteDocx {
                            path,
                            content,
                            append: true,
                        })
                    } else {
                        let ext = path
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(str::to_ascii_lowercase)
                            .unwrap_or_default();
                        if !ALLOWED_TEXT_WRITE_EXTS.contains(&ext.as_str()) {
                            return Err(format!("file type '.{ext}' is not writable as text"));
                        }
                        Ok(BotAction::CreateTextFile {
                            path,
                            content,
                            append: true,
                        })
                    }
                });
                return Some(res);
            }
        }
    }

    // Write / create Word document or text file
    for prefix in [
        "create word document ",
        "create word doc ",
        "create word ",
        "make word doc ",
        "write word doc ",
        "create text file ",
        "create file ",
        "write file ",
        "write ",
    ] {
        if low.starts_with(prefix) {
            let body = &trimmed[prefix.len()..];
            let force_word = prefix.contains("word");
            if let Some((target_raw, content)) = split_write_target_and_text(body)
                && (force_word
                    || target_raw.to_ascii_lowercase().contains(".docx")
                    || looks_like_path(&target_raw)
                    || target_raw.contains('.'))
            {
                let res = validate_safe_user_path(&target_raw, true).and_then(|path| {
                    if force_word || path.extension().is_some_and(|e| e.eq_ignore_ascii_case("docx")) {
                        let docx_path = if path.extension().is_some() {
                            path
                        } else {
                            path.with_extension("docx")
                        };
                        Ok(BotAction::WriteDocx {
                            path: docx_path,
                            content,
                            append: false,
                        })
                    } else {
                        let ext = path
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(str::to_ascii_lowercase)
                            .unwrap_or_default();
                        if !ALLOWED_TEXT_WRITE_EXTS.contains(&ext.as_str()) {
                            return Err(format!("file type '.{ext}' is not writable as text"));
                        }
                        Ok(BotAction::CreateTextFile {
                            path,
                            content,
                            append: false,
                        })
                    }
                });
                return Some(res);
            }
        }
    }

    // Read file / Word document
    for prefix in ["read file ", "read doc ", "read ", "show text of "] {
        if low.starts_with(prefix) {
            let raw = strip_quotes(&trimmed[prefix.len()..]);
            if looks_like_path(raw) || raw.contains('.') {
                let res = if looks_like_path(raw) {
                    validate_safe_user_path(raw, false).map(|path| BotAction::ReadFile { path })
                } else {
                    match locate_app_dirs(raw).into_iter().next() {
                        Some(path) => validate_safe_user_path(&path.display().to_string(), false)
                            .map(|p| BotAction::ReadFile { path: p }),
                        None => Err(format!("could not find '{raw}'")),
                    }
                };
                return Some(res);
            }
        }
    }

    // Open / view / go to folder, file, picture, or Word doc
    for prefix in [
        "open file ",
        "open folder ",
        "view picture ",
        "view image ",
        "view ",
        "go to ",
        "open ",
        "locate ",
        "find ",
    ] {
        if low.starts_with(prefix) {
            let raw = strip_quotes(&trimmed[prefix.len()..]);
            let raw_low = raw.to_ascii_lowercase();
            let folder_shortcut = raw_low
                .strip_prefix("my ")
                .unwrap_or(&raw_low)
                .trim_end_matches(" folder")
                .trim();
            if matches!(
                folder_shortcut,
                "desktop" | "documents" | "downloads" | "pictures" | "videos" | "music"
            ) {
                return Some(
                    validate_safe_user_path(folder_shortcut, false)
                        .map(|path| BotAction::OpenFolder { path }),
                );
            }
            if looks_like_path(raw) {
                return Some(validate_safe_user_path(raw, false).map(|path| {
                    if path.is_dir() {
                        BotAction::OpenFolder { path }
                    } else {
                        BotAction::OpenFile { path }
                    }
                }));
            }
            if prefix == "locate " || prefix == "find " || raw.contains('.') {
                return Some(validate_app_query(raw).map(|query| BotAction::LocateApp { query }));
            }
        }
    }

    None
}

/// Parses an optional `ACTION: {...}` line out of Qwen3's reply, validates it against hard
/// security guardrails, and returns `(clean_chat_text, validation_result)`.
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
        "locate_app" | "find_file" => {
            let raw = val["query"]
                .as_str()
                .or_else(|| val["path"].as_str())
                .unwrap_or("");
            let query = validate_app_query(raw)?;
            Ok(PendingProposal {
                summary: format!("Locate {query}"),
                action: BotAction::LocateApp { query },
            })
        }
        "open_folder" => {
            let raw = val["path"].as_str().unwrap_or("");
            let low = raw.to_ascii_lowercase();
            if (low.contains("steam") || low.contains("steamlibrary")) && !low.contains("..") {
                return Ok(PendingProposal {
                    summary: format!("Locate {raw}"),
                    action: BotAction::LocateApp {
                        query: "steam".to_string(),
                    },
                });
            }
            let path = validate_safe_user_path(raw, false)?;
            let label = short_path_label(&path);
            Ok(PendingProposal {
                action: BotAction::OpenFolder { path },
                summary: format!("Open folder {label}"),
            })
        }
        "open_file" | "view_picture" => {
            let raw = val["path"].as_str().unwrap_or("");
            let path = validate_safe_user_path(raw, false)?;
            let label = short_path_label(&path);
            Ok(PendingProposal {
                action: BotAction::OpenFile { path },
                summary: format!("Open {label}"),
            })
        }
        "read_file" => {
            let raw = val["path"].as_str().unwrap_or("");
            let path = validate_safe_user_path(raw, false)?;
            let label = short_path_label(&path);
            Ok(PendingProposal {
                action: BotAction::ReadFile { path },
                summary: format!("Read {label}"),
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
                return Err("text content exceeds 64 KiB limit".to_string());
            }
            let append = val["append"].as_bool().unwrap_or(false);
            let label = short_path_label(&path);
            Ok(PendingProposal {
                action: BotAction::CreateTextFile {
                    path,
                    content,
                    append,
                },
                summary: format!("{} file {label}", if append { "Append" } else { "Write" }),
            })
        }
        "write_docx" => {
            let raw = val["path"].as_str().unwrap_or("");
            let mut path = validate_safe_user_path(raw, true)?;
            if path.extension().is_none() {
                path.set_extension("docx");
            }
            let content = val["content"].as_str().unwrap_or("").to_string();
            if content.len() > MAX_TEXT_FILE_BYTES {
                return Err("Word document text exceeds 64 KiB limit".to_string());
            }
            let append = val["append"].as_bool().unwrap_or(false);
            let label = short_path_label(&path);
            Ok(PendingProposal {
                action: BotAction::WriteDocx {
                    path,
                    content,
                    append,
                },
                summary: format!("{} Word doc {label}", if append { "Modify" } else { "Create" }),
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
    fn blocks_secrets_system_writes_and_traversal_while_allowing_productive_reads() {
        // Hard blocks remain intact.
        assert!(validate_safe_user_path(r"C:\Windows\System32\cmd.exe", true).is_err());
        assert!(validate_safe_user_path(r"C:\Program Files\App\data.txt", true).is_err());
        assert!(validate_safe_user_path(r"C:\Users\Test\AppData\Local\Google\notes.txt", true).is_err());
        assert!(validate_safe_user_path(r"Desktop\passwords.txt", false).is_err());
        assert!(validate_safe_user_path(r"Desktop\id_rsa.pem", false).is_err());
        assert!(validate_safe_user_path(r"C:\Users\Test\.ssh\config", false).is_err());
        assert!(validate_safe_user_path(r"Desktop\..\..\Windows\win.ini", false).is_err());
        assert!(validate_safe_user_path(r"Desktop\helper.ps1", true).is_err());
        assert!(validate_safe_user_path(r"C:\Windows\System32\config\SAM", false).is_err());

        // Productive read/open (pictures, Steam, Program Files, Word docs) allowed.
        assert!(validate_safe_user_path(r"Desktop\vacation.jpg", false).is_ok());
        assert!(validate_safe_user_path(r"Pictures\sunset.png", false).is_ok());
        assert!(validate_safe_user_path(r"C:\Program Files (x86)\Steam", false).is_ok());
        assert!(validate_safe_user_path(r"Documents\report.docx", true).is_ok());
        assert!(is_image_path(Path::new("sunset.png")));
    }

    #[test]
    fn direct_intent_routes_steam_files_pictures_text_and_docx() {
        assert!(matches!(
            detect_direct_intent("locate my steam files"),
            Some(Ok(BotAction::LocateApp { ref query })) if query == "steam"
        ));
        assert!(matches!(
            detect_direct_intent("open Pictures"),
            Some(Ok(BotAction::OpenFolder { .. }))
        ));
        assert!(matches!(
            detect_direct_intent(r"open Desktop\sunset.png"),
            Some(Ok(BotAction::OpenFile { .. }))
        ));
        assert!(matches!(
            detect_direct_intent(r"read Documents\report.docx"),
            Some(Ok(BotAction::ReadFile { .. }))
        ));
        assert!(matches!(
            detect_direct_intent(r#"write "Hello World" to Desktop\report.docx"#),
            Some(Ok(BotAction::WriteDocx { append: false, .. }))
        ));
        assert!(matches!(
            detect_direct_intent(r#"append "Second line" to Desktop\report.docx"#),
            Some(Ok(BotAction::WriteDocx { append: true, .. }))
        ));
        assert!(matches!(detect_direct_intent("open powershell"), Some(Err(_))));
        assert!(detect_direct_intent("how are you today?").is_none());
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
    fn extracts_valid_action_and_blocks_secrets() {
        let (clean, res) = extract_proposal(
            "Creating Word doc.\nACTION: {\"kind\":\"write_docx\",\"path\":\"Desktop\\\\Notes.docx\",\"content\":\"Hello\"}",
        );
        assert_eq!(clean, "Creating Word doc.");
        let prop = res.expect("valid").expect("some proposal");
        assert!(should_auto_execute(&prop.action));
        assert!(matches!(prop.action, BotAction::WriteDocx { .. }));

        let (_, blocked) =
            extract_proposal("Sure.\nACTION: {\"kind\":\"read_file\",\"path\":\"Desktop\\\\passwords.txt\"}");
        assert!(blocked.is_err());

        let (_, loc) =
            extract_proposal("Locating Steam.\nACTION: {\"kind\":\"locate_app\",\"query\":\"Steam\"}");
        let loc_prop = loc.expect("valid").expect("locate proposal");
        assert!(should_auto_execute(&loc_prop.action));
        assert!(!should_auto_execute(&BotAction::RecycleFile {
            path: PathBuf::from(r"C:\Users\X\Desktop\old.txt"),
        }));
    }
}
