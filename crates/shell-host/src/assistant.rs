//! Isolated local AI explainer module (`ModuleId::Assistant`).
//!
//! Strict architectural separation:
//! - This module **never** watches the system and never owns telemetry polling.
//! - The independent Rust `TaskWatcher` detects anomalies deterministically and persists them
//!   to `AlertJournal`.
//! - This module runs strictly on demand over `127.0.0.1` loopback (`llama-server.exe` + verified
//!   `Qwen3-1.7B-Q4_K_M.gguf`) to translate an already-detected alert into a short plain-language
//!   explanation and safe recommended action.
//! - If the model or runtime is missing, unloaded, crashed, or unresponsive, Redemption 2.0 keeps
//!   watching, detecting, and journaling uninterrupted.

#![forbid(unsafe_code)]

#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use velvet_taskmgr::AlertEntry;

pub const DEFAULT_ASSISTANT_PORT: u16 = 18_421;
pub const IDLE_UNLOAD_SECS: u64 = 120;
pub const MODEL_FILE: &str = "Qwen3-1.7B-Q4_K_M.gguf";
pub const MODEL_EXPECTED_SHA256: &str = "d2387ca2dbfee2ffabce7120d3770dadca0b293052bc2f0e138fdc940d9bc7b5";
pub const MODEL_EXPECTED_BYTES: u64 = 1_282_439_264;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssistantPaths {
    pub ai_root: PathBuf,
    pub model_path: PathBuf,
    pub runtime_exe: PathBuf,
    pub manifest_path: PathBuf,
}

impl AssistantPaths {
    pub fn from_data_dir(data_dir: &Path) -> Self {
        let ai_root = data_dir.join("ai");
        Self {
            model_path: ai_root.join("models").join(MODEL_FILE),
            runtime_exe: ai_root.join("runtime").join("llama-server.exe"),
            manifest_path: ai_root.join("model-manifest.json"),
            ai_root,
        }
    }

    pub fn is_installed(&self) -> bool {
        let model_ok =
            std::fs::metadata(&self.model_path).is_ok_and(|m| m.is_file() && m.len() == MODEL_EXPECTED_BYTES);
        let runtime_ok = self.runtime_exe.is_file();
        model_ok && runtime_ok
    }

    pub fn summary(&self) -> String {
        let model_ok =
            std::fs::metadata(&self.model_path).is_ok_and(|m| m.is_file() && m.len() == MODEL_EXPECTED_BYTES);
        let runtime_ok = self.runtime_exe.is_file();
        match (model_ok, runtime_ok) {
            (true, true) => "AI ready (Qwen3-1.7B Q4_K_M · offline loopback)".to_string(),
            (false, true) => "AI model missing (watcher still active)".to_string(),
            (true, false) => "AI runtime missing (watcher still active)".to_string(),
            (false, false) => "AI not installed (watcher still active)".to_string(),
        }
    }
}

pub enum AssistantReply {
    Ready(String),
    Unavailable(String),
}

pub const MAX_CHAT_TURNS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatTurn {
    pub is_user: bool,
    pub text: String,
}

pub struct LocalAssistant {
    paths: AssistantPaths,
    port: u16,
    child: Option<Child>,
    pending_rx: Option<mpsc::Receiver<AssistantReply>>,
    last_used: Option<Instant>,
    pub chat_history: Vec<ChatTurn>,
    pub pending_action: Option<crate::bot::PendingProposal>,
    pub auto_execute_action: Option<crate::bot::PendingProposal>,
    pub last_explanation: Option<String>,
    pub busy: bool,
}

impl LocalAssistant {
    pub fn new(paths: AssistantPaths) -> Self {
        Self {
            paths,
            port: DEFAULT_ASSISTANT_PORT,
            child: None,
            pending_rx: None,
            last_used: None,
            chat_history: Vec::new(),
            pending_action: None,
            auto_execute_action: None,
            last_explanation: None,
            busy: false,
        }
    }

    pub fn clear_chat(&mut self) {
        self.chat_history.clear();
        self.pending_action = None;
        self.auto_execute_action = None;
    }

    fn push_turn(&mut self, is_user: bool, text: String) {
        self.chat_history.push(ChatTurn { is_user, text });
        if self.chat_history.len() > MAX_CHAT_TURNS {
            let overflow = self.chat_history.len() - MAX_CHAT_TURNS;
            self.chat_history.drain(..overflow);
        }
    }

    /// Returns whether verified model + runtime files are installed locally.
    pub fn is_ready(&self) -> bool {
        self.paths.is_installed()
    }

    /// Stops any managed `llama-server.exe` child cleanly without affecting the telemetry watcher.
    pub fn unload(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.pending_rx = None;
        self.pending_action = None;
        self.last_used = None;
        self.busy = false;
    }

    /// Unloads the local model server automatically when idle to keep RAM/VRAM near zero.
    pub fn maybe_unload_idle(&mut self) {
        if !self.busy
            && self.child.is_some()
            && self
                .last_used
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(IDLE_UNLOAD_SECS))
        {
            self.unload();
        }
    }

    /// Polls for completed asynchronous explanations without blocking the UI thread.
    pub fn poll_reply(&mut self) -> Option<String> {
        let Some(rx) = self.pending_rx.as_ref() else {
            self.maybe_unload_idle();
            return None;
        };
        match rx.try_recv() {
            Ok(AssistantReply::Ready(text)) => {
                self.pending_rx = None;
                self.busy = false;
                self.last_used = Some(Instant::now());
                let (clean_text, proposal_res) = crate::bot::extract_proposal(&text);
                let visible = if clean_text.is_empty() {
                    "Ready to run — please confirm below.".to_string()
                } else {
                    clean_text
                };
                self.push_turn(false, visible.clone());
                let msg = match proposal_res {
                    Ok(Some(prop)) => {
                        let sum = prop.summary.clone();
                        if crate::bot::should_auto_execute(&prop.action) {
                            self.pending_action = None;
                            self.auto_execute_action = Some(prop);
                            format!("Running: {sum}")
                        } else {
                            self.pending_action = Some(prop);
                            format!("Confirm: {sum}")
                        }
                    }
                    Ok(None) => {
                        let short: String = visible.chars().take(115).collect();
                        format!("AI: {short}")
                    }
                    Err(reason) => {
                        self.pending_action = None;
                        self.push_turn(false, format!("Blocked by guardrails: {reason}"));
                        format!("Blocked: {reason}")
                    }
                };
                self.last_explanation = Some(msg.clone());
                Some(msg)
            }
            Ok(AssistantReply::Unavailable(reason)) => {
                self.pending_rx = None;
                self.busy = false;
                let msg = format!("AI off: {reason}");
                self.push_turn(false, msg.clone());
                self.last_explanation = Some(msg.clone());
                Some(msg)
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending_rx = None;
                self.busy = false;
                Some("AI worker stopped (watcher unaffected)".to_string())
            }
            Err(mpsc::TryRecvError::Empty) => None,
        }
    }

    /// Asynchronously asks the local loopback model to explain an already-detected alert.
    #[cfg(windows)]
    pub fn request_explain(&mut self, alert: AlertEntry) -> Result<(), String> {
        if self.busy {
            return Err("AI already analyzing".to_string());
        }
        if !self.paths.is_installed() {
            return Err("Model/runtime not found (watcher still active)".to_string());
        }
        self.push_turn(
            true,
            format!("Explain alert: {} ({})", alert.process_name, alert.badge),
        );
        self.ensure_server_started()?;

        let port = self.port;
        let (tx, rx) = mpsc::channel();
        self.pending_rx = Some(rx);
        self.last_used = Some(Instant::now());
        self.busy = true;
        self.last_explanation = Some("AI: analyzing alert locally...".to_string());

        let _ = std::thread::Builder::new()
            .name("redemption-assistant".to_string())
            .spawn(move || {
                let res = wait_and_query_loopback(port, &alert);
                let reply = match res {
                    Ok(text) => AssistantReply::Ready(text),
                    Err(err) => AssistantReply::Unavailable(err),
                };
                let _ = tx.send(reply);
            });
        Ok(())
    }

    /// Sends a live multi-turn chat message to the isolated local Qwen3 loopback server.
    #[cfg(windows)]
    pub fn request_chat(&mut self, user_msg: String, system_context: String) -> Result<(), String> {
        let trimmed = user_msg.trim().to_string();
        if trimmed.is_empty() {
            return Err("empty message".to_string());
        }
        if self.busy {
            return Err("AI already replying".to_string());
        }
        if !self.paths.is_installed() {
            let err = "Model/runtime not found (watcher still active)".to_string();
            self.push_turn(false, err.clone());
            return Err(err);
        }
        self.push_turn(true, trimmed);
        self.ensure_server_started()?;

        let history_slice: Vec<ChatTurn> = self
            .chat_history
            .iter()
            .rev()
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let port = self.port;
        let (tx, rx) = mpsc::channel();
        self.pending_rx = Some(rx);
        self.last_used = Some(Instant::now());
        self.busy = true;

        let _ = std::thread::Builder::new()
            .name("redemption-assistant".to_string())
            .spawn(move || {
                let res = wait_and_chat_loopback(port, &history_slice, &system_context);
                let reply = match res {
                    Ok(text) => AssistantReply::Ready(text),
                    Err(err) => AssistantReply::Unavailable(err),
                };
                let _ = tx.send(reply);
            });
        Ok(())
    }

    #[cfg(not(windows))]
    pub fn request_chat(&mut self, _user_msg: String, _system_context: String) -> Result<(), String> {
        Err("Local loopback assistant requires Windows".to_string())
    }

    #[cfg(not(windows))]
    pub fn request_explain(&mut self, _alert: AlertEntry) -> Result<(), String> {
        Err("Local loopback assistant requires Windows".to_string())
    }

    #[cfg(windows)]
    fn ensure_server_started(&mut self) -> Result<(), String> {
        if let Some(child) = self.child.as_mut() {
            if matches!(child.try_wait(), Ok(None)) {
                return Ok(());
            }
            self.child = None;
        }
        let mut cmd = Command::new(&self.paths.runtime_exe);
        cmd.arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(self.port.to_string())
            .arg("--model")
            .arg(&self.paths.model_path)
            .arg("--ctx-size")
            .arg("2048")
            .arg("--n-gpu-layers")
            .arg("99")
            .arg("--no-webui")
            .arg("--log-disable")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        let child = cmd
            .spawn()
            .map_err(|e| format!("failed to launch llama-server: {e}"))?;
        self.child = Some(child);
        Ok(())
    }
}

impl Drop for LocalAssistant {
    fn drop(&mut self) {
        self.unload();
    }
}

#[cfg(windows)]
fn wait_for_health(port: u16) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if velvet_platform::http_get_loopback(port, "/health", 4096).is_ok() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err("server startup timed out".to_string());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(windows)]
fn wait_and_query_loopback(port: u16, alert: &AlertEntry) -> Result<String, String> {
    wait_for_health(port)?;

    let prompt = format!(
        "Alert detected by Rust watcher:\nProcess: {}\nSeverity: {}\nTag: {}\nReason: {}\n\nReply in 1-2 short plain sentences explaining what likely happened and 1 safe action. /no_think",
        alert.process_name, alert.severity, alert.badge, alert.reason
    );
    let payload = serde_json::json!({
        "model": "qwen3-1.7b",
        "messages": [
            {
                "role": "system",
                "content": "You are Redemption 2.0's local system assistant. You do not watch the system; Rust telemetry already detected the alert. Never advise killing critical OS processes (csrss, lsass, winlogon, services, dwm)."
            },
            { "role": "user", "content": prompt }
        ],
        "temperature": 0.2,
        "max_tokens": 120,
        "chat_template_kwargs": { "enable_thinking": false }
    });
    let body = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    let resp_bytes = velvet_platform::http_post_loopback(port, "/v1/chat/completions", &body, 64 * 1024)
        .map_err(|e| e.to_string())?;
    parse_chat_completion_text(&resp_bytes)
}

#[cfg(windows)]
fn wait_and_chat_loopback(port: u16, history: &[ChatTurn], system_context: &str) -> Result<String, String> {
    wait_for_health(port)?;

    let mut messages = Vec::with_capacity(history.len() + 1);
    messages.push(serde_json::json!({
        "role": "system",
        "content": format!(
            "You are Redemption 2.0's local Qwen3 Windows Help Bot running offline on loopback. Reply in 1-2 short plain sentences (no markdown). You are a text-only model: you can open pictures in the Windows viewer via open_file, read/write text files, and create/read/modify Word .docx files. HARD RULES: never access secrets/credentials/keys/.env, never launch raw shells (cmd/powershell/regedit), never write into Windows/Program Files/AppData or executable files, and never advise killing critical OS processes (csrss, lsass, winlogon, services, dwm). Safe actions run immediately with no prompt. When the user asks to open, locate, read, write, or modify something, append one line `ACTION: {{...}}` with one of these JSON kinds: locate_app (query), open_file (path), open_folder (path), read_file (path), write_docx (path, content, append), create_text_file (path, content, append), create_folder (path), open_setting (target: wifi/bluetooth/display/sound/storage/apps/update/power/personalization/privacy/startup/about), launch_app (query), move (src, dst), copy (src, dst), recycle (path), optimize_temp, disable_startup (name), toggle_theme, open_panel (panel: taskmgr/explorer/weather/settings). Safe write paths use Desktop\\..., Documents\\..., Downloads\\..., or non-system drives. Current read-only snapshot: {system_context}"
        )
    }));
    for (idx, turn) in history.iter().enumerate() {
        let is_last = idx + 1 == history.len();
        let content = if turn.is_user && is_last {
            format!("{} /no_think", turn.text)
        } else {
            turn.text.clone()
        };
        messages.push(serde_json::json!({
            "role": if turn.is_user { "user" } else { "assistant" },
            "content": content
        }));
    }
    let payload = serde_json::json!({
        "model": "qwen3-1.7b",
        "messages": messages,
        "temperature": 0.35,
        "max_tokens": 180,
        "chat_template_kwargs": { "enable_thinking": false }
    });
    let body = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    let resp_bytes = velvet_platform::http_post_loopback(port, "/v1/chat/completions", &body, 64 * 1024)
        .map_err(|e| e.to_string())?;
    parse_chat_completion_text(&resp_bytes)
}

pub fn parse_chat_completion_text(bytes: &[u8]) -> Result<String, String> {
    let val: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| format!("invalid JSON response: {e}"))?;
    let raw = val["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| "missing message content".to_string())?;
    // Strip any stray <think>...</think> tags if the model emits them despite /no_think.
    let cleaned = match (raw.find("<think>"), raw.find("</think>")) {
        (Some(start), Some(end)) if end > start => format!("{}{}", &raw[..start], &raw[end + 8..]),
        _ => raw.to_string(),
    };
    let single_line = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if single_line.is_empty() {
        return Err("empty explanation".to_string());
    }
    Ok(single_line.chars().take(360).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_completion_and_strips_think_block() {
        let json = br#"{"choices":[{"message":{"content":"<think>check</think>\nHigh RAM climb detected. Consider restarting the app safely."}}]}"#;
        let out = parse_chat_completion_text(json).unwrap();
        assert_eq!(
            out,
            "High RAM climb detected. Consider restarting the app safely."
        );
    }
}
