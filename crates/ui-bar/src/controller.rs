//! Interactive UI Bar controller powering the Squircle Bar, Central Pill, Search Bar,
//! Task Manager, File Explorer, Weather App, and Quick Settings (including portable Run-with-Windows
//! checkmark and opt-in Replace Taskbar switch).

use crate::{BarLayoutEngine, PillState};
use velvet_core::color::ThemeMode;
use velvet_core::config::{BarLayout, Config, Edge};
use velvet_core::models::{
    BarIslandKind, CompanionMood, DriveInfo, DriveKind, FileEntry, InstalledApp, MediaSessionInfo,
    MediaSourceKind, MonitorInfo, PowerAction, ProcessSample, SearchItem, SystemSnapshot, WindowSummary,
};
use velvet_core::squircle::{Point, Rect, SquircleSpec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenPanel {
    PillHome,
    StartHub,
    AiChat,
    AllApps,
    WeatherCard,
    SystemMonitor,
    ExplorerPanel,
    HiddenTray,
    SoundPanel,
    QuickSettings,
    ClockCalendar,
    MoState,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TraySubview {
    #[default]
    Overview,
    Wifi,
    Bluetooth,
    Power,
    Profile,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BarAction {
    TogglePanel(OpenPanel),
    ActivateWindow(u64),
    MinimizeWindow(u64),
    LaunchSearchItem(String),
    LaunchInstalledApp(String),
    AppsPrevPage,
    AppsNextPage,
    ClearAppsFilter,
    TerminateProcess(u32),
    CycleTaskSort,
    ToggleTaskMgrView,
    DisableStartupApp(String),
    OptimizeSystemSafe,
    ExplainLatestAlert,
    SendAiChat,
    ClearAiChat,
    UnloadAi,
    ApproveBotAction,
    CancelBotAction,
    OpenTraySubview(TraySubview),
    ConnectWifi(String),
    Noop,
    OpenExplorerEntry(String),
    ExplorerBack,
    ExplorerUp,
    ExplorerHome,
    ExplorerThisPc,
    ExplorerPrevPage,
    ExplorerNextPage,
    RefreshWeatherOnline,
    OpenWeatherBrowser,
    CycleBarLayout,
    ToggleTheme,
    CycleLocale,
    ToggleAutostart,
    ToggleReplaceTaskbar,
    ToggleAutoHide,
    ToggleMoState,
    ToggleMoStateSound,
    ToggleSystemMute,
    VolumeDown,
    VolumeUp,
    MediaPlayPause,
    MediaNext,
    MediaPrev,
    ExpandFromOrb,
    CollapseToOrb,
    OpenSystemSetting(String),
    RequestPowerAction(PowerAction),
    ConfirmPowerAction(PowerAction),
    CancelPowerAction,
    SetShutdownTimer(u32),
    AdjustCustomShutdown(i32),
    StartCustomShutdownTimer,
    CancelShutdownTimer,
    ToggleCompanion,
    PickProfileAvatar,
    ClearProfileAvatar,
    SaveProfileName,
    StartFocusTimer(u32),
    TogglePauseTimer,
    ClearFocusTimer,
    ScrollPanelTo(u16),
    DismissPanels,
    ExitTryMode,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonIcon {
    #[default]
    None,
    Prev,
    Play,
    Pause,
    Next,
    SoundOn,
    SoundOff,
    Back,
    Up,
    Close,
    PagePrev,
    PageNext,
    Drives,
    Wifi,
    Bluetooth,
    Send,
    Spark,
    Power,
    Restart,
    Hibernate,
}

/// Running tray / background app tuple: `(name, exe_key, launch_target, detail, icon)`.
pub type HiddenTrayEntry = (
    String,
    String,
    String,
    String,
    Option<std::sync::Arc<velvet_core::models::IconBitmap>>,
);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BarSnapshot {
    pub windows: Vec<WindowSummary>,
    pub window_icons: Vec<(u64, std::sync::Arc<velvet_core::models::IconBitmap>)>,
    pub installed_apps: Vec<InstalledApp>,
    pub app_icons: Vec<(String, std::sync::Arc<velvet_core::models::IconBitmap>)>,
    pub system: SystemSnapshot,
    pub process_count: usize,
    pub top_processes: Vec<(ProcessSample, bool)>,
    pub top_process_alerts: Vec<(u8, String)>,
    pub startup_items: Vec<(String, String, u8, bool)>,
    pub startup_optional_count: usize,
    pub ai_ready: bool,
    pub ai_busy: bool,
    pub ai_status: String,
    pub ai_chat_messages: Vec<(bool, String)>,
    pub ai_pending_action: Option<String>,
    pub wifi_networks: Vec<(String, String, bool)>,
    pub wifi_location_blocked: bool,
    pub bt_devices: Vec<(String, String, bool)>,
    pub hidden_tray_apps: Vec<HiddenTrayEntry>,
    pub task_health_summary: String,
    pub cpu_history: Vec<f32>,
    pub ram_history: Vec<f32>,
    pub search_results: Vec<SearchItem>,
    pub explorer_path: String,
    pub explorer_entries: Vec<FileEntry>,
    pub explorer_can_back: bool,
    pub drives: Vec<DriveInfo>,
    pub quick_folders: Vec<FileEntry>,
    pub weather_badge: String,
    pub weather_city: String,
    pub weather_detail: String,
    pub weather_source_url: Option<String>,
    pub autostart_enabled: bool,
    pub taskbar_replaced: bool,
    pub hibernate_supported: bool,
    pub user_name: String,
    pub user_avatar: Option<std::sync::Arc<velvet_core::models::IconBitmap>>,
    pub companion_blink: bool,
    pub has_open_app: bool,
    pub foreground_window_id: Option<u64>,
    pub media: Option<MediaSessionInfo>,
    pub clock_time: String,
    pub clock_date: String,
    pub fullscreen: bool,
    pub status_message: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BarChip {
    pub rect: Rect,
    pub radius: f32,
    pub label: String,
    pub app_id: String,
    pub icon: Option<std::sync::Arc<velvet_core::models::IconBitmap>>,
    pub active: bool,
    pub hovered: bool,
    pub action: BarAction,
    pub secondary_action: Option<BarAction>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IslandCard {
    pub kind: BarIslandKind,
    pub spec: SquircleSpec,
    pub primary_text: String,
    pub secondary_text: String,
    pub hovered: bool,
    pub pressed: bool,
    pub active: bool,
    pub accent_dot: bool,
    pub docked: bool,
    pub divider_left: bool,
    pub chips: Vec<BarChip>,
    pub action: BarAction,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PanelStatRow {
    pub label: String,
    pub value: String,
    pub fill_ratio: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PanelSparkline {
    pub label: String,
    pub value: String,
    pub points: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PanelListRow {
    pub spec: SquircleSpec,
    pub title: String,
    pub badge: String,
    pub selected: bool,
    pub hovered: bool,
    pub danger: bool,
    pub alert_tier: u8,
    pub action: BarAction,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PanelButton {
    pub spec: SquircleSpec,
    pub label: String,
    pub detail: String,
    pub icon: ButtonIcon,
    pub active: bool,
    pub hovered: bool,
    pub pressed: bool,
    pub action: BarAction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileKind {
    Folder,
    DriveFixed,
    DriveRemovable,
    DriveNetwork,
    Image,
    Video,
    Audio,
    Archive,
    App,
    Document,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PanelTile {
    pub spec: SquircleSpec,
    pub kind: TileKind,
    pub title: String,
    pub subtitle: String,
    pub ext_badge: String,
    pub usage_ratio: Option<f32>,
    pub icon: Option<std::sync::Arc<velvet_core::models::IconBitmap>>,
    pub hovered: bool,
    pub pressed: bool,
    pub action: BarAction,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelScrollbar {
    pub track: Rect,
    pub thumb_ratio: f32,
    pub offset_ratio: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FloatingPanel {
    pub kind: OpenPanel,
    pub spec: SquircleSpec,
    pub title: String,
    pub subtitle: String,
    pub rtl: bool,
    pub header_avatar: Option<std::sync::Arc<velvet_core::models::IconBitmap>>,
    pub search_query: Option<String>,
    pub sparklines: Vec<PanelSparkline>,
    pub stats: Vec<PanelStatRow>,
    pub rows: Vec<PanelListRow>,
    pub tiles: Vec<PanelTile>,
    pub buttons: Vec<PanelButton>,
    pub scrollbar: Option<PanelScrollbar>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BarScene {
    pub visible: bool,
    pub bar_shell: Option<SquircleSpec>,
    pub islands: Vec<IslandCard>,
    pub panel: Option<FloatingPanel>,
    /// Optional floating toggleable Visi emotional companion card on the right edge.
    pub companion: Option<(SquircleSpec, CompanionMood)>,
}

impl BarScene {
    pub fn hit_test(&self, pt: Point) -> Option<(Option<BarIslandKind>, BarAction, Option<BarAction>)> {
        if !self.visible {
            return None;
        }
        if let Some(panel) = &self.panel {
            for btn in &panel.buttons {
                if btn.spec.contains(pt) {
                    return Some((None, btn.action.clone(), None));
                }
            }
            for tile in &panel.tiles {
                if tile.spec.contains(pt) {
                    return Some((None, tile.action.clone(), None));
                }
            }
            for row in &panel.rows {
                if row.spec.contains(pt) {
                    return Some((None, row.action.clone(), None));
                }
            }
            if let Some(sb) = &panel.scrollbar
                && let Some(permille) = scrollbar_hit_permille(sb, pt)
            {
                return Some((None, BarAction::ScrollPanelTo(permille), None));
            }
            if panel.spec.contains(pt) {
                return Some((None, BarAction::TogglePanel(panel.kind), None));
            }
        }
        for island in &self.islands {
            for chip in &island.chips {
                if chip.rect.contains_point(pt) {
                    return Some((
                        Some(island.kind),
                        chip.action.clone(),
                        chip.secondary_action.clone(),
                    ));
                }
            }
            if island.spec.contains(pt) {
                return Some((Some(island.kind), island.action.clone(), None));
            }
        }
        if let Some((spec, _)) = &self.companion
            && spec.contains(pt)
        {
            return Some((None, BarAction::TogglePanel(OpenPanel::AiChat), None));
        }
        None
    }

    pub fn hit_test_action(&self, pt: Point) -> Option<(Option<BarIslandKind>, BarAction)> {
        if let Some(panel) = &self.panel {
            for btn in &panel.buttons {
                if btn.spec.contains(pt) {
                    return Some((None, btn.action.clone()));
                }
            }
            for tile in &panel.tiles {
                if tile.spec.contains(pt) {
                    return Some((None, tile.action.clone()));
                }
            }
            for row in &panel.rows {
                if row.spec.contains(pt) {
                    return Some((None, row.action.clone()));
                }
            }
            if let Some(sb) = &panel.scrollbar
                && let Some(permille) = scrollbar_hit_permille(sb, pt)
            {
                return Some((None, BarAction::ScrollPanelTo(permille)));
            }
            if panel.spec.contains(pt) {
                return None;
            }
        }
        for island in &self.islands {
            for chip in &island.chips {
                if chip.rect.contains_point(pt) {
                    return Some((Some(island.kind), chip.action.clone()));
                }
            }
            if island.spec.contains(pt) {
                return Some((Some(island.kind), island.action.clone()));
            }
        }
        if let Some((spec, _)) = &self.companion
            && spec.contains(pt)
        {
            return Some((None, BarAction::TogglePanel(OpenPanel::AiChat)));
        }
        None
    }
}

#[derive(Clone, Debug, Default)]
pub struct BarController {
    pub hovered_island: Option<BarIslandKind>,
    pub hovered_action: Option<BarAction>,
    pub pressed_action: Option<BarAction>,
    pub active_panel: Option<OpenPanel>,
    pub timer_remaining_secs: Option<u32>,
    pub timer_paused: bool,
    pub shutdown_timer_secs: Option<u32>,
    pub custom_shutdown_mins: u32,
    pub active_window_id: Option<u64>,
    pub search_query: String,
    pub search_selected: usize,
    pub search_scroll: usize,
    pub apps_filter: String,
    pub apps_scroll_row: usize,
    pub chat_input: String,
    pub chat_scroll: usize,
    pub profile_name_input: String,
    pub task_sort_mode: u8,
    pub taskmgr_show_startup: bool,
    pub taskmgr_scroll: usize,
    pub tray_subview: TraySubview,
    pub tray_scroll: usize,
    pub pending_power_action: Option<PowerAction>,
    pub explorer_scroll_row: usize,
    pub orb_expanded: bool,
    pub force_orb: bool,
    pub last_has_open_app: bool,
    pub last_foreground_id: Option<u64>,
}

impl BarController {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn wants_keyboard(&self) -> bool {
        matches!(
            self.active_panel,
            Some(OpenPanel::StartHub | OpenPanel::AiChat | OpenPanel::AllApps)
        ) || (self.active_panel == Some(OpenPanel::QuickSettings)
            && self.tray_subview == TraySubview::Profile)
    }

    pub fn on_pointer_move(&mut self, scene: &BarScene, pt: Point) -> bool {
        let (next_island, next_action) = match scene.hit_test_action(pt) {
            Some((island, action)) => (island, Some(action)),
            None => (None, None),
        };
        let changed = self.hovered_island != next_island || self.hovered_action != next_action;
        self.hovered_island = next_island;
        self.hovered_action = next_action;
        changed
    }

    pub fn on_pointer_leave(&mut self) -> bool {
        let changed =
            self.hovered_island.is_some() || self.hovered_action.is_some() || self.pressed_action.is_some();
        self.hovered_island = None;
        self.hovered_action = None;
        self.pressed_action = None;
        changed
    }

    pub fn on_press(&mut self, scene: &BarScene, pt: Point) -> bool {
        let next_pressed = scene.hit_test_action(pt).map(|(_, action)| action);
        let changed = self.pressed_action != next_pressed;
        self.pressed_action = next_pressed;
        changed
    }

    pub fn on_release(&mut self, scene: &BarScene, pt: Point, right_click: bool) -> Option<BarAction> {
        let was_pressed = self.pressed_action.take();
        let (_, primary, secondary) = scene.hit_test(pt)?;
        if right_click {
            return secondary;
        }
        if let Some(pressed) = was_pressed
            && pressed != primary
            && !matches!(
                (&pressed, &primary),
                (BarAction::ScrollPanelTo(_), BarAction::ScrollPanelTo(_))
            )
        {
            return None;
        }
        if let Some(panel) = &scene.panel
            && panel.spec.contains(pt)
            && !matches!(primary, BarAction::ScrollPanelTo(_))
            && !panel.buttons.iter().any(|b| b.spec.contains(pt))
            && !panel.tiles.iter().any(|t| t.spec.contains(pt))
            && !panel.rows.iter().any(|r| r.spec.contains(pt))
        {
            return None;
        }
        Some(primary)
    }

    pub fn sync_window_activity(&mut self, snapshot: &BarSnapshot) {
        if !snapshot.has_open_app {
            self.orb_expanded = false;
        } else if !self.last_has_open_app {
            if self.active_panel.is_none() && self.hovered_island.is_none() {
                self.orb_expanded = false;
            }
        } else if snapshot.foreground_window_id.is_some()
            && snapshot.foreground_window_id != self.last_foreground_id
            && self.active_panel.is_none()
            && self.hovered_island.is_none()
        {
            self.orb_expanded = false;
        }
        self.last_has_open_app = snapshot.has_open_app;
        self.last_foreground_id = snapshot.foreground_window_id;
    }

    pub fn should_show_mostate(&self, config: &Config, snapshot: &BarSnapshot) -> bool {
        if !config.mostate.enabled {
            return false;
        }
        if self.active_panel == Some(OpenPanel::MoState) {
            return true;
        }
        let media_playing = snapshot.media.as_ref().is_some_and(|m| m.is_playing);
        let timer_active = self.timer_remaining_secs.is_some();
        !snapshot.has_open_app || media_playing || timer_active || snapshot.ai_busy
    }

    pub fn is_collapsed_to_orb(&self, config: &Config, snapshot: &BarSnapshot) -> bool {
        if self.active_panel.is_some() {
            return false;
        }
        self.force_orb || (config.bar.auto_hide && snapshot.has_open_app && !self.orb_expanded)
    }

    pub fn on_escape(&mut self) -> bool {
        if self.active_panel.take().is_some() {
            self.pending_power_action = None;
            true
        } else if self.orb_expanded {
            self.orb_expanded = false;
            true
        } else {
            false
        }
    }

    pub fn on_char(&mut self, ch: char) -> bool {
        if ch.is_control() {
            return false;
        }
        match self.active_panel {
            Some(OpenPanel::StartHub) => {
                if self.search_query.len() >= 64 {
                    return false;
                }
                self.search_query.push(ch);
                self.search_selected = 0;
                self.search_scroll = 0;
                true
            }
            Some(OpenPanel::AiChat) => {
                if self.chat_input.chars().count() >= 160 {
                    return false;
                }
                self.chat_input.push(ch);
                true
            }
            Some(OpenPanel::AllApps) => {
                if self.apps_filter.chars().count() >= 48 {
                    return false;
                }
                self.apps_filter.push(ch);
                self.apps_scroll_row = 0;
                true
            }
            Some(OpenPanel::QuickSettings) if self.tray_subview == TraySubview::Profile => {
                if self.profile_name_input.chars().count() >= 32 {
                    return false;
                }
                self.profile_name_input.push(ch);
                true
            }
            _ => false,
        }
    }

    pub fn on_backspace(&mut self) -> bool {
        match self.active_panel {
            Some(OpenPanel::StartHub) => {
                let popped = self.search_query.pop().is_some();
                if popped {
                    self.search_selected = 0;
                    self.search_scroll = 0;
                }
                popped
            }
            Some(OpenPanel::AiChat) => self.chat_input.pop().is_some(),
            Some(OpenPanel::AllApps) => {
                let popped = self.apps_filter.pop().is_some();
                if popped {
                    self.apps_scroll_row = 0;
                }
                popped
            }
            Some(OpenPanel::QuickSettings) if self.tray_subview == TraySubview::Profile => {
                self.profile_name_input.pop().is_some()
            }
            _ => false,
        }
    }

    pub fn on_arrow(&mut self, down: bool, max_items: usize) -> bool {
        if !self.wants_keyboard() || max_items == 0 {
            return false;
        }
        let next = if down {
            (self.search_selected + 1).min(max_items - 1)
        } else {
            self.search_selected.saturating_sub(1)
        };
        let changed = next != self.search_selected;
        self.search_selected = next;
        if self.search_selected < self.search_scroll {
            self.search_scroll = self.search_selected;
        } else if self.search_selected >= self.search_scroll + 5 {
            self.search_scroll = self.search_selected - 4;
        }
        changed
    }

    pub fn on_scroll(&mut self, steps: i32, snapshot: &BarSnapshot) -> bool {
        if steps == 0 {
            return false;
        }
        let Some(panel) = self.active_panel else {
            return false;
        };
        let mag = steps.unsigned_abs() as usize;
        match panel {
            OpenPanel::ExplorerPanel => {
                let max_scroll = if snapshot.explorer_path == "::ThisPC" {
                    snapshot.drives.len().div_ceil(2).saturating_sub(3)
                } else {
                    snapshot.explorer_entries.len().div_ceil(4).saturating_sub(3)
                };
                let cur = self.explorer_scroll_row.min(max_scroll);
                let next = if steps < 0 {
                    cur.saturating_add(mag).min(max_scroll)
                } else {
                    cur.saturating_sub(mag)
                };
                let changed = next != self.explorer_scroll_row;
                self.explorer_scroll_row = next;
                changed
            }
            OpenPanel::AllApps => {
                let q = self.apps_filter.trim().to_ascii_lowercase();
                let count = snapshot
                    .installed_apps
                    .iter()
                    .filter(|a| q.is_empty() || a.name.to_ascii_lowercase().contains(&q))
                    .count();
                let max_scroll = count.div_ceil(4).saturating_sub(3);
                let cur = self.apps_scroll_row.min(max_scroll);
                let next = if steps < 0 {
                    cur.saturating_add(mag).min(max_scroll)
                } else {
                    cur.saturating_sub(mag)
                };
                let changed = next != self.apps_scroll_row;
                self.apps_scroll_row = next;
                changed
            }
            OpenPanel::AiChat => {
                let vis = if snapshot.ai_pending_action.is_some() {
                    7
                } else {
                    8
                };
                let total = wrap_chat_lines(&snapshot.ai_chat_messages, 66).len();
                let max_scroll = total.saturating_sub(vis);
                let cur = self.chat_scroll.min(max_scroll);
                let delta = mag.saturating_mul(2);
                let next = if steps > 0 {
                    cur.saturating_add(delta).min(max_scroll)
                } else {
                    cur.saturating_sub(delta)
                };
                let changed = next != self.chat_scroll;
                self.chat_scroll = next;
                changed
            }
            OpenPanel::SystemMonitor => {
                let max_scroll = if !self.taskmgr_show_startup {
                    snapshot.top_processes.len().saturating_sub(5)
                } else {
                    snapshot.startup_items.len().saturating_sub(6)
                };
                let cur = self.taskmgr_scroll.min(max_scroll);
                let next = if steps < 0 {
                    cur.saturating_add(mag).min(max_scroll)
                } else {
                    cur.saturating_sub(mag)
                };
                let changed = next != self.taskmgr_scroll;
                self.taskmgr_scroll = next;
                changed
            }
            OpenPanel::HiddenTray => {
                let max_scroll = snapshot.hidden_tray_apps.len().div_ceil(4).saturating_sub(2);
                let cur = self.tray_scroll.min(max_scroll);
                let next = if steps < 0 {
                    cur.saturating_add(mag).min(max_scroll)
                } else {
                    cur.saturating_sub(mag)
                };
                let changed = next != self.tray_scroll;
                self.tray_scroll = next;
                changed
            }
            OpenPanel::QuickSettings => {
                let max_scroll = match self.tray_subview {
                    TraySubview::Overview => snapshot.windows.len().saturating_sub(2),
                    TraySubview::Wifi => {
                        let vis = if snapshot.wifi_location_blocked { 5 } else { 6 };
                        snapshot.wifi_networks.len().saturating_sub(vis)
                    }
                    TraySubview::Bluetooth => snapshot.bt_devices.len().saturating_sub(7),
                    TraySubview::Power | TraySubview::Profile => 0,
                };
                let cur = self.tray_scroll.min(max_scroll);
                let next = if steps < 0 {
                    cur.saturating_add(mag).min(max_scroll)
                } else {
                    cur.saturating_sub(mag)
                };
                let changed = next != self.tray_scroll;
                self.tray_scroll = next;
                changed
            }
            OpenPanel::StartHub => {
                let max_scroll = snapshot.search_results.len().saturating_sub(5);
                let cur = self.search_scroll.min(max_scroll);
                let next = if steps < 0 {
                    cur.saturating_add(mag).min(max_scroll)
                } else {
                    cur.saturating_sub(mag)
                };
                let changed = next != self.search_scroll;
                self.search_scroll = next;
                changed
            }
            _ => false,
        }
    }

    pub fn on_scroll_to(&mut self, permille: u16, snapshot: &BarSnapshot) -> bool {
        let Some(panel) = self.active_panel else {
            return false;
        };
        let ratio = (f32::from(permille.min(1000)) / 1000.0).clamp(0.0, 1.0);
        let target = |max: usize| ((ratio * max as f32).round() as usize).min(max);
        match panel {
            OpenPanel::ExplorerPanel => {
                let max_scroll = if snapshot.explorer_path == "::ThisPC" {
                    snapshot.drives.len().div_ceil(2).saturating_sub(3)
                } else {
                    snapshot.explorer_entries.len().div_ceil(4).saturating_sub(3)
                };
                let next = target(max_scroll);
                let changed = next != self.explorer_scroll_row;
                self.explorer_scroll_row = next;
                changed
            }
            OpenPanel::AllApps => {
                let q = self.apps_filter.trim().to_ascii_lowercase();
                let count = snapshot
                    .installed_apps
                    .iter()
                    .filter(|a| q.is_empty() || a.name.to_ascii_lowercase().contains(&q))
                    .count();
                let max_scroll = count.div_ceil(4).saturating_sub(3);
                let next = target(max_scroll);
                let changed = next != self.apps_scroll_row;
                self.apps_scroll_row = next;
                changed
            }
            OpenPanel::AiChat => {
                let vis = if snapshot.ai_pending_action.is_some() {
                    7
                } else {
                    8
                };
                let total = wrap_chat_lines(&snapshot.ai_chat_messages, 66).len();
                let max_scroll = total.saturating_sub(vis);
                let top_offset = target(max_scroll);
                let next = max_scroll.saturating_sub(top_offset);
                let changed = next != self.chat_scroll;
                self.chat_scroll = next;
                changed
            }
            OpenPanel::SystemMonitor => {
                let max_scroll = if !self.taskmgr_show_startup {
                    snapshot.top_processes.len().saturating_sub(5)
                } else {
                    snapshot.startup_items.len().saturating_sub(6)
                };
                let next = target(max_scroll);
                let changed = next != self.taskmgr_scroll;
                self.taskmgr_scroll = next;
                changed
            }
            OpenPanel::HiddenTray => {
                let max_scroll = snapshot.hidden_tray_apps.len().div_ceil(4).saturating_sub(2);
                let next = target(max_scroll);
                let changed = next != self.tray_scroll;
                self.tray_scroll = next;
                changed
            }
            OpenPanel::QuickSettings => {
                let max_scroll = match self.tray_subview {
                    TraySubview::Overview => snapshot.windows.len().saturating_sub(2),
                    TraySubview::Wifi => {
                        let vis = if snapshot.wifi_location_blocked { 5 } else { 6 };
                        snapshot.wifi_networks.len().saturating_sub(vis)
                    }
                    TraySubview::Bluetooth => snapshot.bt_devices.len().saturating_sub(7),
                    TraySubview::Power | TraySubview::Profile => 0,
                };
                let next = target(max_scroll);
                let changed = next != self.tray_scroll;
                self.tray_scroll = next;
                changed
            }
            OpenPanel::StartHub => {
                let max_scroll = snapshot.search_results.len().saturating_sub(5);
                let next = target(max_scroll);
                let changed = next != self.search_scroll;
                self.search_scroll = next;
                changed
            }
            _ => false,
        }
    }

    pub fn on_tick_1s(&mut self) -> bool {
        if self.timer_paused {
            return false;
        }
        let Some(secs) = self.timer_remaining_secs else {
            return false;
        };
        if secs <= 1 {
            self.timer_remaining_secs = None;
            self.timer_paused = false;
        } else {
            self.timer_remaining_secs = Some(secs - 1);
        }
        true
    }

    pub fn apply_local_action(&mut self, config: &mut Config, action: &BarAction) -> bool {
        match action {
            BarAction::TogglePanel(panel) => {
                self.pending_power_action = None;
                self.active_panel = if self.active_panel == Some(*panel) {
                    None
                } else {
                    Some(*panel)
                };
                if self.active_panel == Some(OpenPanel::StartHub) {
                    self.search_selected = 0;
                    self.search_scroll = 0;
                }
                if self.active_panel == Some(OpenPanel::QuickSettings) {
                    self.tray_subview = TraySubview::Overview;
                    self.tray_scroll = 0;
                }
                if self.active_panel == Some(OpenPanel::HiddenTray) {
                    self.tray_scroll = 0;
                }
                if self.active_panel == Some(OpenPanel::AllApps) {
                    self.apps_scroll_row = 0;
                }
                if self.active_panel == Some(OpenPanel::AiChat) {
                    self.chat_scroll = 0;
                }
                if self.active_panel == Some(OpenPanel::SystemMonitor) {
                    self.taskmgr_scroll = 0;
                }
                if self.active_panel == Some(OpenPanel::ExplorerPanel) {
                    self.explorer_scroll_row = 0;
                }
                true
            }
            BarAction::RequestPowerAction(act) => {
                self.active_panel = Some(OpenPanel::QuickSettings);
                self.tray_subview = TraySubview::Power;
                self.pending_power_action = Some(*act);
                true
            }
            BarAction::CancelPowerAction => {
                self.pending_power_action = None;
                true
            }
            BarAction::SetShutdownTimer(secs) => {
                self.shutdown_timer_secs = Some((*secs).max(1));
                true
            }
            BarAction::AdjustCustomShutdown(delta_mins) => {
                let cur = if self.custom_shutdown_mins == 0 {
                    15
                } else {
                    self.custom_shutdown_mins
                };
                self.custom_shutdown_mins = (cur as i32 + delta_mins).clamp(5, 720) as u32;
                true
            }
            BarAction::StartCustomShutdownTimer => {
                let mins = if self.custom_shutdown_mins == 0 {
                    15
                } else {
                    self.custom_shutdown_mins
                };
                self.shutdown_timer_secs = Some(mins * 60);
                true
            }
            BarAction::CancelShutdownTimer => self.shutdown_timer_secs.take().is_some(),
            BarAction::ToggleCompanion => {
                config.companion.enabled = !config.companion.enabled;
                true
            }
            BarAction::AppsPrevPage => {
                self.apps_scroll_row = self.apps_scroll_row.saturating_sub(3);
                true
            }
            BarAction::AppsNextPage => {
                self.apps_scroll_row = self.apps_scroll_row.saturating_add(3);
                true
            }
            BarAction::ClearAppsFilter => {
                let had = !self.apps_filter.is_empty() || self.apps_scroll_row != 0;
                self.apps_filter.clear();
                self.apps_scroll_row = 0;
                had
            }
            BarAction::OpenTraySubview(view) => {
                self.pending_power_action = None;
                self.tray_subview = *view;
                self.tray_scroll = 0;
                true
            }
            BarAction::CycleTaskSort => {
                self.task_sort_mode = (self.task_sort_mode + 1) % 3;
                self.taskmgr_scroll = 0;
                true
            }
            BarAction::ToggleTaskMgrView => {
                self.taskmgr_show_startup = !self.taskmgr_show_startup;
                self.taskmgr_scroll = 0;
                true
            }
            BarAction::CycleBarLayout => {
                config.bar.layout = match config.bar.layout {
                    BarLayout::Continuous => BarLayout::FloatingIslands,
                    BarLayout::FloatingIslands => BarLayout::FullWidth,
                    BarLayout::FullWidth => BarLayout::LeftAligned,
                    BarLayout::LeftAligned => BarLayout::Continuous,
                };
                true
            }
            BarAction::ToggleTheme => {
                let changed = config.theme != ThemeMode::Dark;
                config.theme = ThemeMode::Dark;
                changed
            }
            BarAction::CycleLocale => {
                config.locale = velvet_core::i18n::cycle_locale(&config.locale).to_string();
                true
            }
            BarAction::StartFocusTimer(secs) => {
                self.timer_remaining_secs = Some((*secs).max(1));
                self.timer_paused = false;
                true
            }
            BarAction::TogglePauseTimer => {
                if self.timer_remaining_secs.is_some() {
                    self.timer_paused = !self.timer_paused;
                    true
                } else {
                    false
                }
            }
            BarAction::ClearFocusTimer => {
                let had = self.timer_remaining_secs.take().is_some();
                self.timer_paused = false;
                had
            }
            BarAction::ToggleAutoHide => {
                config.bar.auto_hide = !config.bar.auto_hide;
                if !config.bar.auto_hide {
                    self.force_orb = false;
                }
                true
            }
            BarAction::ToggleMoState => {
                config.mostate.enabled = !config.mostate.enabled;
                if !config.mostate.enabled && self.active_panel == Some(OpenPanel::MoState) {
                    self.active_panel = None;
                }
                true
            }
            BarAction::ToggleMoStateSound => {
                config.mostate.sound = !config.mostate.sound;
                true
            }
            BarAction::ExpandFromOrb => {
                self.orb_expanded = true;
                self.force_orb = false;
                true
            }
            BarAction::CollapseToOrb => {
                self.active_panel = None;
                self.orb_expanded = false;
                self.force_orb = true;
                true
            }
            BarAction::DismissPanels => {
                self.pending_power_action = None;
                self.active_panel.take().is_some()
            }
            BarAction::ActivateWindow(id) => {
                self.active_window_id = Some(*id);
                self.orb_expanded = false;
                true
            }
            _ => false,
        }
    }

    pub fn format_timer(&self) -> Option<String> {
        let secs = self.timer_remaining_secs?;
        let mins = secs / 60;
        let rem = secs % 60;
        let prefix = if self.timer_paused { "Paused" } else { "Focus" };
        Some(format!("{prefix} {mins:02}:{rem:02}"))
    }

    pub fn format_shutdown_timer(&self) -> Option<String> {
        let secs = self.shutdown_timer_secs?;
        if secs >= 3600 {
            Some(format!(
                "Off {:02}:{:02}:{:02}",
                secs / 3600,
                (secs % 3600) / 60,
                secs % 60
            ))
        } else {
            Some(format!("Off {:02}:{:02}", secs / 60, secs % 60))
        }
    }

    /// Ticks the optional custom shutdown timer by 1 second. Returns `true` when it hits zero!
    pub fn tick_shutdown_timer(&mut self) -> bool {
        let Some(secs) = self.shutdown_timer_secs else {
            return false;
        };
        if secs <= 1 {
            self.shutdown_timer_secs = None;
            true
        } else {
            self.shutdown_timer_secs = Some(secs - 1);
            false
        }
    }

    pub fn compute_companion_mood(&self, snapshot: &BarSnapshot) -> CompanionMood {
        if snapshot.ai_busy {
            return CompanionMood::Thinking;
        }
        let alert = ["Leak", "Spike", "Suspicious", "High"]
            .iter()
            .any(|p| snapshot.task_health_summary.starts_with(p));
        if alert || self.pending_power_action.is_some() {
            return CompanionMood::Alert;
        }
        if self.shutdown_timer_secs.is_some() {
            return CompanionMood::Sleepy;
        }
        if snapshot.media.as_ref().is_some_and(|m| m.is_playing) || self.timer_remaining_secs.is_some() {
            return CompanionMood::Happy;
        }
        if snapshot.companion_blink {
            return CompanionMood::Blink;
        }
        CompanionMood::Calm
    }

    fn build_companion(
        &self,
        config: &Config,
        monitor: &MonitorInfo,
        snapshot: &BarSnapshot,
    ) -> Option<(SquircleSpec, CompanionMood)> {
        if !config.companion.enabled || snapshot.fullscreen {
            return None;
        }
        let size = 44.0_f32;
        let x = (monitor.work_area.right() - size - 10.0).max(monitor.work_area.x + 8.0);
        let y = (monitor.work_area.center().y - size * 0.5 - 56.0).clamp(
            monitor.work_area.y + 16.0,
            (monitor.work_area.bottom() - size - 72.0).max(monitor.work_area.y + 16.0),
        );
        let spec = SquircleSpec::new(Rect::new(x, y, size, size), 18.0, 0.72);
        Some((spec, self.compute_companion_mood(snapshot)))
    }

    pub fn build_scene(&self, config: &Config, monitor: &MonitorInfo, snapshot: &BarSnapshot) -> BarScene {
        if snapshot.fullscreen {
            return BarScene {
                visible: false,
                bar_shell: None,
                islands: Vec::new(),
                panel: None,
                companion: None,
            };
        }

        if self.is_collapsed_to_orb(config, snapshot) {
            let size = 44.0_f32;
            let x = (monitor.work_area.right() - size - 10.0).max(monitor.work_area.x + 8.0);
            let y = (monitor.work_area.center().y - size * 0.5).clamp(
                monitor.work_area.y + 16.0,
                (monitor.work_area.bottom() - size - 16.0).max(monitor.work_area.y + 16.0),
            );
            let spec = SquircleSpec::new(Rect::new(x, y, size, size), size * 0.5, 0.0);
            let action = BarAction::ExpandFromOrb;
            let hovered = self.hovered_action.as_ref() == Some(&action);
            let pressed = self.pressed_action.as_ref() == Some(&action);
            let mut islands = vec![IslandCard {
                kind: BarIslandKind::Start,
                spec,
                primary_text: String::new(),
                secondary_text: String::new(),
                hovered,
                pressed,
                active: false,
                accent_dot: false,
                docked: false,
                divider_left: false,
                chips: Vec::new(),
                action,
            }];
            if self.should_show_mostate(config, snapshot) {
                islands.push(self.build_mostate_island(monitor, snapshot));
            }
            let panel = if self.active_panel == Some(OpenPanel::MoState) && config.mostate.enabled {
                Some(self.build_panel(OpenPanel::MoState, config, monitor, snapshot, &islands, 0.0))
            } else {
                None
            };
            return BarScene {
                visible: true,
                bar_shell: None,
                islands,
                panel,
                companion: self.build_companion(config, monitor, snapshot),
            };
        }

        let visible_win_count = snapshot.windows.len().min(8);
        let apps_width = if visible_win_count == 0 {
            88.0
        } else {
            (visible_win_count as f32 * 34.0 + visible_win_count.saturating_sub(1) as f32 * 6.0 + 16.0)
                .clamp(52.0, 340.0)
        };
        let pill_state = PillState {
            expanded: self.active_panel == Some(OpenPanel::PillHome) || self.timer_remaining_secs.is_some(),
            active_title: self.format_timer(),
            privacy_indicator: false,
        };
        let layout =
            BarLayoutEngine::compute_islands_with_apps_width(config, monitor, &pill_state, apps_width);
        let bar_shell = BarLayoutEngine::compute_bar_shell(config, &layout);
        let is_continuous = bar_shell.is_some();

        let ram_pct = if snapshot.system.memory_total_bytes > 0 {
            (snapshot.system.memory_used_bytes as f64 / snapshot.system.memory_total_bytes as f64 * 100.0)
                .clamp(0.0, 100.0) as f32
        } else {
            0.0
        };

        let tr = velvet_core::i18n::Translator::new(config.locale.as_str());
        let mut islands = Vec::with_capacity(layout.len());
        for (kind, spec) in layout {
            let action = island_primary_action(kind);
            let active = self.active_panel == panel_for_island(kind);
            let hovered = self.hovered_island == Some(kind) && self.hovered_action.as_ref() == Some(&action);
            let pressed = self.pressed_action.as_ref() == Some(&action);

            let (primary_text, secondary_text, accent_dot, chips) = match kind {
                BarIslandKind::Start => (String::new(), String::new(), false, Vec::new()),
                BarIslandKind::AiChat => (String::new(), String::new(), snapshot.ai_ready, Vec::new()),
                BarIslandKind::AllApps => (String::new(), String::new(), false, Vec::new()),
                BarIslandKind::Apps => {
                    let chips = build_window_chips(
                        spec,
                        &snapshot.windows,
                        &snapshot.window_icons,
                        self.active_window_id,
                        self.hovered_action.as_ref(),
                    );
                    let empty_label = if chips.is_empty() {
                        tr.tr("bar.desktop").to_string()
                    } else {
                        String::new()
                    };
                    (empty_label, String::new(), false, chips)
                }
                BarIslandKind::Pill => {
                    if let Some(timer_text) = self.format_timer() {
                        let sub = if self.timer_paused {
                            tr.tr("pill.resume").to_string()
                        } else {
                            tr.tr("bar.central_pill").to_string()
                        };
                        (timer_text, sub, !self.timer_paused, Vec::new())
                    } else if let Some(msg) = &snapshot.status_message {
                        (
                            truncate_label(msg, 22),
                            "Redemption 3.0".to_string(),
                            true,
                            Vec::new(),
                        )
                    } else if let Some(first) = snapshot.windows.first() {
                        (
                            truncate_label(&first.title, 18),
                            tr.tr("bar.central_pill").to_string(),
                            false,
                            Vec::new(),
                        )
                    } else {
                        (
                            "Redemption 3.0".to_string(),
                            if snapshot.ai_ready {
                                tr.tr("bar.qwen_ready").to_string()
                            } else {
                                tr.tr("bar.watcher_active").to_string()
                            },
                            snapshot.ai_ready,
                            Vec::new(),
                        )
                    }
                }
                BarIslandKind::Weather => (
                    if snapshot.weather_badge.is_empty() {
                        "21°C".to_string()
                    } else {
                        snapshot.weather_badge.clone()
                    },
                    String::new(),
                    false,
                    Vec::new(),
                ),
                BarIslandKind::SystemStats => (
                    format!(
                        "CPU {:>2.0}% · RAM {:>2.0}%",
                        snapshot.system.cpu_total_percent, ram_pct
                    ),
                    if snapshot.ai_ready {
                        tr.tr("bar.qwen_short").to_string()
                    } else {
                        tr.tr("bar.watcher").to_string()
                    },
                    snapshot.system.cpu_total_percent >= 85.0 || ram_pct >= 90.0,
                    Vec::new(),
                ),
                BarIslandKind::HiddenTray => (
                    String::new(),
                    String::new(),
                    !snapshot.hidden_tray_apps.is_empty(),
                    Vec::new(),
                ),
                BarIslandKind::Sound => (String::new(), String::new(), false, Vec::new()),
                BarIslandKind::QuickSettings => (
                    String::new(),
                    String::new(),
                    !snapshot.windows.is_empty(),
                    Vec::new(),
                ),
                BarIslandKind::Lang => (
                    velvet_core::i18n::normalize_locale(&config.locale).to_ascii_uppercase(),
                    String::new(),
                    false,
                    Vec::new(),
                ),
                BarIslandKind::Clock => (
                    snapshot.clock_time.clone(),
                    snapshot.clock_date.clone(),
                    false,
                    Vec::new(),
                ),
                BarIslandKind::MoState => (String::new(), String::new(), false, Vec::new()),
            };

            let divider_left = is_continuous
                && matches!(
                    kind,
                    BarIslandKind::Apps
                        | BarIslandKind::Pill
                        | BarIslandKind::Weather
                        | BarIslandKind::SystemStats
                        | BarIslandKind::HiddenTray
                        | BarIslandKind::Lang
                        | BarIslandKind::Clock
                );
            islands.push(IslandCard {
                kind,
                spec,
                primary_text,
                secondary_text,
                hovered: hovered || (self.hovered_island == Some(kind) && !chips.is_empty()),
                pressed,
                active,
                accent_dot,
                docked: is_continuous,
                divider_left,
                chips,
                action,
            });
        }

        if self.should_show_mostate(config, snapshot) {
            islands.push(self.build_mostate_island(monitor, snapshot));
        }

        let panel = self
            .active_panel
            .map(|kind| self.build_panel(kind, config, monitor, snapshot, &islands, ram_pct));

        BarScene {
            visible: true,
            bar_shell,
            islands,
            panel,
            companion: self.build_companion(config, monitor, snapshot),
        }
    }

    fn build_mostate_island(&self, monitor: &MonitorInfo, snapshot: &BarSnapshot) -> IslandCard {
        let watcher_alert = ["Leak", "Spike", "Suspicious", "High"]
            .iter()
            .any(|p| snapshot.task_health_summary.starts_with(p));
        let (width, primary, secondary, accent_dot) = if let Some(media) = &snapshot.media {
            let source_label = match media.source_kind {
                MediaSourceKind::YouTube => "YouTube",
                MediaSourceKind::Spotify => "Spotify",
                _ => {
                    if media.source_app.is_empty() {
                        "Media"
                    } else {
                        media.source_app.as_str()
                    }
                }
            };
            let sub = if !media.artist.is_empty() {
                format!("{source_label} · {}", truncate_label(&media.artist, 20))
            } else if media.is_playing {
                format!("{source_label} · Playing")
            } else {
                format!("{source_label} · Paused")
            };
            let title = if media.title.is_empty() {
                format!("MoState™ · {source_label}")
            } else {
                truncate_label(&media.title, 26)
            };
            (340.0_f32, title, sub, media.is_playing)
        } else if let Some(timer_text) = self.format_timer() {
            (
                244.0_f32,
                timer_text,
                "MoState™ · Focus".to_string(),
                !self.timer_paused,
            )
        } else if snapshot.ai_busy {
            (
                256.0_f32,
                "Qwen3 Thinking…".to_string(),
                "MoState™ · Local AI".to_string(),
                true,
            )
        } else if watcher_alert {
            (
                286.0_f32,
                truncate_label(&snapshot.task_health_summary, 28),
                "MoState™ · Watcher".to_string(),
                true,
            )
        } else if let Some(active_win) = snapshot
            .windows
            .iter()
            .find(|w| self.active_window_id == Some(w.id) && !w.minimized)
            .or_else(|| snapshot.windows.iter().find(|w| !w.minimized))
        {
            (
                276.0_f32,
                truncate_label(&friendly_activity_title(&active_win.title), 26),
                "MoState™ · Active".to_string(),
                false,
            )
        } else {
            (
                206.0_f32,
                "MoState™".to_string(),
                if snapshot.ai_ready {
                    "Ready · Qwen3 AI".to_string()
                } else {
                    "Ready · Watcher".to_string()
                },
                snapshot.ai_ready,
            )
        };

        let clamped_w = width.min((monitor.bounds.w - 32.0).max(160.0));
        let h = 38.0_f32;
        let x = monitor.bounds.center().x - clamped_w * 0.5;
        let y = monitor.bounds.y + 10.0;
        let action = BarAction::TogglePanel(OpenPanel::MoState);
        IslandCard {
            kind: BarIslandKind::MoState,
            spec: SquircleSpec::new(Rect::new(x, y, clamped_w, h), 19.0, 0.72),
            primary_text: primary,
            secondary_text: secondary,
            hovered: self.hovered_island == Some(BarIslandKind::MoState)
                && self.hovered_action.as_ref() == Some(&action),
            pressed: self.pressed_action.as_ref() == Some(&action),
            active: self.active_panel == Some(OpenPanel::MoState),
            accent_dot,
            docked: false,
            divider_left: false,
            chips: Vec::new(),
            action,
        }
    }

    fn build_panel(
        &self,
        kind: OpenPanel,
        config: &Config,
        monitor: &MonitorInfo,
        snapshot: &BarSnapshot,
        islands: &[IslandCard],
        ram_pct: f32,
    ) -> FloatingPanel {
        let panel_w = match kind {
            OpenPanel::ExplorerPanel | OpenPanel::AllApps => 760.0_f32,
            OpenPanel::SystemMonitor => 620.0_f32,
            OpenPanel::AiChat => 580.0_f32,
            OpenPanel::MoState | OpenPanel::StartHub => 540.0_f32,
            OpenPanel::QuickSettings => 432.0_f32,
            OpenPanel::HiddenTray => 424.0_f32,
            OpenPanel::SoundPanel => 356.0_f32,
            _ => 356.0_f32,
        }
        .min((monitor.work_area.w - 24.0).max(240.0));

        let panel_h = match kind {
            OpenPanel::AllApps => 492.0_f32.min((monitor.work_area.h - 76.0).max(340.0)),
            OpenPanel::ExplorerPanel => 476.0_f32.min((monitor.work_area.h - 76.0).max(320.0)),
            OpenPanel::SystemMonitor | OpenPanel::AiChat => {
                456.0_f32.min((monitor.work_area.h - 76.0).max(340.0))
            }
            OpenPanel::QuickSettings => 568.0_f32.min((monitor.work_area.h - 76.0).max(320.0)),
            OpenPanel::HiddenTray => 338.0_f32.min((monitor.work_area.h - 76.0).max(280.0)),
            OpenPanel::SoundPanel => 238.0_f32.min((monitor.work_area.h - 76.0).max(220.0)),
            OpenPanel::StartHub => 356.0,
            OpenPanel::MoState => 236.0,
            OpenPanel::PillHome => 242.0,
            OpenPanel::WeatherCard | OpenPanel::ClockCalendar => 206.0,
        };

        let owner_kind = island_for_panel(kind);
        let owner_rect = islands
            .iter()
            .find(|i| i.kind == owner_kind)
            .map_or(monitor.work_area, |i| i.spec.rect);

        let gap = 12.0_f32;
        let x = (owner_rect.center().x - panel_w * 0.5).clamp(
            monitor.work_area.x + 12.0,
            (monitor.work_area.right() - panel_w - 12.0).max(monitor.work_area.x + 12.0),
        );
        let y = if kind == OpenPanel::MoState {
            (owner_rect.bottom() + 10.0)
                .min((monitor.bounds.bottom() - panel_h - 12.0).max(monitor.bounds.y + 12.0))
        } else {
            match config.bar.edge {
                Edge::Bottom => (owner_rect.y - panel_h - gap).max(monitor.work_area.y + 12.0),
                Edge::Top => (owner_rect.bottom() + gap)
                    .min((monitor.work_area.bottom() - panel_h - 12.0).max(monitor.work_area.y + 12.0)),
            }
        };
        let spec = SquircleSpec::new(Rect::new(x, y, panel_w, panel_h), 24.0, 0.70);

        let used_gib = snapshot.system.memory_used_bytes as f64 / 1_073_741_824.0;
        let total_gib = snapshot.system.memory_total_bytes as f64 / 1_073_741_824.0;

        let tr = velvet_core::i18n::Translator::new(config.locale.as_str());
        let rtl = tr.is_rtl();
        let mut search_query = None;
        let mut header_avatar = None;
        let mut sparklines = Vec::new();
        let mut stats = Vec::new();
        let mut row_defs: Vec<(String, String, bool, bool, u8, BarAction)> = Vec::new();
        let mut tiles = Vec::new();
        let mut scrollbar = None;
        let mut row_top_y = spec.rect.y + 68.0;
        let button_defs: Vec<(String, String, ButtonIcon, bool, BarAction)>;
        let title: String;
        let subtitle: String;

        match kind {
            OpenPanel::StartHub => {
                let display_name = if !config.profile.name.trim().is_empty() {
                    config.profile.name.trim()
                } else if !snapshot.user_name.is_empty() {
                    snapshot.user_name.as_str()
                } else {
                    "Search & Start"
                };
                title = display_name.to_string();
                header_avatar = snapshot.user_avatar.clone();
                subtitle = tr.tr("start.subtitle").to_string();
                search_query = Some(self.search_query.clone());
                row_top_y = spec.rect.y + 106.0;
                let total_results = snapshot.search_results.len();
                let search_scroll = self.search_scroll.min(total_results.saturating_sub(5));
                for (idx, item) in snapshot
                    .search_results
                    .iter()
                    .enumerate()
                    .skip(search_scroll)
                    .take(5)
                {
                    row_defs.push((
                        item.title.clone(),
                        item.subtitle.clone(),
                        idx == self.search_selected,
                        false,
                        0,
                        BarAction::LaunchSearchItem(item.id.clone()),
                    ));
                }
                scrollbar = make_scrollbar(spec.rect, row_top_y, 166.0, search_scroll, 5, total_results);
                button_defs = vec![
                    (
                        tr.tr("start.explorer").to_string(),
                        tr.tr("start.explorer_sub").to_string(),
                        ButtonIcon::Drives,
                        false,
                        BarAction::TogglePanel(OpenPanel::ExplorerPanel),
                    ),
                    (
                        tr.tr("start.taskmgr").to_string(),
                        tr.tr("start.taskmgr_sub").to_string(),
                        ButtonIcon::Spark,
                        false,
                        BarAction::TogglePanel(OpenPanel::SystemMonitor),
                    ),
                    (
                        tr.tr("power.off").to_string(),
                        tr.tr("power.off_sub").to_string(),
                        ButtonIcon::Power,
                        false,
                        BarAction::RequestPowerAction(PowerAction::Shutdown),
                    ),
                    (
                        tr.tr("power.restart").to_string(),
                        tr.tr("power.restart_sub").to_string(),
                        ButtonIcon::Restart,
                        false,
                        BarAction::RequestPowerAction(PowerAction::Restart),
                    ),
                    (
                        tr.tr("power.hibernate").to_string(),
                        tr.tr("power.hibernate_sub").to_string(),
                        ButtonIcon::Hibernate,
                        false,
                        BarAction::RequestPowerAction(PowerAction::Hibernate),
                    ),
                ];
            }
            OpenPanel::SystemMonitor => {
                title = tr.tr("taskmgr.title").to_string();
                if !self.taskmgr_show_startup {
                    let ai_prefix = if snapshot.ai_ready {
                        "Qwen3-1.7B Ready"
                    } else {
                        "AI Off (Watcher)"
                    };
                    subtitle = if !snapshot.ai_status.is_empty() {
                        snapshot.ai_status.clone()
                    } else if snapshot.task_health_summary.is_empty() {
                        format!("{ai_prefix} · {} procs", snapshot.process_count)
                    } else {
                        format!(
                            "{ai_prefix} · {} procs · {}",
                            snapshot.process_count, snapshot.task_health_summary
                        )
                    };
                    sparklines = vec![
                        PanelSparkline {
                            label: "CPU".to_string(),
                            value: format!("{:.1}%", snapshot.system.cpu_total_percent),
                            points: snapshot.cpu_history.clone(),
                        },
                        PanelSparkline {
                            label: "RAM".to_string(),
                            value: format!("{used_gib:.1}/{total_gib:.1}G"),
                            points: snapshot.ram_history.clone(),
                        },
                    ];
                    row_top_y = spec.rect.y + 148.0;
                    let total_procs = snapshot.top_processes.len();
                    let proc_scroll = self.taskmgr_scroll.min(total_procs.saturating_sub(5));
                    for (idx, (proc, is_protected)) in snapshot
                        .top_processes
                        .iter()
                        .enumerate()
                        .skip(proc_scroll)
                        .take(5)
                    {
                        let mb = proc.memory_bytes as f64 / 1_048_576.0;
                        let (alert_tier, alert_label) = snapshot
                            .top_process_alerts
                            .get(idx)
                            .map_or((u8::from(*is_protected), ""), |(t, l)| (*t, l.as_str()));
                        let mem_str = if mb >= 1024.0 {
                            format!("{:.1} GB", mb / 1024.0)
                        } else {
                            format!("{mb:.0} MB")
                        };
                        let badge = if !alert_label.is_empty() {
                            format!("{alert_label} · {mem_str}")
                        } else if *is_protected {
                            format!("LOCKED · {mem_str}")
                        } else {
                            format!("{:.1}% · {mem_str}", proc.cpu_percent)
                        };
                        row_defs.push((
                            format!("{} ({})", proc.name, proc.pid),
                            badge,
                            false,
                            *is_protected,
                            alert_tier,
                            BarAction::TerminateProcess(proc.pid),
                        ));
                    }
                    scrollbar = make_scrollbar(spec.rect, row_top_y, 166.0, proc_scroll, 5, total_procs);
                    let sort_name = match self.task_sort_mode {
                        1 => tr.tr("taskmgr.sort_memory"),
                        2 => tr.tr("taskmgr.sort_alerts"),
                        _ => tr.tr("taskmgr.sort_impact"),
                    };
                    button_defs = vec![
                        (
                            sort_name.to_string(),
                            "Impact / RAM".to_string(),
                            ButtonIcon::None,
                            true,
                            BarAction::CycleTaskSort,
                        ),
                        (
                            format!(
                                "{} ({})",
                                tr.tr("taskmgr.startup"),
                                snapshot.startup_optional_count
                            ),
                            "Boot apps".to_string(),
                            ButtonIcon::None,
                            false,
                            BarAction::ToggleTaskMgrView,
                        ),
                        (
                            tr.tr("taskmgr.optimize").to_string(),
                            "Safe cleanup".to_string(),
                            ButtonIcon::None,
                            false,
                            BarAction::OptimizeSystemSafe,
                        ),
                        (
                            tr.tr("taskmgr.explain_ai").to_string(),
                            if snapshot.ai_ready {
                                "Qwen3 Ready"
                            } else {
                                "Install AI"
                            }
                            .to_string(),
                            ButtonIcon::Spark,
                            snapshot.ai_ready,
                            BarAction::ExplainLatestAlert,
                        ),
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Close,
                            false,
                            BarAction::DismissPanels,
                        ),
                    ];
                } else {
                    subtitle = format!(
                        "{} HKCU startup apps · {} optional · Click to disable",
                        snapshot.startup_items.len(),
                        snapshot.startup_optional_count
                    );
                    row_top_y = spec.rect.y + 68.0;
                    let total_startup = snapshot.startup_items.len();
                    let startup_scroll = self.taskmgr_scroll.min(total_startup.saturating_sub(6));
                    for (name, recommendation, alert_tier, is_protected) in
                        snapshot.startup_items.iter().skip(startup_scroll).take(6)
                    {
                        row_defs.push((
                            name.clone(),
                            recommendation.clone(),
                            false,
                            *is_protected,
                            *alert_tier,
                            BarAction::DisableStartupApp(name.clone()),
                        ));
                    }
                    scrollbar = make_scrollbar(spec.rect, row_top_y, 200.0, startup_scroll, 6, total_startup);
                    button_defs = vec![
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Back,
                            true,
                            BarAction::ToggleTaskMgrView,
                        ),
                        (
                            "Smart Optimize".to_string(),
                            "Safe temp cleanup".to_string(),
                            ButtonIcon::None,
                            false,
                            BarAction::OptimizeSystemSafe,
                        ),
                        (
                            "Explain AI".to_string(),
                            if snapshot.ai_ready {
                                "Qwen3 Ready"
                            } else {
                                "Install AI"
                            }
                            .to_string(),
                            ButtonIcon::Spark,
                            snapshot.ai_ready,
                            BarAction::ExplainLatestAlert,
                        ),
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Close,
                            false,
                            BarAction::DismissPanels,
                        ),
                    ];
                }
            }
            OpenPanel::ExplorerPanel => {
                let pad = 16.0_f32;
                let inner_w = (spec.rect.w - pad * 2.0).max(160.0);
                let gap = 10.0_f32;
                if snapshot.explorer_path == "::ThisPC" {
                    title = tr.tr("explorer.this_pc").to_string();
                    subtitle = format!(
                        "{} drives · Click any disk or quick folder to open",
                        snapshot.drives.len()
                    );
                    let drive_cols = 2usize;
                    let total_drive_rows = snapshot.drives.len().div_ceil(drive_cols);
                    let drive_scroll = self.explorer_scroll_row.min(total_drive_rows.saturating_sub(3));
                    let drive_w = ((inner_w - gap) / drive_cols as f32).max(120.0);
                    let drive_h = 84.0_f32;
                    let mut last_y = spec.rect.y + 70.0;
                    for (idx, d) in snapshot.drives.iter().skip(drive_scroll * 2).take(6).enumerate() {
                        let col = idx % drive_cols;
                        let row = idx / drive_cols;
                        let tx = spec.rect.x + pad + col as f32 * (drive_w + gap);
                        let ty = spec.rect.y + 70.0 + row as f32 * (drive_h + gap);
                        last_y = ty + drive_h;
                        let kind = match d.kind {
                            DriveKind::Removable => TileKind::DriveRemovable,
                            DriveKind::Network => TileKind::DriveNetwork,
                            _ => TileKind::DriveFixed,
                        };
                        let free_gb = d.free_bytes as f64 / 1_073_741_824.0;
                        let total_gb = d.total_bytes as f64 / 1_073_741_824.0;
                        let usage = if d.total_bytes > 0 {
                            ((d.total_bytes.saturating_sub(d.free_bytes)) as f64 / d.total_bytes as f64)
                                .clamp(0.0, 1.0) as f32
                        } else {
                            0.0
                        };
                        let action = BarAction::OpenExplorerEntry(d.root.to_string_lossy().into_owned());
                        let is_hov = self.hovered_action.as_ref() == Some(&action);
                        let is_press = self.pressed_action.as_ref() == Some(&action);
                        tiles.push(PanelTile {
                            spec: SquircleSpec::new(Rect::new(tx, ty, drive_w, drive_h), 16.0, 0.70),
                            kind,
                            title: format!("{} ({}:)", d.label, d.letter),
                            subtitle: if d.total_bytes > 0 {
                                format!("{free_gb:.1} GB free of {total_gb:.1} GB")
                            } else {
                                "Ready".to_string()
                            },
                            ext_badge: format!("{}:", d.letter),
                            usage_ratio: Some(usage),
                            icon: None,
                            hovered: is_hov,
                            pressed: is_press,
                            action,
                        });
                    }
                    scrollbar = make_scrollbar(
                        spec.rect,
                        spec.rect.y + 70.0,
                        272.0,
                        drive_scroll,
                        3,
                        total_drive_rows,
                    );
                    let qf_y = last_y + 16.0;
                    let qf_h = 92.0_f32;
                    if !snapshot.quick_folders.is_empty() && qf_y + qf_h <= spec.rect.bottom() - 68.0 {
                        let qcols = 4usize;
                        let qw = ((inner_w - gap * (qcols - 1) as f32) / qcols as f32).max(80.0);
                        for (idx, qf) in snapshot.quick_folders.iter().take(4).enumerate() {
                            let tx = spec.rect.x + pad + idx as f32 * (qw + gap);
                            let action = BarAction::OpenExplorerEntry(qf.path.to_string_lossy().into_owned());
                            let is_hov = self.hovered_action.as_ref() == Some(&action);
                            let is_press = self.pressed_action.as_ref() == Some(&action);
                            tiles.push(PanelTile {
                                spec: SquircleSpec::new(Rect::new(tx, qf_y, qw, qf_h), 16.0, 0.70),
                                kind: TileKind::Folder,
                                title: truncate_label(&qf.name, 14),
                                subtitle: "Quick Folder".to_string(),
                                ext_badge: String::new(),
                                usage_ratio: None,
                                icon: None,
                                hovered: is_hov,
                                pressed: is_press,
                                action,
                            });
                        }
                    }
                    let mut btns = vec![(
                        String::new(),
                        String::new(),
                        ButtonIcon::Back,
                        snapshot.explorer_can_back,
                        BarAction::ExplorerBack,
                    )];
                    if let Some(desktop) = snapshot.quick_folders.iter().find(|f| f.name == "Desktop") {
                        btns.push((
                            "Desktop".to_string(),
                            "Quick open".to_string(),
                            ButtonIcon::None,
                            false,
                            BarAction::OpenExplorerEntry(desktop.path.to_string_lossy().into_owned()),
                        ));
                    }
                    if let Some(dl) = snapshot.quick_folders.iter().find(|f| f.name == "Downloads") {
                        btns.push((
                            "Downloads".to_string(),
                            "Quick open".to_string(),
                            ButtonIcon::None,
                            false,
                            BarAction::OpenExplorerEntry(dl.path.to_string_lossy().into_owned()),
                        ));
                    }
                    btns.push((
                        String::new(),
                        String::new(),
                        ButtonIcon::Close,
                        false,
                        BarAction::DismissPanels,
                    ));
                    button_defs = btns;
                } else {
                    const COLS: usize = 4;
                    const VIS_ROWS: usize = 3;
                    let total_items = snapshot.explorer_entries.len();
                    let total_rows = total_items.div_ceil(COLS).max(1);
                    let max_scroll = total_rows.saturating_sub(VIS_ROWS);
                    let scroll_row = self.explorer_scroll_row.min(max_scroll);
                    let end_row = (scroll_row + VIS_ROWS).min(total_rows);
                    title = friendly_folder_title(&snapshot.explorer_path, &snapshot.drives);
                    subtitle = if max_scroll > 0 {
                        format!(
                            "{} · {} items · Rows {}–{}/{} · Scroll",
                            truncate_label(&snapshot.explorer_path, 40),
                            total_items,
                            scroll_row + 1,
                            end_row,
                            total_rows
                        )
                    } else {
                        format!(
                            "{} · {} items",
                            truncate_label(&snapshot.explorer_path, 58),
                            total_items
                        )
                    };
                    let tile_w = ((inner_w - gap * (COLS - 1) as f32) / COLS as f32).max(80.0);
                    let tile_h = 96.0_f32;
                    let slice = snapshot
                        .explorer_entries
                        .iter()
                        .skip(scroll_row * COLS)
                        .take(COLS * VIS_ROWS);
                    for (idx, entry) in slice.enumerate() {
                        let col = idx % COLS;
                        let row = idx / COLS;
                        let tx = spec.rect.x + pad + col as f32 * (tile_w + gap);
                        let ty = spec.rect.y + 68.0 + row as f32 * (tile_h + gap);
                        let (kind, ext_badge) = classify_file_tile(entry);
                        let sub = if entry.is_dir {
                            "Folder".to_string()
                        } else if entry.size_bytes >= 1_073_741_824 {
                            format!("{:.1} GB", entry.size_bytes as f64 / 1_073_741_824.0)
                        } else if entry.size_bytes >= 1_048_576 {
                            format!("{:.1} MB", entry.size_bytes as f64 / 1_048_576.0)
                        } else {
                            format!("{:.0} KB", (entry.size_bytes as f64 / 1024.0).max(1.0))
                        };
                        let action = BarAction::OpenExplorerEntry(entry.path.to_string_lossy().into_owned());
                        let is_hov = self.hovered_action.as_ref() == Some(&action);
                        let is_press = self.pressed_action.as_ref() == Some(&action);
                        tiles.push(PanelTile {
                            spec: SquircleSpec::new(Rect::new(tx, ty, tile_w, tile_h), 16.0, 0.70),
                            kind,
                            title: truncate_label(&entry.name, 16),
                            subtitle: sub,
                            ext_badge,
                            usage_ratio: None,
                            icon: None,
                            hovered: is_hov,
                            pressed: is_press,
                            action,
                        });
                    }
                    let mut btns = vec![
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Back,
                            snapshot.explorer_can_back,
                            BarAction::ExplorerBack,
                        ),
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Up,
                            false,
                            BarAction::ExplorerUp,
                        ),
                        (
                            "This PC".to_string(),
                            "All disks".to_string(),
                            ButtonIcon::Drives,
                            true,
                            BarAction::ExplorerThisPc,
                        ),
                    ];
                    if max_scroll > 0 {
                        btns.push((
                            String::new(),
                            String::new(),
                            ButtonIcon::PagePrev,
                            scroll_row > 0,
                            BarAction::ExplorerPrevPage,
                        ));
                        btns.push((
                            String::new(),
                            String::new(),
                            ButtonIcon::PageNext,
                            scroll_row < max_scroll,
                            BarAction::ExplorerNextPage,
                        ));
                    } else {
                        btns.push((
                            String::new(),
                            String::new(),
                            ButtonIcon::Close,
                            false,
                            BarAction::DismissPanels,
                        ));
                    }
                    scrollbar = make_scrollbar(
                        spec.rect,
                        spec.rect.y + 68.0,
                        308.0,
                        scroll_row,
                        VIS_ROWS,
                        total_rows,
                    );
                    button_defs = btns;
                }
            }
            OpenPanel::PillHome => {
                title = "Central Pill".to_string();
                subtitle = self
                    .format_timer()
                    .unwrap_or_else(|| "Focus timer & quick status".to_string());
                stats = vec![
                    PanelStatRow {
                        label: "CPU".to_string(),
                        value: format!("{:.0}%", snapshot.system.cpu_total_percent),
                        fill_ratio: (snapshot.system.cpu_total_percent / 100.0).clamp(0.0, 1.0),
                    },
                    PanelStatRow {
                        label: "Memory".to_string(),
                        value: format!("{used_gib:.1} / {total_gib:.1} GiB"),
                        fill_ratio: (ram_pct / 100.0).clamp(0.0, 1.0),
                    },
                ];
                let mid_btn = if self.timer_remaining_secs.is_some() {
                    (
                        if self.timer_paused { "Resume" } else { "Pause" }.to_string(),
                        "Timer".to_string(),
                        if self.timer_paused {
                            ButtonIcon::Play
                        } else {
                            ButtonIcon::Pause
                        },
                        true,
                        BarAction::TogglePauseTimer,
                    )
                } else {
                    (
                        "25m Focus".to_string(),
                        "Deep work".to_string(),
                        ButtonIcon::None,
                        false,
                        BarAction::StartFocusTimer(1500),
                    )
                };
                let right_btn = if self.timer_remaining_secs.is_some() {
                    (
                        "Clear".to_string(),
                        "Stop timer".to_string(),
                        ButtonIcon::None,
                        false,
                        BarAction::ClearFocusTimer,
                    )
                } else {
                    (
                        "Qwen3 AI".to_string(),
                        if snapshot.ai_ready {
                            "Local ready"
                        } else {
                            "Watcher"
                        }
                        .to_string(),
                        ButtonIcon::Spark,
                        snapshot.ai_ready,
                        BarAction::TogglePanel(OpenPanel::SystemMonitor),
                    )
                };
                button_defs = vec![
                    (
                        "5m Focus".to_string(),
                        "Short sprint".to_string(),
                        ButtonIcon::None,
                        false,
                        BarAction::StartFocusTimer(300),
                    ),
                    mid_btn,
                    right_btn,
                    (
                        String::new(),
                        String::new(),
                        ButtonIcon::Close,
                        false,
                        BarAction::DismissPanels,
                    ),
                ];
            }
            OpenPanel::HiddenTray => {
                const COLS: usize = 4;
                const VIS_ROWS: usize = 2;
                let pad = 16.0_f32;
                let inner_w = (spec.rect.w - pad * 2.0).max(160.0);
                let gap = 10.0_f32;
                let tile_w = (inner_w - gap * (COLS as f32 - 1.0)) / COLS as f32;
                let tile_h = 90.0_f32;
                let grid_top = spec.rect.y + 66.0;
                title = tr.tr("tray.hidden_title").to_string();
                subtitle = format!(
                    "{} · {}",
                    snapshot.hidden_tray_apps.len(),
                    tr.tr("tray.hidden_subtitle")
                );
                let total_rows = snapshot.hidden_tray_apps.len().div_ceil(COLS);
                let scroll_row = self.tray_scroll.min(total_rows.saturating_sub(VIS_ROWS));
                for (idx, (name, exe_key, target, detail, icon)) in snapshot
                    .hidden_tray_apps
                    .iter()
                    .skip(scroll_row * COLS)
                    .take(COLS * VIS_ROWS)
                    .enumerate()
                {
                    let r = idx / COLS;
                    let c = idx % COLS;
                    let tx = spec.rect.x + pad + c as f32 * (tile_w + gap);
                    let ty = grid_top + r as f32 * (tile_h + gap);
                    let trect = Rect::new(tx, ty, tile_w, tile_h);
                    let action = BarAction::OpenSystemSetting(target.clone());
                    let hovered = self.hovered_action.as_ref() == Some(&action);
                    let pressed = self.pressed_action.as_ref() == Some(&action);
                    tiles.push(PanelTile {
                        spec: SquircleSpec::new(trect, 12.0, config.bar.squircle_smoothing),
                        kind: TileKind::App,
                        title: truncate_label(
                            if name == "Windows Security" {
                                "Win Security"
                            } else if name == "Windows Defender" {
                                "Defender"
                            } else {
                                name
                            },
                            15,
                        ),
                        subtitle: truncate_label(detail, 14),
                        ext_badge: exe_key.clone(),
                        usage_ratio: None,
                        icon: icon.clone(),
                        hovered,
                        pressed,
                        action,
                    });
                }
                scrollbar = make_scrollbar(
                    spec.rect,
                    grid_top,
                    VIS_ROWS as f32 * (tile_h + gap) - gap,
                    scroll_row,
                    VIS_ROWS,
                    total_rows,
                );
                button_defs = vec![
                    (
                        "Security".to_string(),
                        "Defender".to_string(),
                        ButtonIcon::Spark,
                        true,
                        BarAction::OpenSystemSetting("windowsdefender:".to_string()),
                    ),
                    (
                        "Quick Settings".to_string(),
                        "Full tray".to_string(),
                        ButtonIcon::None,
                        false,
                        BarAction::TogglePanel(OpenPanel::QuickSettings),
                    ),
                ];
            }
            OpenPanel::SoundPanel => {
                title = tr.tr("sound.title").to_string();
                subtitle = tr.tr("sound.subtitle").to_string();
                let sound_mark = if config.mostate.sound { "✓" } else { "○" };
                button_defs = vec![
                    (
                        tr.tr("sound.mute").to_string(),
                        "Master toggle".to_string(),
                        ButtonIcon::SoundOff,
                        true,
                        BarAction::ToggleSystemMute,
                    ),
                    (
                        tr.tr("sound.vol_down").to_string(),
                        "Decrease level".to_string(),
                        ButtonIcon::Prev,
                        false,
                        BarAction::VolumeDown,
                    ),
                    (
                        tr.tr("sound.vol_up").to_string(),
                        "Increase level".to_string(),
                        ButtonIcon::Next,
                        false,
                        BarAction::VolumeUp,
                    ),
                    (
                        format!("{sound_mark} {}", tr.tr("qs.whoosh")),
                        "UI SFX audio".to_string(),
                        if config.mostate.sound {
                            ButtonIcon::SoundOn
                        } else {
                            ButtonIcon::SoundOff
                        },
                        config.mostate.sound,
                        BarAction::ToggleMoStateSound,
                    ),
                    (
                        tr.tr("sound.settings").to_string(),
                        "Windows Mixer".to_string(),
                        ButtonIcon::SoundOn,
                        false,
                        BarAction::OpenSystemSetting("ms-settings:sound".to_string()),
                    ),
                    (
                        String::new(),
                        String::new(),
                        ButtonIcon::Close,
                        false,
                        BarAction::DismissPanels,
                    ),
                ];
            }
            OpenPanel::QuickSettings => match self.tray_subview {
                TraySubview::Overview => {
                    let layout_label = match config.bar.layout {
                        BarLayout::Continuous => tr.tr("qs.layout_continuous"),
                        BarLayout::FloatingIslands => tr.tr("qs.layout_floating"),
                        BarLayout::FullWidth => tr.tr("qs.layout_full"),
                        BarLayout::LeftAligned => tr.tr("qs.layout_left"),
                    };
                    let autostart_mark = if snapshot.autostart_enabled { "✓" } else { "○" };
                    let replace_mark = if snapshot.taskbar_replaced { "✓" } else { "○" };
                    let autohide_mark = if config.bar.auto_hide { "✓" } else { "○" };
                    let mostate_mark = if config.mostate.enabled { "✓" } else { "○" };
                    let sound_mark = if config.mostate.sound { "✓" } else { "○" };
                    let visi_mark = if config.companion.enabled { "✓" } else { "○" };
                    let lang_name = velvet_core::i18n::locale_display_name(&config.locale);
                    let lang_code = velvet_core::i18n::normalize_locale(&config.locale).to_ascii_uppercase();
                    title = tr.tr("qs.title").to_string();
                    subtitle = format!("{} {}", snapshot.windows.len(), tr.tr("qs.running"));
                    row_top_y = spec.rect.y + 66.0;
                    let total_wins = snapshot.windows.len();
                    let win_scroll = self.tray_scroll.min(total_wins.saturating_sub(2));
                    for win in snapshot.windows.iter().skip(win_scroll).take(2) {
                        row_defs.push((
                            truncate_label(&win.title, 34),
                            if win.minimized {
                                tr.tr("qs.minimized")
                            } else {
                                tr.tr("qs.active")
                            }
                            .to_string(),
                            self.active_window_id == Some(win.id) && !win.minimized,
                            false,
                            0,
                            BarAction::ActivateWindow(win.id),
                        ));
                    }
                    scrollbar = make_scrollbar(spec.rect, row_top_y, 64.0, win_scroll, 2, total_wins);
                    button_defs = vec![
                        (
                            tr.tr("qs.wifi").to_string(),
                            tr.tr("qs.wifi_sub").to_string(),
                            ButtonIcon::Wifi,
                            true,
                            BarAction::OpenTraySubview(TraySubview::Wifi),
                        ),
                        (
                            tr.tr("qs.bluetooth").to_string(),
                            tr.tr("qs.bluetooth_sub").to_string(),
                            ButtonIcon::Bluetooth,
                            true,
                            BarAction::OpenTraySubview(TraySubview::Bluetooth),
                        ),
                        (
                            format!("^ {}", tr.tr("qs.hidden_icons")),
                            tr.tr("qs.hidden_icons_sub").to_string(),
                            ButtonIcon::Spark,
                            true,
                            BarAction::TogglePanel(OpenPanel::HiddenTray),
                        ),
                        (
                            tr.tr("qs.sound").to_string(),
                            tr.tr("qs.sound_sub").to_string(),
                            if config.mostate.sound {
                                ButtonIcon::SoundOn
                            } else {
                                ButtonIcon::SoundOff
                            },
                            true,
                            BarAction::TogglePanel(OpenPanel::SoundPanel),
                        ),
                        (
                            format!("{autohide_mark} {}", tr.tr("qs.autohide")),
                            "Collapse on open app".to_string(),
                            ButtonIcon::None,
                            config.bar.auto_hide,
                            BarAction::ToggleAutoHide,
                        ),
                        (
                            tr.tr("qs.hide_orb").to_string(),
                            "Tuck to side now".to_string(),
                            ButtonIcon::None,
                            false,
                            BarAction::CollapseToOrb,
                        ),
                        (
                            format!("{}: {layout_label}", tr.tr("qs.layout")),
                            "Click to cycle".to_string(),
                            ButtonIcon::None,
                            true,
                            BarAction::CycleBarLayout,
                        ),
                        (
                            format!("{}: {lang_name}", tr.tr("qs.lang")),
                            format!("{lang_code} · EN / FR / AR"),
                            ButtonIcon::None,
                            config.locale != "en",
                            BarAction::CycleLocale,
                        ),
                        (
                            format!("{autostart_mark} {}", tr.tr("qs.autostart")),
                            "HKCU Run key".to_string(),
                            ButtonIcon::None,
                            snapshot.autostart_enabled,
                            BarAction::ToggleAutostart,
                        ),
                        (
                            format!("{replace_mark} {}", tr.tr("qs.replace_tb")),
                            "Auto-restores on exit".to_string(),
                            ButtonIcon::None,
                            snapshot.taskbar_replaced,
                            BarAction::ToggleReplaceTaskbar,
                        ),
                        (
                            format!("{mostate_mark} {}", tr.tr("qs.mostate")),
                            "Top-center activity".to_string(),
                            ButtonIcon::None,
                            config.mostate.enabled,
                            BarAction::ToggleMoState,
                        ),
                        (
                            format!("{sound_mark} {}", tr.tr("qs.whoosh")),
                            "MoState™ expand audio".to_string(),
                            if config.mostate.sound {
                                ButtonIcon::SoundOn
                            } else {
                                ButtonIcon::SoundOff
                            },
                            config.mostate.sound,
                            BarAction::ToggleMoStateSound,
                        ),
                        (
                            tr.tr("qs.power").to_string(),
                            tr.tr("qs.power_sub").to_string(),
                            ButtonIcon::Power,
                            self.shutdown_timer_secs.is_some(),
                            BarAction::OpenTraySubview(TraySubview::Power),
                        ),
                        (
                            format!("{visi_mark} {}", tr.tr("qs.visi")),
                            tr.tr("qs.visi_sub").to_string(),
                            ButtonIcon::Spark,
                            config.companion.enabled,
                            BarAction::ToggleCompanion,
                        ),
                        (
                            tr.tr("qs.profile").to_string(),
                            tr.tr("qs.profile_sub").to_string(),
                            ButtonIcon::None,
                            !config.profile.name.is_empty() || snapshot.user_avatar.is_some(),
                            BarAction::OpenTraySubview(TraySubview::Profile),
                        ),
                        (
                            tr.tr("qs.exit").to_string(),
                            tr.tr("qs.exit_sub").to_string(),
                            ButtonIcon::Close,
                            false,
                            BarAction::ExitTryMode,
                        ),
                    ];
                }
                TraySubview::Wifi => {
                    title = tr.tr("wifi.title").to_string();
                    let avail_count = snapshot
                        .wifi_networks
                        .iter()
                        .filter(|(_, _, connected)| !*connected)
                        .count();
                    let has_conn = snapshot.wifi_networks.iter().any(|(_, _, connected)| *connected);
                    subtitle = if snapshot.wifi_location_blocked {
                        if has_conn {
                            "Connected · Turn on Location to detect nearby Wi-Fi".to_string()
                        } else {
                            "Turn on Location permission to detect nearby Wi-Fi".to_string()
                        }
                    } else if has_conn {
                        format!("Connected + {avail_count} detected nearby")
                    } else {
                        format!(
                            "{} detected nearby · Click to connect",
                            snapshot.wifi_networks.len()
                        )
                    };
                    row_top_y = spec.rect.y + 68.0;
                    if snapshot.wifi_networks.is_empty() && !snapshot.wifi_location_blocked {
                        row_defs.push((
                            "No nearby Wi-Fi networks detected.".to_string(),
                            "Wi-Fi".to_string(),
                            false,
                            false,
                            0,
                            BarAction::Noop,
                        ));
                    } else {
                        let vis = if snapshot.wifi_location_blocked { 5 } else { 6 };
                        let total_wifi = snapshot.wifi_networks.len();
                        let wifi_scroll = self.tray_scroll.min(total_wifi.saturating_sub(vis));
                        for (ssid, detail, is_connected) in
                            snapshot.wifi_networks.iter().skip(wifi_scroll).take(vis)
                        {
                            row_defs.push((
                                truncate_label(ssid, 28),
                                detail.clone(),
                                *is_connected,
                                false,
                                0,
                                if *is_connected {
                                    BarAction::Noop
                                } else {
                                    BarAction::ConnectWifi(ssid.clone())
                                },
                            ));
                        }
                        scrollbar = make_scrollbar(
                            spec.rect,
                            row_top_y,
                            vis as f32 * 34.0 - 4.0,
                            wifi_scroll,
                            vis,
                            total_wifi,
                        );
                        if snapshot.wifi_location_blocked {
                            row_defs.push((
                                "Enable Location to scan nearby Wi-Fi".to_string(),
                                "Settings".to_string(),
                                false,
                                false,
                                2,
                                BarAction::OpenSystemSetting("ms-settings:privacy-location".to_string()),
                            ));
                        }
                    }
                    button_defs = vec![
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Back,
                            true,
                            BarAction::OpenTraySubview(TraySubview::Overview),
                        ),
                        (
                            "Location".to_string(),
                            "Live scan access".to_string(),
                            ButtonIcon::None,
                            snapshot.wifi_location_blocked,
                            BarAction::OpenSystemSetting("ms-settings:privacy-location".to_string()),
                        ),
                        (
                            "Win Wi-Fi".to_string(),
                            "Full settings".to_string(),
                            ButtonIcon::Wifi,
                            false,
                            BarAction::OpenSystemSetting("ms-settings:network-wifi".to_string()),
                        ),
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Close,
                            false,
                            BarAction::DismissPanels,
                        ),
                    ];
                }
                TraySubview::Bluetooth => {
                    let conn_count = snapshot
                        .bt_devices
                        .iter()
                        .filter(|(_, _, connected)| *connected)
                        .count();
                    let other_count = snapshot.bt_devices.len().saturating_sub(conn_count);
                    title = tr.tr("bt.title").to_string();
                    subtitle = if conn_count > 0 {
                        format!("{conn_count} connected · {other_count} available / paired")
                    } else {
                        format!("{} detected / paired device(s)", snapshot.bt_devices.len())
                    };
                    row_top_y = spec.rect.y + 68.0;
                    if snapshot.bt_devices.is_empty() {
                        row_defs.push((
                            "Scanning nearby Bluetooth…".to_string(),
                            "Scan".to_string(),
                            false,
                            false,
                            0,
                            BarAction::Noop,
                        ));
                    } else {
                        let total_bt = snapshot.bt_devices.len();
                        let bt_scroll = self.tray_scroll.min(total_bt.saturating_sub(7));
                        for (name, detail, is_connected) in snapshot.bt_devices.iter().skip(bt_scroll).take(7)
                        {
                            row_defs.push((
                                truncate_label(name, 30),
                                detail.clone(),
                                *is_connected,
                                false,
                                0,
                                BarAction::OpenSystemSetting("ms-settings:bluetooth".to_string()),
                            ));
                        }
                        scrollbar = make_scrollbar(spec.rect, row_top_y, 234.0, bt_scroll, 7, total_bt);
                    }
                    button_defs = vec![
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Back,
                            true,
                            BarAction::OpenTraySubview(TraySubview::Overview),
                        ),
                        (
                            "Pair / Settings".to_string(),
                            "Windows BT".to_string(),
                            ButtonIcon::Bluetooth,
                            false,
                            BarAction::OpenSystemSetting("ms-settings:bluetooth".to_string()),
                        ),
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Close,
                            false,
                            BarAction::DismissPanels,
                        ),
                    ];
                }
                TraySubview::Power => {
                    title = tr.tr("power.title").to_string();
                    row_top_y = spec.rect.y + 68.0;
                    let hib_badge = if snapshot.hibernate_supported {
                        "Ready"
                    } else {
                        "Disabled"
                    };
                    if let Some(armed) = self.pending_power_action {
                        let (verb, tier, icon) = match armed {
                            PowerAction::Shutdown => ("Turn Off", 3, ButtonIcon::Power),
                            PowerAction::Restart => ("Restart", 3, ButtonIcon::Restart),
                            PowerAction::Hibernate => ("Hibernate", 2, ButtonIcon::Hibernate),
                        };
                        subtitle = format!("Confirm {verb} · Native taskbar restores automatically");
                        row_defs.push((
                            format!("Confirm {verb} Windows now?"),
                            "CONFIRM".to_string(),
                            false,
                            false,
                            tier,
                            BarAction::ConfirmPowerAction(armed),
                        ));
                        row_defs.push((
                            "Turn Off — Shut down Windows cleanly".to_string(),
                            "Power".to_string(),
                            armed == PowerAction::Shutdown,
                            false,
                            0,
                            BarAction::RequestPowerAction(PowerAction::Shutdown),
                        ));
                        row_defs.push((
                            "Restart — Reboot Windows cleanly".to_string(),
                            "Reboot".to_string(),
                            armed == PowerAction::Restart,
                            false,
                            0,
                            BarAction::RequestPowerAction(PowerAction::Restart),
                        ));
                        row_defs.push((
                            "Hibernate — Save RAM to disk & power off".to_string(),
                            hib_badge.to_string(),
                            armed == PowerAction::Hibernate,
                            false,
                            0,
                            BarAction::RequestPowerAction(PowerAction::Hibernate),
                        ));
                        button_defs = vec![
                            (
                                format!("Confirm {verb}"),
                                "Execute now".to_string(),
                                icon,
                                true,
                                BarAction::ConfirmPowerAction(armed),
                            ),
                            (
                                "Cancel".to_string(),
                                "Keep running".to_string(),
                                ButtonIcon::Close,
                                false,
                                BarAction::CancelPowerAction,
                            ),
                            (
                                String::new(),
                                String::new(),
                                ButtonIcon::Back,
                                false,
                                BarAction::OpenTraySubview(TraySubview::Overview),
                            ),
                            (
                                String::new(),
                                String::new(),
                                ButtonIcon::Close,
                                false,
                                BarAction::DismissPanels,
                            ),
                        ];
                    } else {
                        let custom_mins = if self.custom_shutdown_mins == 0 {
                            15
                        } else {
                            self.custom_shutdown_mins
                        };
                        subtitle = if let Some(t) = self.format_shutdown_timer() {
                            format!("Timer active: {t} · Click Cancel to stop")
                        } else {
                            tr.tr("power.subtitle").to_string()
                        };
                        row_defs.push((
                            "Turn Off — Shut down Windows cleanly".to_string(),
                            "Power".to_string(),
                            false,
                            false,
                            0,
                            BarAction::RequestPowerAction(PowerAction::Shutdown),
                        ));
                        row_defs.push((
                            "Restart — Reboot Windows cleanly".to_string(),
                            "Reboot".to_string(),
                            false,
                            false,
                            0,
                            BarAction::RequestPowerAction(PowerAction::Restart),
                        ));
                        row_defs.push((
                            "Hibernate — Save RAM to disk & power off".to_string(),
                            hib_badge.to_string(),
                            false,
                            false,
                            0,
                            BarAction::RequestPowerAction(PowerAction::Hibernate),
                        ));
                        row_defs.push((
                            if let Some(t) = self.format_shutdown_timer() {
                                format!("Shutdown Timer active · {t}")
                            } else {
                                format!("Custom Turn Off Timer: {custom_mins} min")
                            },
                            if self.shutdown_timer_secs.is_some() {
                                "CANCEL".to_string()
                            } else {
                                format!("{custom_mins}m")
                            },
                            self.shutdown_timer_secs.is_some(),
                            false,
                            if self.shutdown_timer_secs.is_some() { 2 } else { 0 },
                            if self.shutdown_timer_secs.is_some() {
                                BarAction::CancelShutdownTimer
                            } else {
                                BarAction::StartCustomShutdownTimer
                            },
                        ));
                        let timer_row_btn = if self.shutdown_timer_secs.is_some() {
                            (
                                "Cancel Timer".to_string(),
                                "Stop countdown".to_string(),
                                ButtonIcon::Close,
                                true,
                                BarAction::CancelShutdownTimer,
                            )
                        } else {
                            (
                                format!("Start {custom_mins}m Off"),
                                "Custom timer".to_string(),
                                ButtonIcon::Power,
                                false,
                                BarAction::StartCustomShutdownTimer,
                            )
                        };
                        button_defs = vec![
                            (
                                tr.tr("power.off").to_string(),
                                tr.tr("power.off_sub").to_string(),
                                ButtonIcon::Power,
                                false,
                                BarAction::RequestPowerAction(PowerAction::Shutdown),
                            ),
                            (
                                tr.tr("power.restart").to_string(),
                                tr.tr("power.restart_sub").to_string(),
                                ButtonIcon::Restart,
                                false,
                                BarAction::RequestPowerAction(PowerAction::Restart),
                            ),
                            (
                                tr.tr("power.hibernate").to_string(),
                                tr.tr("power.hibernate_sub").to_string(),
                                ButtonIcon::Hibernate,
                                false,
                                BarAction::RequestPowerAction(PowerAction::Hibernate),
                            ),
                            timer_row_btn,
                            (
                                "15m Off".to_string(),
                                tr.tr("power.preset_sub").to_string(),
                                ButtonIcon::None,
                                false,
                                BarAction::SetShutdownTimer(15 * 60),
                            ),
                            (
                                "30m Off".to_string(),
                                tr.tr("power.preset_sub").to_string(),
                                ButtonIcon::None,
                                false,
                                BarAction::SetShutdownTimer(30 * 60),
                            ),
                            (
                                "-5m / +5m".to_string(),
                                format!("{custom_mins} min"),
                                ButtonIcon::None,
                                false,
                                BarAction::AdjustCustomShutdown(5),
                            ),
                            (
                                String::new(),
                                String::new(),
                                ButtonIcon::Back,
                                true,
                                BarAction::OpenTraySubview(TraySubview::Overview),
                            ),
                        ];
                    }
                }
                TraySubview::Profile => {
                    let current_name = if !config.profile.name.trim().is_empty() {
                        config.profile.name.trim()
                    } else if !snapshot.user_name.is_empty() {
                        snapshot.user_name.as_str()
                    } else {
                        "User"
                    };
                    title = tr.tr("profile.title").to_string();
                    subtitle = format!("Shown as '{current_name}' · Custom picture & name");
                    header_avatar = snapshot.user_avatar.clone();
                    search_query = Some(self.profile_name_input.clone());
                    row_top_y = spec.rect.y + 106.0;
                    row_defs.push((
                        format!("Display name: {current_name}"),
                        "Active".to_string(),
                        true,
                        false,
                        0,
                        BarAction::Noop,
                    ));
                    row_defs.push((
                        if snapshot.user_avatar.is_some() {
                            "Custom picture loaded".to_string()
                        } else {
                            "No custom picture set yet".to_string()
                        },
                        if snapshot.user_avatar.is_some() {
                            "Custom"
                        } else {
                            "Default"
                        }
                        .to_string(),
                        false,
                        false,
                        0,
                        BarAction::PickProfileAvatar,
                    ));
                    row_defs.push((
                        format!(
                            "Visi Side Companion: {}",
                            if config.companion.enabled { "On" } else { "Off" }
                        ),
                        "Toggle".to_string(),
                        config.companion.enabled,
                        false,
                        0,
                        BarAction::ToggleCompanion,
                    ));
                    button_defs = vec![
                        (
                            "Save Name".to_string(),
                            "Enter".to_string(),
                            ButtonIcon::Send,
                            !self.profile_name_input.trim().is_empty(),
                            BarAction::SaveProfileName,
                        ),
                        (
                            "Choose Picture".to_string(),
                            "PNG / JPG / WebP".to_string(),
                            ButtonIcon::Spark,
                            false,
                            BarAction::PickProfileAvatar,
                        ),
                        (
                            "Clear Picture".to_string(),
                            "Reset avatar".to_string(),
                            ButtonIcon::Close,
                            false,
                            BarAction::ClearProfileAvatar,
                        ),
                        (
                            format!("Visi: {}", if config.companion.enabled { "ON" } else { "OFF" }),
                            "Optional toggle".to_string(),
                            ButtonIcon::None,
                            config.companion.enabled,
                            BarAction::ToggleCompanion,
                        ),
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Back,
                            true,
                            BarAction::OpenTraySubview(TraySubview::Overview),
                        ),
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Close,
                            false,
                            BarAction::DismissPanels,
                        ),
                    ];
                }
            },
            OpenPanel::AllApps => {
                const COLS: usize = 4;
                const VIS_ROWS: usize = 3;
                let pad = 16.0_f32;
                let inner_w = (spec.rect.w - pad * 2.0).max(160.0);
                let gap = 10.0_f32;
                title = tr.tr("allapps.title").to_string();
                search_query = Some(self.apps_filter.clone());

                let q = self.apps_filter.trim().to_ascii_lowercase();
                let mut filtered: Vec<&InstalledApp> = snapshot
                    .installed_apps
                    .iter()
                    .filter(|a| q.is_empty() || a.name.to_ascii_lowercase().contains(&q))
                    .collect();
                filtered.sort_by(|a, b| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                        .then_with(|| a.name.cmp(&b.name))
                });

                let total_items = filtered.len();
                let total_rows = total_items.div_ceil(COLS).max(1);
                let max_scroll = total_rows.saturating_sub(VIS_ROWS);
                let scroll_row = self.apps_scroll_row.min(max_scroll);
                let end_row = (scroll_row + VIS_ROWS).min(total_rows);
                let page_slice: Vec<&InstalledApp> = filtered
                    .into_iter()
                    .skip(scroll_row * COLS)
                    .take(COLS * VIS_ROWS)
                    .collect();

                let first_letter = |name: &str| -> char {
                    name.chars()
                        .next()
                        .filter(|c| c.is_ascii_alphanumeric())
                        .map_or('#', |c| c.to_ascii_uppercase())
                };
                subtitle = if snapshot.installed_apps.is_empty() {
                    "Indexing installed Windows, Store & Desktop apps…".to_string()
                } else if total_items == 0 {
                    format!("No installed apps match '{}'", self.apps_filter.trim())
                } else {
                    let lo = first_letter(page_slice[0].name.as_str());
                    let hi = first_letter(page_slice[page_slice.len() - 1].name.as_str());
                    let range = if lo == hi {
                        format!("{lo}")
                    } else {
                        format!("{lo}–{hi}")
                    };
                    if max_scroll > 0 {
                        format!(
                            "{total_items} installed apps · A–Z ({range}) · Rows {}–{}/{total_rows}",
                            scroll_row + 1,
                            end_row
                        )
                    } else {
                        format!("{total_items} installed apps · A–Z ({range})")
                    }
                };

                let tile_w = ((inner_w - gap * (COLS - 1) as f32) / COLS as f32).max(80.0);
                let tile_h = 90.0_f32;
                for (idx, app) in page_slice.into_iter().enumerate() {
                    let col = idx % COLS;
                    let row = idx / COLS;
                    let tx = spec.rect.x + pad + col as f32 * (tile_w + gap);
                    let ty = spec.rect.y + 114.0 + row as f32 * (tile_h + gap);
                    let letter = first_letter(&app.name);
                    let icon = snapshot
                        .app_icons
                        .iter()
                        .find(|(k, _)| k == &app.launch_target)
                        .map(|(_, bmp)| bmp.clone());
                    let action = BarAction::LaunchInstalledApp(app.launch_target.clone());
                    let is_hov = self.hovered_action.as_ref() == Some(&action);
                    let is_press = self.pressed_action.as_ref() == Some(&action);
                    tiles.push(PanelTile {
                        spec: SquircleSpec::new(Rect::new(tx, ty, tile_w, tile_h), 16.0, 0.70),
                        kind: TileKind::App,
                        title: truncate_label(&app.name, 16),
                        subtitle: format!("{letter} · {}", app.source),
                        ext_badge: letter.to_string(),
                        usage_ratio: None,
                        icon,
                        hovered: is_hov,
                        pressed: is_press,
                        action,
                    });
                }
                scrollbar = make_scrollbar(
                    spec.rect,
                    spec.rect.y + 114.0,
                    290.0,
                    scroll_row,
                    VIS_ROWS,
                    total_rows,
                );

                let mid_btn = if !self.apps_filter.is_empty() {
                    (
                        "Clear".to_string(),
                        "Reset filter".to_string(),
                        ButtonIcon::None,
                        true,
                        BarAction::ClearAppsFilter,
                    )
                } else {
                    (
                        "This PC".to_string(),
                        "File Explorer".to_string(),
                        ButtonIcon::Drives,
                        false,
                        BarAction::TogglePanel(OpenPanel::ExplorerPanel),
                    )
                };
                button_defs = vec![
                    (
                        String::new(),
                        String::new(),
                        ButtonIcon::PagePrev,
                        scroll_row > 0,
                        BarAction::AppsPrevPage,
                    ),
                    (
                        String::new(),
                        String::new(),
                        ButtonIcon::PageNext,
                        scroll_row < max_scroll,
                        BarAction::AppsNextPage,
                    ),
                    mid_btn,
                    (
                        String::new(),
                        String::new(),
                        ButtonIcon::Close,
                        false,
                        BarAction::DismissPanels,
                    ),
                ];
            }
            OpenPanel::WeatherCard => {
                title = format!("{} · {}", snapshot.weather_city, snapshot.weather_badge);
                subtitle = snapshot.weather_detail.clone();
                button_defs = vec![
                    (
                        "Refresh Online".to_string(),
                        "Open-Meteo HTTPS".to_string(),
                        ButtonIcon::None,
                        false,
                        BarAction::RefreshWeatherOnline,
                    ),
                    (
                        "Open in Browser".to_string(),
                        "Full forecast".to_string(),
                        ButtonIcon::None,
                        snapshot.weather_source_url.is_some(),
                        BarAction::OpenWeatherBrowser,
                    ),
                ];
            }
            OpenPanel::AiChat => {
                title = tr.tr("ai.title").to_string();
                subtitle = if snapshot.ai_busy {
                    "Qwen3-1.7B thinking locally (127.0.0.1 loopback)…".to_string()
                } else if snapshot.ai_ready {
                    "Qwen3-1.7B Q4_K_M · BETA · Offline loopback · Type & press Enter".to_string()
                } else {
                    "BETA · AI not installed (Rust watcher still active) · Run setup-ai.ps1".to_string()
                };
                search_query = Some(self.chat_input.clone());
                row_top_y = spec.rect.y + 106.0;
                if snapshot.ai_chat_messages.is_empty() {
                    row_defs.push((
                        "Try: open Steam · read Desktop\\note.txt · write Hi to Desktop\\doc.docx"
                            .to_string(),
                        "Qwen3".to_string(),
                        false,
                        false,
                        0,
                        BarAction::Noop,
                    ));
                    row_defs.push((
                        "Opens pics/docs/apps directly. Protected: secrets, raw shells & OS writes."
                            .to_string(),
                        String::new(),
                        false,
                        false,
                        0,
                        BarAction::Noop,
                    ));
                } else {
                    let max_rows = if snapshot.ai_pending_action.is_some() {
                        7
                    } else {
                        8
                    };
                    let all_lines = wrap_chat_lines(&snapshot.ai_chat_messages, 66);
                    let total_lines = all_lines.len();
                    let clamped_scroll = self.chat_scroll.min(total_lines.saturating_sub(max_rows));
                    let end = total_lines.saturating_sub(clamped_scroll);
                    let start = end.saturating_sub(max_rows);
                    for (line, badge, is_user) in all_lines.into_iter().skip(start).take(end - start) {
                        row_defs.push((line, badge, is_user, false, 0, BarAction::Noop));
                    }
                    scrollbar = make_scrollbar(
                        spec.rect,
                        row_top_y,
                        max_rows as f32 * 34.0 - 4.0,
                        start,
                        max_rows,
                        total_lines,
                    );
                }
                if let Some(pending) = &snapshot.ai_pending_action {
                    row_defs.push((
                        format!("Approve? {pending}"),
                        "CONFIRM".to_string(),
                        false,
                        false,
                        2,
                        BarAction::ApproveBotAction,
                    ));
                    button_defs = vec![
                        (
                            "Approve".to_string(),
                            "Run action".to_string(),
                            ButtonIcon::Send,
                            true,
                            BarAction::ApproveBotAction,
                        ),
                        (
                            "Cancel".to_string(),
                            "Reject".to_string(),
                            ButtonIcon::Close,
                            false,
                            BarAction::CancelBotAction,
                        ),
                        (
                            "Clear".to_string(),
                            "Reset chat".to_string(),
                            ButtonIcon::None,
                            false,
                            BarAction::ClearAiChat,
                        ),
                        (
                            "Unload AI".to_string(),
                            "Free VRAM".to_string(),
                            ButtonIcon::None,
                            false,
                            BarAction::UnloadAi,
                        ),
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Close,
                            false,
                            BarAction::DismissPanels,
                        ),
                    ];
                } else {
                    button_defs = vec![
                        (
                            "Send".to_string(),
                            "Enter".to_string(),
                            ButtonIcon::Send,
                            !self.chat_input.trim().is_empty(),
                            BarAction::SendAiChat,
                        ),
                        (
                            "Explain PC".to_string(),
                            "Latest alert".to_string(),
                            ButtonIcon::Spark,
                            false,
                            BarAction::ExplainLatestAlert,
                        ),
                        (
                            "Clear".to_string(),
                            "Reset chat".to_string(),
                            ButtonIcon::None,
                            false,
                            BarAction::ClearAiChat,
                        ),
                        (
                            "Unload AI".to_string(),
                            "Free VRAM".to_string(),
                            ButtonIcon::None,
                            false,
                            BarAction::UnloadAi,
                        ),
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Close,
                            false,
                            BarAction::DismissPanels,
                        ),
                    ];
                }
            }
            OpenPanel::MoState => {
                let sound_icon = if config.mostate.sound {
                    ButtonIcon::SoundOn
                } else {
                    ButtonIcon::SoundOff
                };
                if let Some(media) = &snapshot.media {
                    let source_label = match media.source_kind {
                        MediaSourceKind::YouTube => "YouTube",
                        MediaSourceKind::Spotify => "Spotify",
                        _ => "Media",
                    };
                    let state_word = if media.is_playing { "Playing" } else { "Paused" };
                    title = format!("MoState™ · {source_label}");
                    subtitle = format!(
                        "{state_word} · {} · Adaptable media controls",
                        if media.source_app.is_empty() {
                            source_label
                        } else {
                            media.source_app.as_str()
                        }
                    );
                    row_top_y = spec.rect.y + 68.0;
                    row_defs.push((
                        truncate_label(&media.title, 48),
                        state_word.to_string(),
                        media.is_playing,
                        false,
                        0,
                        BarAction::MediaPlayPause,
                    ));
                    row_defs.push((
                        if media.artist.is_empty() {
                            format!("Source: {source_label}")
                        } else {
                            truncate_label(&media.artist, 48)
                        },
                        source_label.to_string(),
                        false,
                        false,
                        0,
                        BarAction::Noop,
                    ));
                    button_defs = vec![
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Prev,
                            false,
                            BarAction::MediaPrev,
                        ),
                        (
                            String::new(),
                            String::new(),
                            if media.is_playing {
                                ButtonIcon::Pause
                            } else {
                                ButtonIcon::Play
                            },
                            media.is_playing,
                            BarAction::MediaPlayPause,
                        ),
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Next,
                            false,
                            BarAction::MediaNext,
                        ),
                        (
                            String::new(),
                            String::new(),
                            sound_icon,
                            config.mostate.sound,
                            BarAction::ToggleMoStateSound,
                        ),
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Close,
                            false,
                            BarAction::DismissPanels,
                        ),
                    ];
                } else {
                    title = "MoState™".to_string();
                    subtitle = if snapshot.ai_ready {
                        "Adaptive Dynamic Island · Qwen3 & Watcher ready".to_string()
                    } else {
                        "Adaptive Dynamic Island · Watcher active".to_string()
                    };
                    stats = vec![
                        PanelStatRow {
                            label: "CPU".to_string(),
                            value: format!("{:.0}%", snapshot.system.cpu_total_percent),
                            fill_ratio: (snapshot.system.cpu_total_percent / 100.0).clamp(0.0, 1.0),
                        },
                        PanelStatRow {
                            label: "Memory".to_string(),
                            value: format!("{used_gib:.1} / {total_gib:.1} GiB"),
                            fill_ratio: (ram_pct / 100.0).clamp(0.0, 1.0),
                        },
                    ];
                    button_defs = vec![
                        (
                            "5m Focus".to_string(),
                            "Short sprint".to_string(),
                            ButtonIcon::None,
                            false,
                            BarAction::StartFocusTimer(300),
                        ),
                        (
                            "25m Focus".to_string(),
                            "Deep work".to_string(),
                            ButtonIcon::None,
                            false,
                            BarAction::StartFocusTimer(1500),
                        ),
                        (
                            "Qwen3 AI".to_string(),
                            if snapshot.ai_ready {
                                "Open chat"
                            } else {
                                "Install AI"
                            }
                            .to_string(),
                            ButtonIcon::Spark,
                            snapshot.ai_ready,
                            BarAction::TogglePanel(OpenPanel::AiChat),
                        ),
                        (
                            String::new(),
                            String::new(),
                            sound_icon,
                            config.mostate.sound,
                            BarAction::ToggleMoStateSound,
                        ),
                        (
                            String::new(),
                            String::new(),
                            ButtonIcon::Close,
                            false,
                            BarAction::DismissPanels,
                        ),
                    ];
                }
            }
            OpenPanel::ClockCalendar => {
                title = snapshot.clock_time.clone();
                subtitle = snapshot.clock_date.clone();
                button_defs = vec![
                    (
                        "25m Focus".to_string(),
                        "Start timer".to_string(),
                        ButtonIcon::None,
                        false,
                        BarAction::StartFocusTimer(1500),
                    ),
                    (
                        String::new(),
                        String::new(),
                        ButtonIcon::Close,
                        false,
                        BarAction::DismissPanels,
                    ),
                ];
            }
        }

        let rows = layout_panel_rows(spec.rect, row_top_y, row_defs, &self.hovered_action);
        let buttons =
            layout_panel_buttons(spec.rect, button_defs, &self.hovered_action, &self.pressed_action);

        FloatingPanel {
            kind,
            spec,
            title,
            subtitle,
            rtl,
            header_avatar,
            search_query,
            sparklines,
            stats,
            rows,
            tiles,
            buttons,
            scrollbar,
        }
    }
}

fn make_scrollbar(
    panel_rect: Rect,
    start_y: f32,
    height: f32,
    offset: usize,
    visible: usize,
    total: usize,
) -> Option<PanelScrollbar> {
    if total <= visible || visible == 0 || height < 24.0 {
        return None;
    }
    let track = Rect::new(panel_rect.right() - 10.5, start_y, 5.0, height);
    let thumb_ratio = (visible as f32 / total as f32).clamp(0.12, 1.0);
    let max_offset = total.saturating_sub(visible);
    let offset_ratio = if max_offset == 0 {
        0.0
    } else {
        (offset as f32 / max_offset as f32).clamp(0.0, 1.0)
    };
    Some(PanelScrollbar {
        track,
        thumb_ratio,
        offset_ratio,
    })
}

fn scrollbar_hit_permille(sb: &PanelScrollbar, pt: Point) -> Option<u16> {
    let hit = Rect::new(sb.track.x - 5.0, sb.track.y, sb.track.w + 10.0, sb.track.h);
    if !hit.contains_point(pt) {
        return None;
    }
    let ratio = ((pt.y - sb.track.y) / sb.track.h.max(1.0)).clamp(0.0, 1.0);
    Some((ratio * 1000.0).round() as u16)
}

fn layout_panel_rows(
    panel_rect: Rect,
    start_y: f32,
    defs: Vec<(String, String, bool, bool, u8, BarAction)>,
    hovered: &Option<BarAction>,
) -> Vec<PanelListRow> {
    let pad = 16.0_f32;
    let row_h = 30.0_f32;
    let gap = 4.0_f32;
    let row_w = (panel_rect.w - pad * 2.0).max(80.0);
    let mut y = start_y;

    defs.into_iter()
        .map(|(title, badge, selected, danger, alert_tier, action)| {
            let is_hov = hovered.as_ref() == Some(&action);
            let row = PanelListRow {
                spec: SquircleSpec::new(Rect::new(panel_rect.x + pad, y, row_w, row_h), 10.0, 0.6),
                title,
                badge,
                selected,
                hovered: is_hov,
                danger,
                alert_tier,
                action,
            };
            y += row_h + gap;
            row
        })
        .collect()
}

fn friendly_folder_title(path: &str, drives: &[DriveInfo]) -> String {
    if let Some(d) = drives.iter().find(|d| {
        d.root
            .to_string_lossy()
            .trim_end_matches('\\')
            .eq_ignore_ascii_case(path.trim_end_matches('\\'))
    }) {
        return format!("{} ({}:)", d.label, d.letter);
    }
    let trimmed = path.trim_end_matches('\\');
    trimmed
        .rsplit('\\')
        .next()
        .filter(|s| !s.is_empty())
        .map_or_else(|| path.to_string(), |s| truncate_label(s, 28))
}

fn classify_file_tile(entry: &FileEntry) -> (TileKind, String) {
    if entry.is_dir {
        return (TileKind::Folder, String::new());
    }
    let ext = entry
        .path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let badge: String = ext.to_ascii_uppercase().chars().take(4).collect();
    let kind = match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg" | "ico" | "heic" => TileKind::Image,
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" => TileKind::Video,
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" => TileKind::Audio,
        "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "iso" => TileKind::Archive,
        "exe" | "msi" | "appx" | "msix" | "lnk" | "bat" | "cmd" => TileKind::App,
        _ => TileKind::Document,
    };
    (kind, badge)
}

fn layout_panel_buttons(
    panel_rect: Rect,
    defs: Vec<(String, String, ButtonIcon, bool, BarAction)>,
    hovered: &Option<BarAction>,
    pressed: &Option<BarAction>,
) -> Vec<PanelButton> {
    if defs.is_empty() {
        return Vec::new();
    }
    let cols = if panel_rect.w >= 520.0 {
        defs.len().clamp(2, 5)
    } else {
        2_usize
    };
    let rows = defs.len().div_ceil(cols);
    let pad = 16.0_f32;
    let gap = if rows >= 8 { 6.0_f32 } else { 8.0_f32 };
    let btn_h = if rows >= 8 { 37.0_f32 } else { 44.0_f32 };
    let total_h = rows as f32 * btn_h + rows.saturating_sub(1) as f32 * gap;
    let start_y = panel_rect.bottom() - pad - total_h;
    let btn_w = ((panel_rect.w - pad * 2.0 - gap * cols.saturating_sub(1) as f32) / cols as f32).max(80.0);

    defs.into_iter()
        .enumerate()
        .map(|(idx, (label, detail, icon, active, action))| {
            let col = idx % cols;
            let row = idx / cols;
            let x = panel_rect.x + pad + col as f32 * (btn_w + gap);
            let y = start_y + row as f32 * (btn_h + gap);
            let is_hov = hovered.as_ref() == Some(&action);
            let is_press = pressed.as_ref() == Some(&action);
            PanelButton {
                spec: SquircleSpec::new(Rect::new(x, y, btn_w, btn_h), 14.0, 0.65),
                label,
                detail,
                icon,
                active,
                hovered: is_hov,
                pressed: is_press,
                action,
            }
        })
        .collect()
}

fn build_window_chips(
    island: SquircleSpec,
    windows: &[WindowSummary],
    window_icons: &[(u64, std::sync::Arc<velvet_core::models::IconBitmap>)],
    active_window_id: Option<u64>,
    hovered: Option<&BarAction>,
) -> Vec<BarChip> {
    let shown = windows.iter().take(8).collect::<Vec<_>>();
    if shown.is_empty() {
        return Vec::new();
    }
    let pad_x = 8.0_f32;
    let pad_y = 7.0_f32;
    let gap = 6.0_f32;
    let chip_h = (island.rect.h - pad_y * 2.0).max(20.0);
    let avail_w = (island.rect.w - pad_x * 2.0 - gap * shown.len().saturating_sub(1) as f32).max(24.0);
    let chip_w = (avail_w / shown.len() as f32).min(34.0);
    let total_w = chip_w * shown.len() as f32 + gap * shown.len().saturating_sub(1) as f32;
    let mut x = island.rect.x + (island.rect.w - total_w) * 0.5;
    let y = island.rect.y + pad_y;

    shown
        .into_iter()
        .map(|win| {
            let action = BarAction::ActivateWindow(win.id);
            let icon = window_icons
                .iter()
                .find(|(id, _)| *id == win.id)
                .map(|(_, bmp)| bmp.clone());
            let chip = BarChip {
                rect: Rect::new(x, y, chip_w, chip_h),
                radius: (chip_h * 0.34).clamp(8.0, 12.0),
                label: String::new(),
                app_id: win.app_id.clone(),
                icon,
                active: active_window_id == Some(win.id) && !win.minimized,
                hovered: hovered == Some(&action),
                action,
                secondary_action: Some(BarAction::MinimizeWindow(win.id)),
            };
            x += chip_w + gap;
            chip
        })
        .collect()
}

fn friendly_activity_title(title: &str) -> String {
    let low = title.to_ascii_lowercase();
    if low.contains("youtube") {
        let cleaned = title
            .replace(" - YouTube", "")
            .replace(" - Google Chrome", "")
            .replace(" - Microsoft Edge", "");
        format!("YouTube · {}", cleaned.trim())
    } else if low.contains("spotify") {
        format!("Spotify · {}", title.trim())
    } else {
        title.trim().to_string()
    }
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    let prefix: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{prefix}…")
}

fn wrap_chat_lines(messages: &[(bool, String)], max_chars: usize) -> Vec<(String, String, bool)> {
    let mut lines = Vec::new();
    for (is_user, text) in messages {
        let mut current = String::new();
        let mut first = true;
        for word in text.split_whitespace() {
            let next_len = if current.is_empty() {
                word.chars().count()
            } else {
                current.chars().count() + 1 + word.chars().count()
            };
            if next_len > max_chars && !current.is_empty() {
                let badge = if first {
                    first = false;
                    if *is_user { "You" } else { "Qwen3" }
                } else {
                    ""
                };
                lines.push((std::mem::take(&mut current), badge.to_string(), *is_user));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        if !current.is_empty() {
            let badge = if first {
                if *is_user { "You" } else { "Qwen3" }
            } else {
                ""
            };
            lines.push((current, badge.to_string(), *is_user));
        }
    }
    lines
}

fn island_primary_action(kind: BarIslandKind) -> BarAction {
    match kind {
        BarIslandKind::Start => BarAction::TogglePanel(OpenPanel::StartHub),
        BarIslandKind::AiChat => BarAction::TogglePanel(OpenPanel::AiChat),
        BarIslandKind::AllApps => BarAction::TogglePanel(OpenPanel::AllApps),
        BarIslandKind::Apps => BarAction::DismissPanels,
        BarIslandKind::Pill => BarAction::TogglePanel(OpenPanel::PillHome),
        BarIslandKind::Weather => BarAction::TogglePanel(OpenPanel::WeatherCard),
        BarIslandKind::SystemStats => BarAction::TogglePanel(OpenPanel::SystemMonitor),
        BarIslandKind::HiddenTray => BarAction::TogglePanel(OpenPanel::HiddenTray),
        BarIslandKind::Sound => BarAction::TogglePanel(OpenPanel::SoundPanel),
        BarIslandKind::QuickSettings => BarAction::TogglePanel(OpenPanel::QuickSettings),
        BarIslandKind::Lang => BarAction::CycleLocale,
        BarIslandKind::Clock => BarAction::TogglePanel(OpenPanel::ClockCalendar),
        BarIslandKind::MoState => BarAction::TogglePanel(OpenPanel::MoState),
    }
}

fn panel_for_island(kind: BarIslandKind) -> Option<OpenPanel> {
    match kind {
        BarIslandKind::Start => Some(OpenPanel::StartHub),
        BarIslandKind::AiChat => Some(OpenPanel::AiChat),
        BarIslandKind::AllApps => Some(OpenPanel::AllApps),
        BarIslandKind::Apps => None,
        BarIslandKind::Pill => Some(OpenPanel::PillHome),
        BarIslandKind::Weather => Some(OpenPanel::WeatherCard),
        BarIslandKind::SystemStats => Some(OpenPanel::SystemMonitor),
        BarIslandKind::HiddenTray => Some(OpenPanel::HiddenTray),
        BarIslandKind::Sound => Some(OpenPanel::SoundPanel),
        BarIslandKind::QuickSettings => Some(OpenPanel::QuickSettings),
        BarIslandKind::Lang => None,
        BarIslandKind::Clock => Some(OpenPanel::ClockCalendar),
        BarIslandKind::MoState => Some(OpenPanel::MoState),
    }
}

fn island_for_panel(panel: OpenPanel) -> BarIslandKind {
    match panel {
        OpenPanel::PillHome => BarIslandKind::Pill,
        OpenPanel::StartHub => BarIslandKind::Start,
        OpenPanel::AiChat => BarIslandKind::AiChat,
        OpenPanel::AllApps => BarIslandKind::AllApps,
        OpenPanel::WeatherCard => BarIslandKind::Weather,
        OpenPanel::SystemMonitor => BarIslandKind::SystemStats,
        OpenPanel::ExplorerPanel => BarIslandKind::Apps,
        OpenPanel::HiddenTray => BarIslandKind::HiddenTray,
        OpenPanel::SoundPanel => BarIslandKind::Sound,
        OpenPanel::QuickSettings => BarIslandKind::QuickSettings,
        OpenPanel::ClockCalendar => BarIslandKind::Clock,
        OpenPanel::MoState => BarIslandKind::MoState,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_monitor() -> MonitorInfo {
        MonitorInfo {
            id: "DISPLAY1".to_string(),
            bounds: Rect::new(0.0, 0.0, 1920.0, 1080.0),
            work_area: Rect::new(0.0, 0.0, 1920.0, 1032.0),
            scale_factor: 1.0,
            primary: true,
        }
    }

    fn sample_snapshot() -> BarSnapshot {
        BarSnapshot {
            windows: vec![
                WindowSummary {
                    id: 101,
                    pid: 500,
                    title: "Editor".to_string(),
                    app_id: "code".to_string(),
                    monitor_id: "DISPLAY1".to_string(),
                    minimized: false,
                    elevated: false,
                    exe_path: None,
                },
                WindowSummary {
                    id: 202,
                    pid: 600,
                    title: "Browser".to_string(),
                    app_id: "chrome".to_string(),
                    monitor_id: "DISPLAY1".to_string(),
                    minimized: false,
                    elevated: false,
                    exe_path: None,
                },
            ],
            system: SystemSnapshot {
                timestamp_unix: 1,
                cpu_total_percent: 23.0,
                memory_used_bytes: 8 * 1_073_741_824,
                memory_total_bytes: 16 * 1_073_741_824,
                disk_bps: 0,
                network_bps: 0,
                gpu_percent: 0.0,
            },
            process_count: 142,
            cpu_history: vec![0.1, 0.25, 0.23],
            ram_history: vec![0.48, 0.50, 0.50],
            weather_badge: "21°C".to_string(),
            weather_city: "Local Preview".to_string(),
            weather_detail: "Partly Cloudy · Humidity 48%".to_string(),
            clock_time: "21:15".to_string(),
            clock_date: "Sun, Dec 27".to_string(),
            ..BarSnapshot::default()
        }
    }

    #[test]
    fn toggle_pill_opens_floating_panel_above_bar_within_work_area() {
        let mut cfg = Config::default();
        let m = sample_monitor();
        let snap = sample_snapshot();
        let mut ctrl = BarController::new();

        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::PillHome)));
        let scene = ctrl.build_scene(&cfg, &m, &snap);
        assert!(scene.visible);
        let panel = scene.panel.expect("pill home panel should be open");
        assert!(m.work_area.contains_rect(&panel.spec.rect));
        let pill = scene
            .islands
            .iter()
            .find(|i| i.kind == BarIslandKind::Pill)
            .unwrap();
        assert!(panel.spec.rect.bottom() < pill.spec.rect.y);
    }

    #[test]
    fn hit_test_matches_window_chip_and_panel_buttons() {
        let mut cfg = Config::default();
        let m = sample_monitor();
        let snap = sample_snapshot();
        let mut ctrl = BarController::new();
        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::QuickSettings));
        let scene = ctrl.build_scene(&cfg, &m, &snap);

        let apps = scene
            .islands
            .iter()
            .find(|i| i.kind == BarIslandKind::Apps)
            .unwrap();
        assert!(apps.chips.iter().all(|c| c.label.is_empty()));
        assert_eq!(apps.chips[0].app_id, "code");
        assert_eq!(apps.chips[1].app_id, "chrome");
        let chip = &apps.chips[0];
        let hit = scene.hit_test(chip.rect.center()).expect("chip hit");
        assert_eq!(hit.1, BarAction::ActivateWindow(101));
        assert_eq!(hit.2, Some(BarAction::MinimizeWindow(101)));

        let panel = scene.panel.as_ref().unwrap();
        let btn = &panel.buttons[0];
        let hit_btn = scene.hit_test(btn.spec.rect.center()).expect("button hit");
        assert_eq!(hit_btn.1, BarAction::OpenTraySubview(TraySubview::Wifi));
        let hidden_btn = panel
            .buttons
            .iter()
            .find(|b| b.action == BarAction::TogglePanel(OpenPanel::HiddenTray))
            .expect("hidden icons button");
        assert_eq!(
            scene.hit_test(hidden_btn.spec.rect.center()).map(|h| h.1),
            Some(BarAction::TogglePanel(OpenPanel::HiddenTray))
        );
        let sound_btn = panel
            .buttons
            .iter()
            .find(|b| b.action == BarAction::TogglePanel(OpenPanel::SoundPanel))
            .expect("sound button");
        assert_eq!(
            scene.hit_test(sound_btn.spec.rect.center()).map(|h| h.1),
            Some(BarAction::TogglePanel(OpenPanel::SoundPanel))
        );
        let cycle_btn = panel
            .buttons
            .iter()
            .find(|b| b.action == BarAction::CycleBarLayout)
            .expect("cycle layout button");
        let hit_cycle = scene.hit_test(cycle_btn.spec.rect.center()).expect("cycle hit");
        assert_eq!(hit_cycle.1, BarAction::CycleBarLayout);
    }

    #[test]
    fn hidden_tray_and_sound_bar_buttons_open_dedicated_flyouts() {
        let cfg = Config::default();
        let monitor = sample_monitor();
        let snap = BarSnapshot {
            hidden_tray_apps: vec![
                (
                    "Windows Security".to_string(),
                    "defender".to_string(),
                    "windowsdefender:".to_string(),
                    "Protection".to_string(),
                    None,
                ),
                (
                    "Steam".to_string(),
                    "steam".to_string(),
                    "steam://open/main".to_string(),
                    "Gaming".to_string(),
                    None,
                ),
                (
                    "Epic Games".to_string(),
                    "epic".to_string(),
                    "com.epicgames.launcher://".to_string(),
                    "Launcher".to_string(),
                    None,
                ),
            ],
            ..BarSnapshot::default()
        };
        let mut ctrl = BarController::new();
        let base_scene = ctrl.build_scene(&cfg, &monitor, &snap);
        let tray_island = base_scene
            .islands
            .iter()
            .find(|i| i.kind == BarIslandKind::HiddenTray)
            .expect("HiddenTray island on bar");
        assert_eq!(tray_island.action, BarAction::TogglePanel(OpenPanel::HiddenTray));
        let sound_island = base_scene
            .islands
            .iter()
            .find(|i| i.kind == BarIslandKind::Sound)
            .expect("Sound island on bar");
        assert_eq!(sound_island.action, BarAction::TogglePanel(OpenPanel::SoundPanel));

        let mut cfg_mut = cfg.clone();
        assert!(ctrl.apply_local_action(&mut cfg_mut, &BarAction::TogglePanel(OpenPanel::HiddenTray)));
        let tray_scene = ctrl.build_scene(&cfg_mut, &monitor, &snap);
        let tray_panel = tray_scene.panel.as_ref().expect("hidden tray panel");
        assert_eq!(tray_panel.tiles.len(), 3);
        assert!(tray_panel.tiles.iter().all(|t| t.spec.rect.h >= 88.0));
        assert!(tray_panel.tiles.iter().any(|t| t.ext_badge == "defender"
            && t.action == BarAction::OpenSystemSetting("windowsdefender:".to_string())));
        assert!(tray_panel.tiles.iter().any(|t| t.ext_badge == "steam"));
        assert!(tray_panel.tiles.iter().any(|t| t.ext_badge == "epic"));

        assert!(ctrl.apply_local_action(&mut cfg_mut, &BarAction::TogglePanel(OpenPanel::SoundPanel)));
        let sound_scene = ctrl.build_scene(&cfg_mut, &monitor, &snap);
        let sound_panel = sound_scene.panel.as_ref().expect("sound panel");
        for expected in [
            BarAction::ToggleSystemMute,
            BarAction::VolumeDown,
            BarAction::VolumeUp,
            BarAction::OpenSystemSetting("ms-settings:sound".to_string()),
        ] {
            assert!(
                sound_panel.buttons.iter().any(|b| b.action == expected),
                "missing sound action {expected:?}"
            );
        }
    }

    #[test]
    fn quick_settings_cycles_layout_and_toggles_theme() {
        let mut cfg = Config::default();
        assert_eq!(cfg.bar.layout, BarLayout::Continuous);
        let mut ctrl = BarController::new();
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::CycleBarLayout));
        assert_eq!(cfg.bar.layout, BarLayout::FloatingIslands);
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::CycleBarLayout));
        assert_eq!(cfg.bar.layout, BarLayout::FullWidth);
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::CycleBarLayout));
        assert_eq!(cfg.bar.layout, BarLayout::LeftAligned);
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::CycleBarLayout));
        assert_eq!(cfg.bar.layout, BarLayout::Continuous);
        // Dark mode is enforced: ToggleTheme never switches to Light mode and coerces Light -> Dark.
        assert!(!ctrl.apply_local_action(&mut cfg, &BarAction::ToggleTheme));
        assert_eq!(cfg.theme, ThemeMode::Dark);
        cfg.theme = ThemeMode::Light;
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::ToggleTheme));
        assert_eq!(cfg.theme, ThemeMode::Dark);
        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::QuickSettings));
        let panel = ctrl
            .build_scene(&cfg, &sample_monitor(), &sample_snapshot())
            .panel
            .expect("qs panel");
        assert!(
            panel.buttons.iter().all(|b| b.action != BarAction::ToggleTheme),
            "light/theme toggle button must be removed from Quick Settings"
        );
    }

    #[test]
    fn search_keyboard_input_updates_query_and_selection() {
        let mut cfg = Config::default();
        let mut ctrl = BarController::new();
        assert!(!ctrl.on_char('a'));
        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::StartHub));
        assert!(ctrl.wants_keyboard());
        assert!(ctrl.on_char('t'));
        assert!(ctrl.on_char('m'));
        assert_eq!(ctrl.search_query, "tm");
        assert!(ctrl.on_arrow(true, 4));
        assert_eq!(ctrl.search_selected, 1);
        assert!(ctrl.on_backspace());
        assert_eq!(ctrl.search_query, "t");
    }

    #[test]
    fn focus_timer_ticks_and_formats_pill_text() {
        let mut cfg = Config::default();
        let mut ctrl = BarController::new();
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::StartFocusTimer(2)));
        assert_eq!(ctrl.format_timer().as_deref(), Some("Focus 00:02"));
        assert!(ctrl.on_tick_1s());
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::TogglePauseTimer));
        assert!(!ctrl.on_tick_1s());
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::TogglePauseTimer));
        assert!(ctrl.on_tick_1s());
        assert_eq!(ctrl.format_timer(), None);
    }

    #[test]
    fn fullscreen_snapshot_hides_scene() {
        let cfg = Config::default();
        let m = sample_monitor();
        let mut snap = sample_snapshot();
        snap.fullscreen = true;
        let scene = BarController::new().build_scene(&cfg, &m, &snap);
        assert!(!scene.visible);
    }

    #[test]
    fn explorer_this_pc_renders_drive_tiles_and_hits_drive() {
        let mut cfg = Config::default();
        let m = sample_monitor();
        let mut snap = sample_snapshot();
        snap.explorer_path = "::ThisPC".to_string();
        snap.drives = vec![DriveInfo {
            root: std::path::PathBuf::from(r"C:\"),
            letter: "C".to_string(),
            label: "Windows".to_string(),
            kind: DriveKind::Fixed,
            total_bytes: 500 * 1_073_741_824,
            free_bytes: 180 * 1_073_741_824,
        }];
        let mut ctrl = BarController::new();
        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::ExplorerPanel));
        let scene = ctrl.build_scene(&cfg, &m, &snap);
        let panel = scene.panel.as_ref().expect("explorer panel should open");
        assert_eq!(panel.title, "This PC");
        assert_eq!(panel.tiles.len(), 1);
        assert!(panel.tiles[0].usage_ratio.is_some());
        let hit = scene
            .hit_test(panel.tiles[0].spec.rect.center())
            .expect("drive hit");
        assert_eq!(hit.1, BarAction::OpenExplorerEntry(r"C:\".to_string()));
    }

    #[test]
    fn auto_hide_collapses_to_round_side_orb_when_app_open_and_expands_on_click() {
        let mut cfg = Config::default();
        // Bar stays locked by default so Windows' reserved taskbar strip is never left empty.
        assert!(!cfg.bar.auto_hide);
        cfg.bar.auto_hide = true;
        let m = sample_monitor();
        let mut snap = sample_snapshot();
        snap.has_open_app = true;

        let mut ctrl = BarController::new();
        let orb_scene = ctrl.build_scene(&cfg, &m, &snap);
        assert!(orb_scene.visible);
        // App open & no background playback -> MoState™ hides cleanly; only the 44x44 orb shows.
        assert_eq!(orb_scene.islands.len(), 1);
        let orb = &orb_scene.islands[0];
        assert_eq!(orb.spec.rect.w, 44.0);
        assert_eq!(orb.spec.rect.h, 44.0);
        assert_eq!(orb.spec.radius, 22.0);
        assert_eq!(orb.spec.smoothing, 0.0);
        assert!(orb.spec.rect.x > m.work_area.center().x);

        let hit = orb_scene.hit_test(orb.spec.rect.center()).expect("orb hit");
        assert_eq!(hit.1, BarAction::ExpandFromOrb);
        assert!(ctrl.apply_local_action(&mut cfg, &hit.1));
        let expanded_scene = ctrl.build_scene(&cfg, &m, &snap);
        assert_eq!(expanded_scene.islands.len(), 12);

        // No window open (Desktop) -> MoState™ reappears cleanly at top center.
        snap.has_open_app = false;
        ctrl.sync_window_activity(&snap);
        let desktop_scene = ctrl.build_scene(&cfg, &m, &snap);
        assert_eq!(desktop_scene.islands.len(), 13);

        // Option toggle disables MoState™ even on Desktop.
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::ToggleMoState));
        assert_eq!(ctrl.build_scene(&cfg, &m, &snap).islands.len(), 12);
    }

    #[test]
    fn mostate_adapts_to_youtube_media_and_exposes_playback_controls() {
        let mut cfg = Config::default();
        let m = sample_monitor();
        let mut snap = sample_snapshot();
        snap.media = Some(MediaSessionInfo {
            title: "Coding Mix 2026".to_string(),
            artist: "ChillLab".to_string(),
            source_app: "YouTube".to_string(),
            source_kind: MediaSourceKind::YouTube,
            is_playing: true,
        });

        let mut ctrl = BarController::new();
        let scene = ctrl.build_scene(&cfg, &m, &snap);
        let island = scene
            .islands
            .iter()
            .find(|i| i.kind == BarIslandKind::MoState)
            .expect("MoState island present");
        assert!(island.spec.rect.y < m.bounds.y + 20.0);
        assert!((island.spec.rect.center().x - m.bounds.center().x).abs() < 1.0);
        assert_eq!(island.primary_text, "Coding Mix 2026");
        assert!(island.secondary_text.contains("YouTube"));
        assert!(island.accent_dot);

        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::MoState)));
        let open_scene = ctrl.build_scene(&cfg, &m, &snap);
        let panel = open_scene.panel.as_ref().expect("MoState dropdown open");
        assert_eq!(panel.title, "MoState™ · YouTube");
        assert!(panel.spec.rect.y > island.spec.rect.bottom());
        assert_eq!(panel.buttons.len(), 5);
        assert_eq!(panel.buttons[0].action, BarAction::MediaPrev);
        assert_eq!(panel.buttons[0].icon, ButtonIcon::Prev);
        assert!(panel.buttons[0].label.is_empty());
        assert_eq!(panel.buttons[1].action, BarAction::MediaPlayPause);
        assert_eq!(panel.buttons[1].icon, ButtonIcon::Pause);
        assert_eq!(panel.buttons[2].action, BarAction::MediaNext);
        assert_eq!(panel.buttons[2].icon, ButtonIcon::Next);
        assert_eq!(panel.buttons[3].action, BarAction::ToggleMoStateSound);
        assert_eq!(panel.buttons[3].icon, ButtonIcon::SoundOn);
        assert_eq!(panel.buttons[4].icon, ButtonIcon::Close);

        let before_sfx = cfg.mostate.sound;
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::ToggleMoStateSound));
        assert_ne!(cfg.mostate.sound, before_sfx);

        // Closing MoState™ while an app is open and media is paused hides it completely.
        ctrl.active_panel = None;
        snap.has_open_app = true;
        snap.media.as_mut().unwrap().is_playing = false;
        let hidden_scene = ctrl.build_scene(&cfg, &m, &snap);
        assert!(
            !hidden_scene
                .islands
                .iter()
                .any(|i| i.kind == BarIslandKind::MoState)
        );

        // Background playback brings MoState™ back even with an open app.
        snap.media.as_mut().unwrap().is_playing = true;
        let playing_scene = ctrl.build_scene(&cfg, &m, &snap);
        assert!(
            playing_scene
                .islands
                .iter()
                .any(|i| i.kind == BarIslandKind::MoState)
        );
    }

    #[test]
    fn ai_chat_island_opens_live_chat_panel_and_accepts_typing() {
        let mut cfg = Config::default();
        let m = sample_monitor();
        let mut snap = sample_snapshot();
        snap.ai_ready = true;
        snap.ai_chat_messages = vec![
            (true, "Hello Qwen3".to_string()),
            (false, "Hi! I am running locally offline.".to_string()),
        ];

        let mut ctrl = BarController::new();
        let bar = ctrl.build_scene(&cfg, &m, &snap);
        let q_island = bar
            .islands
            .iter()
            .find(|i| i.kind == BarIslandKind::AiChat)
            .expect("Fire-with-Q island should exist");
        assert_eq!(q_island.spec.rect.w, 48.0);
        let hit = bar.hit_test(q_island.spec.rect.center()).expect("ai island hit");
        assert_eq!(hit.1, BarAction::TogglePanel(OpenPanel::AiChat));

        assert!(ctrl.apply_local_action(&mut cfg, &hit.1));
        assert!(ctrl.wants_keyboard());
        for ch in "Check RAM".chars() {
            assert!(ctrl.on_char(ch));
        }
        let chat_scene = ctrl.build_scene(&cfg, &m, &snap);
        let panel = chat_scene.panel.as_ref().expect("chat panel open");
        assert_eq!(panel.title, "Qwen3 Live Chat");
        assert_eq!(panel.search_query.as_deref(), Some("Check RAM"));
        assert_eq!(panel.buttons.len(), 5);
        assert_eq!(panel.buttons[0].icon, ButtonIcon::Send);
        assert_eq!(panel.buttons[4].icon, ButtonIcon::Close);
        let send_hit = chat_scene
            .hit_test(panel.buttons[0].spec.rect.center())
            .expect("send button hit");
        assert_eq!(send_hit.1, BarAction::SendAiChat);
    }

    #[test]
    fn ai_chat_shows_approve_and_cancel_and_wifi_flyout_switches_inline() {
        let mut cfg = Config::default();
        let m = sample_monitor();
        let mut snap = sample_snapshot();
        snap.ai_ready = true;
        snap.ai_pending_action = Some("Create folder Desktop\\Notes".to_string());
        snap.wifi_networks = vec![("HomeFiber".to_string(), "Signal 85%".to_string(), false)];

        let mut ctrl = BarController::new();
        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::AiChat));
        let scene = ctrl.build_scene(&cfg, &m, &snap);
        let panel = scene.panel.as_ref().expect("ai panel");
        assert_eq!(panel.buttons[0].action, BarAction::ApproveBotAction);
        assert_eq!(panel.buttons[1].action, BarAction::CancelBotAction);

        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::QuickSettings));
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::OpenTraySubview(TraySubview::Wifi)));
        let wifi_scene = ctrl.build_scene(&cfg, &m, &snap);
        let wpanel = wifi_scene.panel.as_ref().expect("wifi flyout");
        assert_eq!(wpanel.title, "Wi-Fi Networks");
        assert_eq!(
            wpanel.rows[0].action,
            BarAction::ConnectWifi("HomeFiber".to_string())
        );
    }

    #[test]
    fn intelligence_center_toggles_startup_view_and_dispatches_optimize() {
        let mut cfg = Config::default();
        let m = sample_monitor();
        let mut snap = sample_snapshot();
        snap.startup_items = vec![
            (
                "Steam".to_string(),
                "Optional · Safe to disable".to_string(),
                2,
                false,
            ),
            ("RedemptionShell".to_string(), "Keep enabled".to_string(), 1, true),
        ];
        snap.startup_optional_count = 1;

        let mut ctrl = BarController::new();
        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::SystemMonitor));
        let proc_scene = ctrl.build_scene(&cfg, &m, &snap);
        let panel = proc_scene.panel.as_ref().expect("intelligence center open");
        assert_eq!(panel.title, "System Intelligence Center");
        assert_eq!(panel.spec.rect.w, 620.0);
        assert_eq!(panel.buttons.len(), 5);
        let btn_y = panel.buttons[0].spec.rect.y;
        assert!(panel.buttons.iter().all(|b| (b.spec.rect.y - btn_y).abs() < 0.01));

        let opt_hit = proc_scene
            .hit_test(panel.buttons[2].spec.rect.center())
            .expect("optimize button hit");
        assert_eq!(opt_hit.1, BarAction::OptimizeSystemSafe);

        let explain_hit = proc_scene
            .hit_test(panel.buttons[3].spec.rect.center())
            .expect("explain button hit");
        assert_eq!(explain_hit.1, BarAction::ExplainLatestAlert);
        assert_eq!(panel.buttons[3].icon, ButtonIcon::Spark);
        assert_eq!(panel.buttons[4].icon, ButtonIcon::Close);

        let startup_hit = proc_scene
            .hit_test(panel.buttons[1].spec.rect.center())
            .expect("startup button hit");
        assert_eq!(startup_hit.1, BarAction::ToggleTaskMgrView);
        assert!(ctrl.apply_local_action(&mut cfg, &startup_hit.1));

        let startup_scene = ctrl.build_scene(&cfg, &m, &snap);
        let spanel = startup_scene.panel.as_ref().expect("startup panel open");
        assert_eq!(spanel.rows.len(), 2);
        assert_eq!(spanel.buttons.len(), 4);
        let disable_hit = startup_scene
            .hit_test(spanel.rows[0].spec.rect.center())
            .expect("startup row hit");
        assert_eq!(disable_hit.1, BarAction::DisableStartupApp("Steam".to_string()));
    }

    #[test]
    fn all_apps_fire_a_island_opens_alphabetical_drawer_filters_and_pages() {
        let mut cfg = Config::default();
        let m = sample_monitor();
        let mut snap = sample_snapshot();
        // Deliberately supply unsorted apps to verify alphabetical sorting in the drawer.
        snap.installed_apps = (0..14)
            .map(|i| InstalledApp {
                name: format!("{} App", (b'Z' - i) as char),
                launch_target: format!(r"shell:AppsFolder\App.{i}!App"),
                source: if i % 2 == 0 { "Store" } else { "Windows" }.to_string(),
            })
            .collect();

        let mut ctrl = BarController::new();
        let bar = ctrl.build_scene(&cfg, &m, &snap);
        let a_island = bar
            .islands
            .iter()
            .find(|i| i.kind == BarIslandKind::AllApps)
            .expect("Fire-with-A island should exist");
        assert_eq!(a_island.spec.rect.w, 48.0);
        let hit = bar.hit_test(a_island.spec.rect.center()).expect("all apps hit");
        assert_eq!(hit.1, BarAction::TogglePanel(OpenPanel::AllApps));

        assert!(ctrl.apply_local_action(&mut cfg, &hit.1));
        assert!(ctrl.wants_keyboard());

        let page1 = ctrl.build_scene(&cfg, &m, &snap);
        let p1 = page1.panel.as_ref().expect("All Apps panel open");
        assert_eq!(p1.title, "All Apps (A–Z)");
        assert_eq!(p1.tiles.len(), 12);
        assert!(p1.tiles[0].title.starts_with("M "));
        assert!(p1.tiles[11].title.starts_with("X "));
        assert_eq!(p1.buttons[0].icon, ButtonIcon::PagePrev);
        assert_eq!(p1.buttons[1].icon, ButtonIcon::PageNext);
        assert_eq!(p1.buttons[3].icon, ButtonIcon::Close);

        // Next scrolls smoothly by 3 rows, clamped to max_scroll = 1 (showing rows 2–4: Q..Z, 10 tiles).
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::AppsNextPage));
        let page2 = ctrl.build_scene(&cfg, &m, &snap);
        let p2 = page2.panel.as_ref().unwrap();
        assert!(p2.scrollbar.is_some());
        assert_eq!(p2.tiles.len(), 10);
        assert!(p2.tiles[0].title.starts_with("Q "));
        assert!(p2.tiles[9].title.starts_with("Z "));

        // Typing filters immediately and resets to page 0.
        assert!(ctrl.on_char('z'));
        let filtered = ctrl.build_scene(&cfg, &m, &snap);
        let pf = filtered.panel.as_ref().unwrap();
        assert_eq!(pf.tiles.len(), 1);
        assert!(pf.tiles[0].title.starts_with("Z "));
        assert_eq!(pf.buttons[2].action, BarAction::ClearAppsFilter);
    }

    #[test]
    fn power_controls_arm_and_confirm_shutdown_restart_hibernate() {
        let mut cfg = Config::default();
        let m = sample_monitor();
        let mut snap = sample_snapshot();
        snap.hibernate_supported = true;
        let mut ctrl = BarController::new();

        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::StartHub));
        let start_scene = ctrl.build_scene(&cfg, &m, &snap);
        let spanel = start_scene.panel.as_ref().expect("start hub open");
        assert_eq!(spanel.buttons.len(), 5);
        assert_eq!(spanel.buttons[2].icon, ButtonIcon::Power);
        assert_eq!(spanel.buttons[3].icon, ButtonIcon::Restart);
        assert_eq!(spanel.buttons[4].icon, ButtonIcon::Hibernate);

        // Arm Hibernate via Start Hub button -> opens Quick Settings Power subview with confirm guard.
        assert!(ctrl.apply_local_action(&mut cfg, &spanel.buttons[4].action));
        let armed_scene = ctrl.build_scene(&cfg, &m, &snap);
        let ppanel = armed_scene.panel.as_ref().expect("power subview open");
        assert_eq!(ppanel.title, "Power Options");
        assert_eq!(
            ppanel.buttons[0].action,
            BarAction::ConfirmPowerAction(PowerAction::Hibernate)
        );
        assert_eq!(ppanel.buttons[1].action, BarAction::CancelPowerAction);

        // Cancelling disarms cleanly without leaving Power Options.
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::CancelPowerAction));
        assert_eq!(ctrl.pending_power_action, None);

        // Custom shutdown timer counts down and fires cleanly when reaching zero.
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::SetShutdownTimer(2)));
        assert_eq!(ctrl.format_shutdown_timer().as_deref(), Some("Off 00:02"));
        assert!(!ctrl.tick_shutdown_timer());
        assert!(ctrl.tick_shutdown_timer());
        assert_eq!(ctrl.shutdown_timer_secs, None);

        // Visi companion is enabled by default and can be toggled off anytime.
        assert!(ctrl.build_scene(&cfg, &m, &snap).companion.is_some());
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::ToggleCompanion));
        assert!(!cfg.companion.enabled);
        assert!(ctrl.build_scene(&cfg, &m, &snap).companion.is_none());
    }

    #[test]
    fn mini_lang_button_cycles_en_fr_ar_with_rtl_support() {
        let mut cfg = Config::default();
        let m = sample_monitor();
        let snap = sample_snapshot();
        let mut ctrl = BarController::new();

        let en_scene = ctrl.build_scene(&cfg, &m, &snap);
        assert!(en_scene.bar_shell.is_some());
        let lang_card = en_scene
            .islands
            .iter()
            .find(|i| i.kind == BarIslandKind::Lang)
            .expect("mini EN/FR/AR button present on bar");
        assert_eq!(lang_card.primary_text, "EN");
        assert_eq!(lang_card.action, BarAction::CycleLocale);

        // Click once -> French (FR).
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::CycleLocale));
        assert_eq!(cfg.locale, "fr");
        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::QuickSettings));
        let fr_scene = ctrl.build_scene(&cfg, &m, &snap);
        assert_eq!(
            fr_scene
                .islands
                .iter()
                .find(|i| i.kind == BarIslandKind::Lang)
                .unwrap()
                .primary_text,
            "FR"
        );
        let fr_panel = fr_scene.panel.unwrap();
        assert!(!fr_panel.rtl);
        assert_eq!(fr_panel.title, "Zone système & Réglages");
        assert!(fr_panel.subtitle.contains("applis ouvertes"));

        // Click again -> Arabic (AR, RTL enabled!).
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::CycleLocale));
        assert_eq!(cfg.locale, "ar");
        let ar_scene = ctrl.build_scene(&cfg, &m, &snap);
        assert_eq!(
            ar_scene
                .islands
                .iter()
                .find(|i| i.kind == BarIslandKind::Lang)
                .unwrap()
                .primary_text,
            "AR"
        );
        let ar_panel = ar_scene.panel.unwrap();
        assert!(ar_panel.rtl);
        assert_eq!(ar_panel.title, "الإعدادات السريعة");

        // Click third time -> back to EN.
        assert!(ctrl.apply_local_action(&mut cfg, &BarAction::CycleLocale));
        assert_eq!(cfg.locale, "en");
    }

    #[test]
    fn mouse_wheel_and_scrollbar_scroll_all_scrollable_panels() {
        let mut cfg = Config::default();
        let m = sample_monitor();
        let mut snap = sample_snapshot();
        snap.explorer_path = r"C:\Demo".to_string();
        snap.explorer_entries = (0..20)
            .map(|i| FileEntry {
                path: std::path::PathBuf::from(format!(r"C:\Demo\file_{i:02}.txt")),
                name: format!("file_{i:02}.txt"),
                is_dir: false,
                size_bytes: 1024,
                modified_unix: 0,
                hidden: false,
            })
            .collect();
        snap.installed_apps = (0..20)
            .map(|i| InstalledApp {
                name: format!("App {i:02}"),
                launch_target: format!(r"shell:AppsFolder\App.{i:02}!App"),
                source: "Windows".to_string(),
            })
            .collect();
        snap.ai_chat_messages = (0..16)
            .map(|i| (i % 2 == 0, format!("Message line #{i:02}")))
            .collect();
        snap.top_processes = (0..10)
            .map(|i| {
                (
                    ProcessSample {
                        pid: 1000 + i as u32,
                        parent_pid: 1,
                        name: format!("proc_{i:02}.exe"),
                        cpu_percent: 1.0,
                        memory_bytes: (100 - i as u64) * 1_048_576,
                        disk_bps: 0,
                        gpu_percent: 0.0,
                        network_bps: 0,
                        elevated: false,
                        exe_path: None,
                    },
                    false,
                )
            })
            .collect();
        snap.top_process_alerts = (0..10).map(|i| (0, format!("S{i:02}"))).collect();
        snap.startup_items = (0..10)
            .map(|i| (format!("Boot_{i:02}"), "Optional".to_string(), 2, false))
            .collect();
        snap.wifi_networks = (0..10)
            .map(|i| (format!("WiFi_{i:02}"), "75%".to_string(), i == 0))
            .collect();
        snap.bt_devices = (0..10)
            .map(|i| (format!("BT_{i:02}"), "Paired".to_string(), i == 0))
            .collect();
        snap.windows = (0..5)
            .map(|i| WindowSummary {
                id: 10 + i as u64,
                pid: 500 + i as u32,
                title: format!("Window_{i:02}"),
                app_id: "app".to_string(),
                monitor_id: "DISPLAY1".to_string(),
                minimized: false,
                elevated: false,
                exe_path: None,
            })
            .collect();
        snap.search_results = (0..10)
            .map(|i| SearchItem {
                id: format!("item:{i:02}"),
                title: format!("Result_{i:02}"),
                subtitle: "App".to_string(),
                category: velvet_core::models::SearchCategory::App,
                score: 100 - i as u32,
            })
            .collect();

        let mut ctrl = BarController::new();

        // Explorer: 20 files = 5 rows -> wheel down shifts by 4 items, clamps at row 2, scrollbar click jumps to bottom.
        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::ExplorerPanel));
        assert_eq!(
            ctrl.build_scene(&cfg, &m, &snap).panel.unwrap().tiles[0].title,
            "file_00.txt"
        );
        assert!(ctrl.on_scroll(-1, &snap));
        let ex1 = ctrl.build_scene(&cfg, &m, &snap).panel.unwrap();
        assert!(ex1.scrollbar.is_some());
        assert_eq!(ex1.tiles[0].title, "file_04.txt");
        assert!(ctrl.on_scroll_to(1000, &snap));
        let ex_bot = ctrl.build_scene(&cfg, &m, &snap).panel.unwrap();
        assert_eq!(ex_bot.tiles[0].title, "file_08.txt");
        assert!(!ctrl.on_scroll(-1, &snap));
        let sb = ex_bot.scrollbar.unwrap();
        let sb_hit = ctrl
            .build_scene(&cfg, &m, &snap)
            .hit_test(Point::new(sb.track.center().x, sb.track.y + 1.0))
            .expect("scrollbar hit");
        assert!(matches!(sb_hit.1, BarAction::ScrollPanelTo(_)));
        assert!(ctrl.on_scroll(2, &snap));
        assert_eq!(
            ctrl.build_scene(&cfg, &m, &snap).panel.unwrap().tiles[0].title,
            "file_00.txt"
        );

        // All Apps: 20 apps -> wheel down shifts by 4 items with scrollbar visible.
        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::AllApps));
        assert!(ctrl.on_scroll(-1, &snap));
        let aa = ctrl.build_scene(&cfg, &m, &snap).panel.unwrap();
        assert!(aa.scrollbar.is_some());
        assert_eq!(aa.tiles[0].title, "App 04");

        // AI Chat: wheel up reveals older history and moves thumb up from bottom; wheel down returns to latest.
        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::AiChat));
        let ch0 = ctrl.build_scene(&cfg, &m, &snap).panel.unwrap();
        assert_eq!(ch0.rows.last().unwrap().title, "Message line #15");
        let off_bot = ch0.scrollbar.unwrap().offset_ratio;
        assert!(ctrl.on_scroll(2, &snap));
        let ch1 = ctrl.build_scene(&cfg, &m, &snap).panel.unwrap();
        assert!(ch1.scrollbar.unwrap().offset_ratio < off_bot);
        assert_eq!(ch1.rows.last().unwrap().title, "Message line #11");
        assert!(ctrl.on_scroll(-2, &snap));
        assert_eq!(
            ctrl.build_scene(&cfg, &m, &snap)
                .panel
                .unwrap()
                .rows
                .last()
                .unwrap()
                .title,
            "Message line #15"
        );

        // System Intelligence Center: processes (with aligned alert badge) & startup view scroll cleanly.
        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::SystemMonitor));
        assert!(ctrl.on_scroll(-2, &snap));
        let tm = ctrl.build_scene(&cfg, &m, &snap).panel.unwrap();
        assert!(tm.scrollbar.is_some());
        assert!(tm.rows[0].title.starts_with("proc_02.exe"));
        assert!(tm.rows[0].badge.starts_with("S02"));
        ctrl.apply_local_action(&mut cfg, &BarAction::ToggleTaskMgrView);
        assert!(ctrl.on_scroll(-2, &snap));
        assert_eq!(
            ctrl.build_scene(&cfg, &m, &snap).panel.unwrap().rows[0].title,
            "Boot_02"
        );

        // Quick Settings: Overview windows, Wi-Fi & Bluetooth all scroll with scrollbar metadata.
        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::QuickSettings));
        assert!(ctrl.on_scroll(-1, &snap));
        assert_eq!(
            ctrl.build_scene(&cfg, &m, &snap).panel.unwrap().rows[0].title,
            "Window_01"
        );
        ctrl.apply_local_action(&mut cfg, &BarAction::OpenTraySubview(TraySubview::Wifi));
        assert!(ctrl.on_scroll(-2, &snap));
        let wf = ctrl.build_scene(&cfg, &m, &snap).panel.unwrap();
        assert!(wf.scrollbar.is_some());
        assert_eq!(wf.rows[0].title, "WiFi_02");
        ctrl.apply_local_action(&mut cfg, &BarAction::OpenTraySubview(TraySubview::Bluetooth));
        assert!(ctrl.on_scroll(-2, &snap));
        let bt = ctrl.build_scene(&cfg, &m, &snap).panel.unwrap();
        assert!(bt.scrollbar.is_some());
        assert_eq!(bt.rows[0].title, "BT_02");

        // StartHub: wheel scroll + arrow navigation auto-scrolls the visible 5-item window.
        ctrl.apply_local_action(&mut cfg, &BarAction::TogglePanel(OpenPanel::StartHub));
        for _ in 0..6 {
            assert!(ctrl.on_arrow(true, snap.search_results.len()));
        }
        let sh = ctrl.build_scene(&cfg, &m, &snap).panel.unwrap();
        assert!(sh.scrollbar.is_some());
        assert_eq!(sh.rows.last().unwrap().title, "Result_06");
        assert!(ctrl.on_scroll(2, &snap));
        assert_eq!(
            ctrl.build_scene(&cfg, &m, &snap).panel.unwrap().rows[0].title,
            "Result_00"
        );
    }
}
