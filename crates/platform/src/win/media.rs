//! Live Windows media session monitor backed by WinRT GlobalSystemMediaTransportControls (SMTC).
//!
//! Runs on a dedicated MTA background thread so WinRT async calls never block the UI thread.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use velvet_core::models::{MediaSessionInfo, MediaSourceKind};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager, GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

/// Playback command forwarded to the active Windows media session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaCommand {
    TogglePlayPause,
    Next,
    Previous,
}

/// Classifies a media session source app/title into a visual emblem kind.
pub fn classify_media_source(app_id: &str, title: &str) -> MediaSourceKind {
    let app_low = app_id.to_ascii_lowercase();
    let title_low = title.to_ascii_lowercase();
    if app_low.contains("youtube") || title_low.contains("youtube") {
        MediaSourceKind::YouTube
    } else if app_low.contains("spotify") {
        MediaSourceKind::Spotify
    } else if !title.trim().is_empty() {
        MediaSourceKind::Music
    } else {
        MediaSourceKind::None
    }
}

/// Upgrades generic browser SMTC sessions (Chrome/Edge/Brave/Firefox/Opera) to YouTube
/// when an open window title indicates YouTube playback.
pub fn upgrade_browser_youtube(info: &mut MediaSessionInfo, window_titles: &[String]) {
    if info.source_kind != MediaSourceKind::Music {
        return;
    }
    let app_low = info.source_app.to_ascii_lowercase();
    let is_browser = ["chrome", "msedge", "edge", "brave", "firefox", "opera"]
        .iter()
        .any(|b| app_low.contains(b));
    if is_browser
        && window_titles
            .iter()
            .any(|t| t.to_ascii_lowercase().contains("youtube"))
    {
        info.source_kind = MediaSourceKind::YouTube;
    }
}

fn friendly_source_name(app_id: &str, kind: MediaSourceKind) -> String {
    match kind {
        MediaSourceKind::YouTube => "YouTube".to_string(),
        MediaSourceKind::Spotify => "Spotify".to_string(),
        MediaSourceKind::Music => {
            let low = app_id.to_ascii_lowercase();
            if low.contains("chrome") {
                "Chrome".to_string()
            } else if low.contains("msedge") || low.contains("edge") {
                "Edge".to_string()
            } else if low.contains("brave") {
                "Brave".to_string()
            } else if low.contains("firefox") {
                "Firefox".to_string()
            } else if low.contains("vlc") {
                "VLC".to_string()
            } else if low.contains("zune") || low.contains("mediaplayer") {
                "Media Player".to_string()
            } else {
                app_id
                    .rsplit(['\\', '/', '.'])
                    .find(|s| !s.is_empty() && !s.eq_ignore_ascii_case("exe"))
                    .map_or_else(|| "Media".to_string(), |s| s.to_string())
            }
        }
        MediaSourceKind::None => "Idle".to_string(),
    }
}

fn query_current_media(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
) -> Option<MediaSessionInfo> {
    let session = manager.GetCurrentSession().ok()?;
    let source_app_raw = session
        .SourceAppUserModelId()
        .ok()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let is_playing = session
        .GetPlaybackInfo()
        .and_then(|p| p.PlaybackStatus())
        .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        .unwrap_or(false);
    let props = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let title = props
        .Title()
        .ok()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default()
        .trim()
        .to_string();
    let artist = props
        .Artist()
        .ok()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default()
        .trim()
        .to_string();
    if title.is_empty() && artist.is_empty() {
        return None;
    }
    let source_kind = classify_media_source(&source_app_raw, &title);
    let source_app = friendly_source_name(&source_app_raw, source_kind);
    Some(MediaSessionInfo {
        title,
        artist,
        source_app,
        source_kind,
        is_playing,
    })
}

fn execute_media_cmd(manager: &GlobalSystemMediaTransportControlsSessionManager, cmd: MediaCommand) {
    let Ok(session) = manager.GetCurrentSession() else {
        return;
    };
    let op = match cmd {
        MediaCommand::TogglePlayPause => session.TryTogglePlayPauseAsync(),
        MediaCommand::Next => session.TrySkipNextAsync(),
        MediaCommand::Previous => session.TrySkipPreviousAsync(),
    };
    if let Ok(async_op) = op {
        let _ = async_op.join();
    }
}

/// Non-blocking handle to the background Windows SMTC media session watcher.
pub struct MediaMonitor {
    state: Arc<Mutex<Option<MediaSessionInfo>>>,
    tx: Sender<MediaCommand>,
}

impl Default for MediaMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaMonitor {
    pub fn new() -> Self {
        let state = Arc::new(Mutex::new(None));
        let state_bg = Arc::clone(&state);
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("redemption-media".to_string())
            .spawn(move || {
                let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                let should_uninit = hr.is_ok();
                let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                    .ok()
                    .and_then(|op| op.join().ok());
                if let Some(mgr) = manager {
                    loop {
                        let current = query_current_media(&mgr);
                        if let Ok(mut slot) = state_bg.lock() {
                            *slot = current;
                        }
                        match rx.recv_timeout(Duration::from_millis(900)) {
                            Ok(cmd) => execute_media_cmd(&mgr, cmd),
                            Err(RecvTimeoutError::Timeout) => {}
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    }
                }
                if should_uninit {
                    unsafe {
                        CoUninitialize();
                    }
                }
            });
        Self { state, tx }
    }

    pub fn current(&self) -> Option<MediaSessionInfo> {
        self.state.lock().ok().and_then(|g| g.clone())
    }

    pub fn send(&self, cmd: MediaCommand) {
        let _ = self.tx.send(cmd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_youtube_spotify_and_upgrades_browser_session() {
        assert_eq!(
            classify_media_source("Spotify.exe", "Midnight City"),
            MediaSourceKind::Spotify
        );
        assert_eq!(
            classify_media_source("chrome.exe", "Lo-fi beats - YouTube"),
            MediaSourceKind::YouTube
        );

        let mut chrome_info = MediaSessionInfo {
            title: "Coding Mix 2026".to_string(),
            artist: "ChillLab".to_string(),
            source_app: "Chrome".to_string(),
            source_kind: classify_media_source("chrome.exe", "Coding Mix 2026"),
            is_playing: true,
        };
        assert_eq!(chrome_info.source_kind, MediaSourceKind::Music);
        upgrade_browser_youtube(
            &mut chrome_info,
            &["Coding Mix 2026 - YouTube - Google Chrome".to_string()],
        );
        assert_eq!(chrome_info.source_kind, MediaSourceKind::YouTube);
    }
}
