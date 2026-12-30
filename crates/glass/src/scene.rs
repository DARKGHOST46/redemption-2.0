//! Pure-Rust generic visual scene types and event/command protocol for `velvet-glass`.

use velvet_core::color::GlassPalette;
use velvet_core::squircle::{Point, Rect, SquircleSpec};
use velvet_motion::MotionProfile;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlassGlyph {
    #[default]
    None,
    StartLogo,
    QwenFire,
    AllAppsFire,
    MoStateYouTube,
    MoStateSpotify,
    MoStateMusic,
    MoStateActivity,
    Weather,
    TrayChevron,
    Sound,
    Sliders,
    Pulse,
    Clock,
    CompanionCalm,
    CompanionHappy,
    CompanionThinking,
    CompanionAlert,
    CompanionBlink,
    CompanionSleepy,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlassButtonIcon {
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

#[derive(Clone, Debug, PartialEq)]
pub struct GlassChipView {
    pub rect: Rect,
    pub radius: f32,
    pub label: String,
    pub app_id: String,
    pub icon: Option<std::sync::Arc<velvet_core::models::IconBitmap>>,
    pub active: bool,
    pub hovered: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlassCardView {
    pub id: u32,
    pub spec: SquircleSpec,
    pub glyph: GlassGlyph,
    pub primary: String,
    pub secondary: String,
    pub hovered: bool,
    pub pressed: bool,
    pub active: bool,
    pub accent_dot: bool,
    pub docked: bool,
    pub divider_left: bool,
    pub reactive_focus: Option<f32>,
    pub chips: Vec<GlassChipView>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlassSparklineView {
    pub label: String,
    pub value: String,
    pub points: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlassListRowView {
    pub spec: SquircleSpec,
    pub title: String,
    pub badge: String,
    pub selected: bool,
    pub hovered: bool,
    pub danger: bool,
    /// `0` = normal, `1` = protected critical, `2` = high RAM/CPU usage, `3` = suspicious anomaly.
    pub alert_tier: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlassStatBarView {
    pub label: String,
    pub value: String,
    pub fill_ratio: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlassButtonView {
    pub spec: SquircleSpec,
    pub label: String,
    pub detail: String,
    pub icon: GlassButtonIcon,
    pub active: bool,
    pub hovered: bool,
    pub pressed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassTileKind {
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
pub struct GlassTileView {
    pub spec: SquircleSpec,
    pub kind: GlassTileKind,
    pub title: String,
    pub subtitle: String,
    pub ext_badge: String,
    /// When `Some(ratio)`, renders as a wide Windows Explorer drive card with capacity bar.
    pub usage_ratio: Option<f32>,
    /// Optional real native/Store app icon bitmap (`32x32` premultiplied BGRA).
    pub icon: Option<std::sync::Arc<velvet_core::models::IconBitmap>>,
    pub hovered: bool,
    pub pressed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassScrollbarView {
    pub track: Rect,
    pub thumb_ratio: f32,
    pub offset_ratio: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlassPanelView {
    pub id: u32,
    pub spec: SquircleSpec,
    pub title: String,
    pub subtitle: String,
    pub rtl: bool,
    pub header_avatar: Option<std::sync::Arc<velvet_core::models::IconBitmap>>,
    pub search_query: Option<String>,
    pub sparklines: Vec<GlassSparklineView>,
    pub stats: Vec<GlassStatBarView>,
    pub rows: Vec<GlassListRowView>,
    pub tiles: Vec<GlassTileView>,
    pub buttons: Vec<GlassButtonView>,
    pub scrollbar: Option<GlassScrollbarView>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlassScene {
    pub visible: bool,
    pub bar_shell: Option<SquircleSpec>,
    pub cards: Vec<GlassCardView>,
    pub panel: Option<GlassPanelView>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OverlayEvent {
    PointerMove(Point),
    PointerLeave,
    LeftDown(Point),
    LeftUp(Point),
    RightUp(Point),
    Char(char),
    Backspace,
    Enter,
    ArrowUp,
    ArrowDown,
    MouseWheel(i32),
    KeyEscape,
    Tick1s,
}

#[derive(Clone, Debug)]
pub enum OverlayCommand {
    Update {
        scene: Box<GlassScene>,
        palette: GlassPalette,
        motion: MotionProfile,
        keyboard_focus: bool,
    },
    Quit,
}
