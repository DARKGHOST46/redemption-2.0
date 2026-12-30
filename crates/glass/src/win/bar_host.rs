//! Two-window interactive DirectComposition overlay host for the live Squircle UI Bar & Central Pill.
//!
//! Uses persistent `ContainerVisual` + `SpriteVisual` + `CompositionDrawingSurface` per island and
//! for the active floating panel, repainting **in-place** (`BeginDraw`/`EndDraw`, resizing only when
//! bounds change) so 1s telemetry ticks, typing, and hover transitions never flash or rebuild visuals.

use crate::GlassError;
use crate::scene::{GlassCardView, GlassPanelView, GlassScene, OverlayCommand, OverlayEvent};
use crate::win::d2d_path::{build_squircle_geometry, create_composition_squircle_clip};
use crate::win::device::GlassDevice;
use crate::win::effect::BackdropEffect;
use crate::win::text::{TextEngine, paint_card_content, paint_panel_content};
use std::cell::{Cell, RefCell};
use std::time::Duration;
use velvet_core::color::{GlassPalette, Rgba};
use velvet_core::models::MonitorInfo;
use velvet_core::squircle::{Point, Rect, SquircleSpec};
use velvet_motion::MotionProfile;
use windows::Foundation::{PropertyValue, Size, TimeSpan};
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::System::DispatcherQueueController;
use windows::UI::Color as UiColor;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    AnimationDelayBehavior, CompositionBrush, CompositionDrawingSurface, CompositionEffectSourceParameter,
    CompositionGraphicsDevice, CompositionStretch, Compositor, ContainerVisual, SpriteVisual,
};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;
use windows::Win32::Graphics::Dwm::{
    DWMWA_EXCLUDED_FROM_PEEK, DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRoundRectRgn, DeleteObject, RGN_OR, SetWindowRgn};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::{
    ICompositionDrawingSurfaceInterop, ICompositorDesktopInterop, ICompositorInterop,
};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_BACK, VK_DOWN, VK_ESCAPE, VK_NEXT, VK_PRIOR, VK_RETURN,
    VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_TOPMOST, IDC_ARROW,
    IDC_HAND, KillTimer, LWA_ALPHA, LoadCursorW, MA_NOACTIVATE, MSG, PostQuitMessage, RegisterClassW,
    SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetCursor, SetForegroundWindow,
    SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, UnregisterClassW,
    WM_CHAR, WM_DESTROY, WM_ENDSESSION, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONUP, WM_SETCURSOR, WM_TIMER, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows_core::{BOOL, HSTRING, Interface, w};
use windows_numerics::{Matrix3x2, Vector2, Vector3};

const WM_MOUSELEAVE_CODE: u32 = 0x02A3;
const TIMER_TICK: usize = 1;
const TIMER_CLOSE: usize = 2;
const SHADOW_PAD: f32 = 28.0;

thread_local! {
    static EVENT_QUEUE: RefCell<Vec<OverlayEvent>> = const { RefCell::new(Vec::new()) };
    static TRACK_SCALE: RefCell<f32> = const { RefCell::new(1.0) };
    static TRACKING_MOUSE: RefCell<bool> = const { RefCell::new(false) };
    static WHEEL_ACCUM: Cell<i32> = const { Cell::new(0) };
    static HOVERING_INTERACTIVE: Cell<bool> = const { Cell::new(false) };
}

fn push_event(ev: OverlayEvent) {
    EVENT_QUEUE.with_borrow_mut(|q| q.push(ev));
}

fn drain_events() -> Vec<OverlayEvent> {
    EVENT_QUEUE.with_borrow_mut(std::mem::take)
}

fn decode_point(lparam: LPARAM) -> Point {
    let px = (lparam.0 & 0xFFFF) as i16 as f32;
    let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    let scale = TRACK_SCALE.with_borrow(|s| (*s).max(0.25));
    Point::new(px / scale, py / scale)
}

fn ui_color(c: Rgba) -> UiColor {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    UiColor {
        A: q(c.a),
        R: q(c.r),
        G: q(c.g),
        B: q(c.b),
    }
}

fn time_span(d: Duration) -> TimeSpan {
    TimeSpan {
        Duration: (d.as_nanos() / 100) as i64,
    }
}

fn single(v: f32) -> Result<windows::Foundation::IReference<f32>, GlassError> {
    PropertyValue::CreateSingle(v)
        .and_then(|pv| pv.cast())
        .map_err(|e| GlassError::BackendUnavailable(format!("PropertyValue::CreateSingle: {e}")))
}

unsafe extern "system" fn display_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_SETCURSOR => {
                if let Ok(cur) = LoadCursorW(None, IDC_ARROW) {
                    SetCursor(Some(cur));
                }
                LRESULT(1)
            }
            WM_ENDSESSION => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

unsafe extern "system" fn input_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_SETCURSOR => {
                let id = if HOVERING_INTERACTIVE.with(Cell::get) {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                if let Ok(cur) = LoadCursorW(None, id) {
                    SetCursor(Some(cur));
                }
                LRESULT(1)
            }
            WM_ENDSESSION => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let already = TRACKING_MOUSE.with_borrow(|b| *b);
                if !already {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    if TrackMouseEvent(&mut tme).is_ok() {
                        TRACKING_MOUSE.with_borrow_mut(|b| *b = true);
                    }
                }
                push_event(OverlayEvent::PointerMove(decode_point(lparam)));
                LRESULT(0)
            }
            WM_MOUSELEAVE_CODE => {
                TRACKING_MOUSE.with_borrow_mut(|b| *b = false);
                WHEEL_ACCUM.with(|c| c.set(0));
                HOVERING_INTERACTIVE.with(|h| h.set(false));
                push_event(OverlayEvent::PointerLeave);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = i32::from(((wparam.0 >> 16) as u16) as i16);
                WHEEL_ACCUM.with(|cell| {
                    let mut acc = cell.get();
                    if acc != 0 && acc.signum() != delta.signum() {
                        acc = 0;
                    }
                    acc = acc.saturating_add(delta);
                    let steps = acc / 120;
                    if steps != 0 {
                        cell.set(acc % 120);
                        push_event(OverlayEvent::MouseWheel(steps));
                    } else {
                        cell.set(acc);
                    }
                });
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                push_event(OverlayEvent::LeftDown(decode_point(lparam)));
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                push_event(OverlayEvent::LeftUp(decode_point(lparam)));
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                push_event(OverlayEvent::RightUp(decode_point(lparam)));
                LRESULT(0)
            }
            WM_CHAR => {
                if let Some(ch) = char::from_u32(wparam.0 as u32)
                    && !ch.is_control()
                {
                    push_event(OverlayEvent::Char(ch));
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                match wparam.0 as u16 {
                    x if x == VK_ESCAPE.0 => push_event(OverlayEvent::KeyEscape),
                    x if x == VK_BACK.0 => push_event(OverlayEvent::Backspace),
                    x if x == VK_RETURN.0 => push_event(OverlayEvent::Enter),
                    x if x == VK_UP.0 => push_event(OverlayEvent::ArrowUp),
                    x if x == VK_DOWN.0 => push_event(OverlayEvent::ArrowDown),
                    x if x == VK_PRIOR.0 => push_event(OverlayEvent::MouseWheel(3)),
                    x if x == VK_NEXT.0 => push_event(OverlayEvent::MouseWheel(-3)),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_TICK => {
                push_event(OverlayEvent::Tick1s);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_CLOSE => {
                let _ = KillTimer(Some(hwnd), TIMER_CLOSE);
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

fn surface_px(rect: Rect, scale: f32) -> (i32, i32) {
    (
        ((rect.w + SHADOW_PAD * 2.0) * scale).ceil().max(1.0) as i32,
        ((rect.h + SHADOW_PAD * 2.0) * scale).ceil().max(1.0) as i32,
    )
}

fn repaint_surface_in_place(
    surface: &CompositionDrawingSurface,
    surf_px: &mut (i32, i32),
    target_px: (i32, i32),
    scale: f32,
    draw: impl FnOnce(&ID2D1DeviceContext) -> Result<(), GlassError>,
) -> Result<(), GlassError> {
    let interop: ICompositionDrawingSurfaceInterop = surface
        .cast()
        .map_err(|e| GlassError::BackendUnavailable(format!("ICompositionDrawingSurfaceInterop: {e}")))?;
    if *surf_px != target_px {
        unsafe {
            interop
                .Resize(SIZE {
                    cx: target_px.0,
                    cy: target_px.1,
                })
                .map_err(|e| GlassError::BackendUnavailable(format!("Resize: {e}")))?;
        }
        *surf_px = target_px;
    }

    let mut origin = POINT::default();
    let dc: ID2D1DeviceContext = unsafe { interop.BeginDraw(None, &mut origin) }
        .map_err(|e| GlassError::BackendUnavailable(format!("BeginDraw: {e}")))?;
    unsafe {
        dc.SetDpi(96.0, 96.0);
        dc.SetTransform(&Matrix3x2 {
            M11: scale,
            M12: 0.0,
            M21: 0.0,
            M22: scale,
            M31: origin.x as f32,
            M32: origin.y as f32,
        });
        dc.Clear(None);
    }
    let draw_res = draw(&dc);
    let end_res = unsafe { interop.EndDraw() };
    draw_res?;
    end_res.map_err(|e| GlassError::BackendUnavailable(format!("EndDraw: {e}")))
}

struct InteractiveVisual {
    id: u32,
    container: ContainerVisual,
    backdrop: Option<SpriteVisual>,
    chrome: SpriteVisual,
    surface: CompositionDrawingSurface,
    surf_px: (i32, i32),
    last_spec: SquircleSpec,
    last_card: GlassCardView,
    hovered: bool,
    pressed: bool,
}

struct InteractivePanelVisual {
    id: u32,
    container: ContainerVisual,
    backdrop: SpriteVisual,
    chrome: SpriteVisual,
    surface: CompositionDrawingSurface,
    surf_px: (i32, i32),
    last_spec: SquircleSpec,
    last_panel: GlassPanelView,
}

struct HostState {
    compositor: Compositor,
    comp_gfx: CompositionGraphicsDevice,
    root: ContainerVisual,
    device: GlassDevice,
    text: TextEngine,
    monitor: MonitorInfo,
    palette: GlassPalette,
    motion: MotionProfile,
    backdrop_brush: Option<CompositionBrush>,
    cards: Vec<InteractiveVisual>,
    panel: Option<InteractivePanelVisual>,
    ping_visual: Option<SpriteVisual>,
    ping_surface: Option<CompositionDrawingSurface>,
    ping_px: (i32, i32),
    visible: bool,
    input_hwnd: HWND,
    display_hwnd: HWND,
}

fn build_backdrop_brush_with_mode(
    compositor: &Compositor,
    palette: &GlassPalette,
) -> (Option<CompositionBrush>, &'static str) {
    if let Ok(host_brush) = compositor.CreateHostBackdropBrush() {
        let src_name = HSTRING::from("behind");
        // 1. iOS-style frosted liquid glass: GaussianBlur(24) -> Saturation boost over live DWM host backdrop.
        if let Ok(param) = CompositionEffectSourceParameter::Create(&src_name)
            && let Ok(src_iface) = param.cast::<IGraphicsEffectSource>()
            && let Ok(blurred_src) =
                BackdropEffect::gaussian_blur(src_iface, 24.0).cast::<IGraphicsEffectSource>()
            && let Ok(factory) = compositor
                .CreateEffectFactory(&BackdropEffect::saturation(blurred_src, palette.saturation_boost))
            && let Ok(fx_brush) = factory.CreateBrush()
            && fx_brush.SetSourceParameter(&src_name, &host_brush).is_ok()
        {
            return (
                fx_brush.cast().ok(),
                "HostBackdrop + GaussianBlur(24) + Saturation",
            );
        }
        // 2. Fallback: saturation-only over live host backdrop.
        if let Ok(param) = CompositionEffectSourceParameter::Create(&src_name)
            && let Ok(src_iface) = param.cast::<IGraphicsEffectSource>()
            && let Ok(factory) = compositor
                .CreateEffectFactory(&BackdropEffect::saturation(src_iface, palette.saturation_boost))
            && let Ok(fx_brush) = factory.CreateBrush()
            && fx_brush.SetSourceParameter(&src_name, &host_brush).is_ok()
        {
            return (fx_brush.cast().ok(), "HostBackdrop + Saturation");
        }
        // 3. Fallback: raw host backdrop brush.
        return (host_brush.cast().ok(), "HostBackdrop (raw)");
    }
    let solid = compositor
        .CreateColorBrushWithColor(ui_color(palette.tint_bottom))
        .ok()
        .and_then(|b| b.cast().ok());
    (solid, "Solid fallback")
}

/// Probes the live Windows Composition backdrop effect pipeline on a dedicated helper thread
/// so `--probe` and tests never collide with an existing thread `DispatcherQueue`.
pub fn probe_backdrop_mode(palette: &GlassPalette) -> Result<&'static str, GlassError> {
    let pal = *palette;
    std::thread::spawn(move || {
        let opts = DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        let _dq: DispatcherQueueController = unsafe { CreateDispatcherQueueController(opts) }
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateDispatcherQueueController: {e}")))?;
        let compositor =
            Compositor::new().map_err(|e| GlassError::BackendUnavailable(format!("Compositor::new: {e}")))?;
        let (_brush, mode) = build_backdrop_brush_with_mode(&compositor, &pal);
        Ok(mode)
    })
    .join()
    .map_err(|_| GlassError::BackendUnavailable("backdrop probe thread panicked".to_string()))?
}

impl HostState {
    fn build_backdrop_brush(compositor: &Compositor, palette: &GlassPalette) -> Option<CompositionBrush> {
        build_backdrop_brush_with_mode(compositor, palette).0
    }

    fn raise_topmost_pair(&self) {
        unsafe {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = SetWindowPos(self.display_hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(self.input_hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        }
    }

    fn local_rect(&self, world: Rect) -> Rect {
        Rect::new(
            world.x - self.monitor.bounds.x,
            world.y - self.monitor.bounds.y,
            world.w,
            world.h,
        )
    }

    fn local_card_copy(&self, card: &GlassCardView) -> GlassCardView {
        let local = self.local_rect(card.spec.rect);
        let mut copy = card.clone();
        copy.spec = SquircleSpec::new(
            Rect::new(SHADOW_PAD, SHADOW_PAD, local.w, local.h),
            card.spec.clamped_radius(),
            card.spec.clamped_smoothing(),
        );
        for chip in &mut copy.chips {
            chip.rect = Rect::new(
                chip.rect.x - card.spec.rect.x + SHADOW_PAD,
                chip.rect.y - card.spec.rect.y + SHADOW_PAD,
                chip.rect.w,
                chip.rect.h,
            );
        }
        copy
    }

    fn local_panel_copy(&self, panel: &GlassPanelView) -> GlassPanelView {
        let local = self.local_rect(panel.spec.rect);
        let mut copy = panel.clone();
        copy.spec = SquircleSpec::new(
            Rect::new(SHADOW_PAD, SHADOW_PAD, local.w, local.h),
            panel.spec.clamped_radius(),
            panel.spec.clamped_smoothing(),
        );
        for btn in &mut copy.buttons {
            btn.spec = SquircleSpec::new(
                Rect::new(
                    btn.spec.rect.x - panel.spec.rect.x + SHADOW_PAD,
                    btn.spec.rect.y - panel.spec.rect.y + SHADOW_PAD,
                    btn.spec.rect.w,
                    btn.spec.rect.h,
                ),
                btn.spec.clamped_radius(),
                btn.spec.clamped_smoothing(),
            );
        }
        for row in &mut copy.rows {
            row.spec = SquircleSpec::new(
                Rect::new(
                    row.spec.rect.x - panel.spec.rect.x + SHADOW_PAD,
                    row.spec.rect.y - panel.spec.rect.y + SHADOW_PAD,
                    row.spec.rect.w,
                    row.spec.rect.h,
                ),
                row.spec.clamped_radius(),
                row.spec.clamped_smoothing(),
            );
        }
        for tile in &mut copy.tiles {
            tile.spec = SquircleSpec::new(
                Rect::new(
                    tile.spec.rect.x - panel.spec.rect.x + SHADOW_PAD,
                    tile.spec.rect.y - panel.spec.rect.y + SHADOW_PAD,
                    tile.spec.rect.w,
                    tile.spec.rect.h,
                ),
                tile.spec.clamped_radius(),
                tile.spec.clamped_smoothing(),
            );
        }
        if let Some(sb) = &mut copy.scrollbar {
            sb.track = Rect::new(
                sb.track.x - panel.spec.rect.x + SHADOW_PAD,
                sb.track.y - panel.spec.rect.y + SHADOW_PAD,
                sb.track.w,
                sb.track.h,
            );
        }
        copy
    }

    fn apply_scene(
        &mut self,
        scene: GlassScene,
        palette: GlassPalette,
        motion: MotionProfile,
        stagger_in: bool,
    ) -> Result<(), GlassError> {
        let palette_changed = palette != self.palette;
        self.palette = palette;
        self.motion = motion;
        if palette_changed {
            self.backdrop_brush = Self::build_backdrop_brush(&self.compositor, &self.palette);
        }

        if !scene.visible {
            HOVERING_INTERACTIVE.with(|h| h.set(false));
            if self.visible {
                unsafe {
                    let _ = ShowWindow(self.display_hwnd, SW_HIDE);
                    let _ = ShowWindow(self.input_hwnd, SW_HIDE);
                }
                self.visible = false;
                self.device.trim_idle_resources();
            }
            return Ok(());
        } else if !self.visible {
            unsafe {
                let _ = ShowWindow(self.display_hwnd, SW_SHOWNOACTIVATE);
                let _ = ShowWindow(self.input_hwnd, SW_SHOWNOACTIVATE);
            }
            self.raise_topmost_pair();
            self.visible = true;
        }

        let any_hover = scene
            .cards
            .iter()
            .any(|c| c.hovered || c.chips.iter().any(|ch| ch.hovered))
            || scene.panel.as_ref().is_some_and(|p| {
                p.buttons.iter().any(|b| b.hovered)
                    || p.rows.iter().any(|r| r.hovered)
                    || p.tiles.iter().any(|t| t.hovered)
            });
        HOVERING_INTERACTIVE.with(|h| h.set(any_hover));

        let children = self
            .root
            .Children()
            .map_err(|e| GlassError::BackendUnavailable(format!("Children: {e}")))?;
        let scale = self.monitor.scale_factor.max(0.5);

        let mut effective_cards: Vec<GlassCardView> =
            Vec::with_capacity(scene.cards.len() + usize::from(scene.bar_shell.is_some()));
        if let Some(shell_spec) = scene.bar_shell {
            let reactive_focus = scene
                .cards
                .iter()
                .find(|c| c.docked && (c.hovered || c.active))
                .map(|c| {
                    ((c.spec.rect.center().x - shell_spec.rect.x) / shell_spec.rect.w.max(1.0))
                        .clamp(0.14, 0.86)
                });
            effective_cards.push(GlassCardView {
                id: 96,
                spec: shell_spec,
                glyph: crate::scene::GlassGlyph::None,
                primary: String::new(),
                secondary: String::new(),
                hovered: false,
                pressed: false,
                active: false,
                accent_dot: false,
                docked: false,
                divider_left: false,
                reactive_focus,
                chips: Vec::new(),
            });
        }
        effective_cards.extend(scene.cards.iter().cloned());

        let card_ids_match = self.cards.len() == effective_cards.len()
            && self.cards.iter().zip(&effective_cards).all(|(v, c)| v.id == c.id);
        let prev_was_orb = self.cards.iter().any(|c| c.id == 99);
        let now_has_orb = effective_cards.iter().any(|c| c.id == 99);
        let mut pending_ping: Option<(SquircleSpec, Rgba)> = None;

        if !card_ids_match {
            let animate_in = stagger_in || !self.cards.is_empty();
            let _ = children.RemoveAll();
            self.cards.clear();
            self.panel = None;
            for (idx, card) in effective_cards.iter().enumerate() {
                let vis = self.build_card_visual(card, animate_in.then_some(idx))?;
                children
                    .InsertAtTop(&vis.container)
                    .map_err(|e| GlassError::BackendUnavailable(format!("InsertAtTop(card): {e}")))?;
                self.cards.push(vis);
            }
            if let Some(ping_vis) = &self.ping_visual {
                let _ = ping_vis.SetOpacity(0.0);
                let _ = children.InsertAtTop(ping_vis);
            }
            if animate_in && prev_was_orb != now_has_orb {
                let ping_target = effective_cards
                    .iter()
                    .find(|c| c.id == 99 || c.id == 98 || c.id == 96 || c.id == 1);
                if let Some(target) = ping_target {
                    pending_ping = Some((target.spec, Rgba::new(1.0, 0.52, 0.16, 1.0)));
                }
            }
        } else {
            // Update every persistent island visual in-place so nothing flashes on ticks or hovers.
            for (idx, card) in effective_cards.iter().enumerate() {
                let geometry_changed = self.cards[idx].last_spec != card.spec;
                let content_changed = self.cards[idx].last_card != *card || palette_changed;
                let hover_changed = self.cards[idx].hovered != card.hovered;
                let press_changed = self.cards[idx].pressed != card.pressed;

                if palette_changed
                    && let Some(brush) = &self.backdrop_brush
                    && let Some(bd) = &self.cards[idx].backdrop
                {
                    let _ = bd.SetBrush(brush);
                }

                if geometry_changed {
                    let local = self.local_rect(card.spec.rect);
                    let prev_local = self.local_rect(self.cards[idx].last_spec.rect);
                    let _ = self.cards[idx].container.SetSize(Vector2 {
                        X: local.w,
                        Y: local.h,
                    });
                    if card.id == 98
                        && let Some(spring) = self.motion.squircle_expand()
                        && let Ok(ax) = self.compositor.CreateSpringScalarAnimation()
                        && let (Ok(ix), Ok(fx)) = (single(prev_local.x), single(local.x))
                    {
                        let _ = self.cards[idx].container.SetOffset(Vector3 {
                            X: local.x,
                            Y: local.y,
                            Z: 0.0,
                        });
                        let _ = ax.SetDampingRatio(spring.zeta);
                        let _ = ax.SetPeriod(time_span(spring.compositor_period()));
                        let _ = ax.SetInitialValue(&ix);
                        let _ = ax.SetFinalValue(&fx);
                        let _ = self.cards[idx]
                            .container
                            .StartAnimation(&HSTRING::from("Offset.X"), &ax);
                    } else {
                        let _ = self.cards[idx].container.SetOffset(Vector3 {
                            X: local.x,
                            Y: local.y,
                            Z: 0.0,
                        });
                    }
                    let _ = self.cards[idx].container.SetCenterPoint(Vector3 {
                        X: local.w * 0.5,
                        Y: local.h * 0.5,
                        Z: 0.0,
                    });
                    if let Some(bd) = &self.cards[idx].backdrop {
                        let _ = bd.SetSize(Vector2 {
                            X: local.w,
                            Y: local.h,
                        });
                        let clip_spec = SquircleSpec::new(
                            Rect::new(0.0, 0.0, local.w, local.h),
                            card.spec.clamped_radius(),
                            card.spec.clamped_smoothing(),
                        );
                        if let Ok(clip) = create_composition_squircle_clip(
                            &self.compositor,
                            self.device.factory(),
                            clip_spec,
                        ) {
                            let _ = bd.SetClip(&clip);
                        }
                    }
                    let _ = self.cards[idx].chrome.SetSize(Vector2 {
                        X: local.w + SHADOW_PAD * 2.0,
                        Y: local.h + SHADOW_PAD * 2.0,
                    });
                    self.cards[idx].last_spec = card.spec;
                }

                let active_changed = self.cards[idx].last_card.active != card.active;
                if geometry_changed || content_changed {
                    let local = self.local_rect(card.spec.rect);
                    let target_px = surface_px(local, scale);
                    let local_card = self.local_card_copy(card);
                    let vis = &mut self.cards[idx];
                    let factory = self.device.factory();
                    let text = &self.text;
                    let pal = &self.palette;
                    repaint_surface_in_place(&vis.surface, &mut vis.surf_px, target_px, scale, |dc| {
                        paint_card_content(dc, factory, text, &local_card, pal)
                    })?;
                    vis.last_card = card.clone();
                }

                if active_changed {
                    self.animate_morph_pulse(&self.cards[idx].container, 0.93, 0.0, 0.80);
                    if card.active {
                        let ping_color = if matches!(card.id, 1 | 98 | 99) {
                            Rgba::new(1.0, 0.52, 0.16, 1.0)
                        } else {
                            self.palette.accent
                        };
                        pending_ping = Some((card.spec, ping_color));
                    }
                }
                if hover_changed || (geometry_changed && card.hovered) {
                    self.cards[idx].hovered = card.hovered;
                    self.animate_hover(&self.cards[idx].container, card);
                }
                if press_changed {
                    self.cards[idx].pressed = card.pressed;
                    self.animate_press(&self.cards[idx].container, card);
                }
            }
        }

        match scene.panel {
            Some(ref panel) => {
                let same_panel = self.panel.as_ref().is_some_and(|p| p.id == panel.id);
                if same_panel {
                    let local = self.local_rect(panel.spec.rect);
                    let prev_local =
                        self.local_rect(self.panel.as_ref().expect("checked same_panel").last_spec.rect);
                    let target_px = surface_px(local, scale);
                    let local_panel = self.local_panel_copy(panel);
                    let p = self.panel.as_mut().expect("checked same_panel");
                    let geometry_changed = p.last_spec != panel.spec;
                    let view_switched = p.last_panel.title != panel.title;
                    let content_changed = p.last_panel != *panel || palette_changed;

                    if palette_changed && let Some(brush) = &self.backdrop_brush {
                        let _ = p.backdrop.SetBrush(brush);
                    }
                    if geometry_changed {
                        let _ = p.container.SetSize(Vector2 {
                            X: local.w,
                            Y: local.h,
                        });
                        if let Some(spring) = self.motion.squircle_expand()
                            && let Ok(ax) = self.compositor.CreateSpringScalarAnimation()
                            && let Ok(ay) = self.compositor.CreateSpringScalarAnimation()
                        {
                            let _ = ax.SetDampingRatio(spring.zeta);
                            let _ = ax.SetPeriod(time_span(spring.compositor_period()));
                            let _ = ay.SetDampingRatio(spring.zeta);
                            let _ = ay.SetPeriod(time_span(spring.compositor_period()));
                            if let (Ok(ix), Ok(fx), Ok(iy), Ok(fy)) = (
                                single(prev_local.x),
                                single(local.x),
                                single(prev_local.y),
                                single(local.y),
                            ) {
                                let _ = ax.SetInitialValue(&ix);
                                let _ = ax.SetFinalValue(&fx);
                                let _ = ay.SetInitialValue(&iy);
                                let _ = ay.SetFinalValue(&fy);
                                let _ = p.container.StartAnimation(&HSTRING::from("Offset.X"), &ax);
                                let _ = p.container.StartAnimation(&HSTRING::from("Offset.Y"), &ay);
                            }
                        } else {
                            let _ = p.container.SetOffset(Vector3 {
                                X: local.x,
                                Y: local.y,
                                Z: 0.0,
                            });
                        }
                        let is_top_panel = local.y < self.monitor.bounds.h * 0.35;
                        let _ = p.container.SetCenterPoint(Vector3 {
                            X: local.w * 0.5,
                            Y: if is_top_panel { 0.0 } else { local.h },
                            Z: 0.0,
                        });
                        let _ = p.backdrop.SetSize(Vector2 {
                            X: local.w,
                            Y: local.h,
                        });
                        let clip_spec = SquircleSpec::new(
                            Rect::new(0.0, 0.0, local.w, local.h),
                            panel.spec.clamped_radius(),
                            panel.spec.clamped_smoothing(),
                        );
                        if let Ok(clip) = create_composition_squircle_clip(
                            &self.compositor,
                            self.device.factory(),
                            clip_spec,
                        ) {
                            let _ = p.backdrop.SetClip(&clip);
                        }
                        let _ = p.chrome.SetSize(Vector2 {
                            X: local.w + SHADOW_PAD * 2.0,
                            Y: local.h + SHADOW_PAD * 2.0,
                        });
                        p.last_spec = panel.spec;
                    }
                    if geometry_changed || content_changed {
                        let factory = self.device.factory();
                        let text = &self.text;
                        let pal = &self.palette;
                        repaint_surface_in_place(&p.surface, &mut p.surf_px, target_px, scale, |dc| {
                            paint_panel_content(dc, factory, text, &local_panel, pal)
                        })?;
                        p.last_panel = panel.clone();
                    }
                    if view_switched {
                        let container_clone = p.container.clone();
                        let drop_dir = if local.y < self.monitor.bounds.h * 0.35 {
                            -10.0
                        } else {
                            8.0
                        };
                        self.animate_morph_pulse(&container_clone, 0.96, drop_dir, 0.72);
                    }
                } else {
                    if let Some(old) = self.panel.take() {
                        let _ = children.Remove(&old.container);
                    }
                    let vis = self.build_panel_visual(panel, true)?;
                    children
                        .InsertAtTop(&vis.container)
                        .map_err(|e| GlassError::BackendUnavailable(format!("InsertAtTop(panel): {e}")))?;
                    self.panel = Some(vis);
                }
            }
            None => {
                if let Some(old) = self.panel.take() {
                    let _ = children.Remove(&old.container);
                    self.device.trim_idle_resources();
                }
            }
        }

        if let Some((ping_spec, ping_color)) = pending_ping {
            self.trigger_ping_ripple(ping_spec, ping_color);
        }

        self.update_input_region(&scene);
        Ok(())
    }

    fn build_card_visual(
        &self,
        card: &GlassCardView,
        stagger_idx: Option<usize>,
    ) -> Result<InteractiveVisual, GlassError> {
        let local = self.local_rect(card.spec.rect);
        let scale = self.monitor.scale_factor.max(0.5);
        let container = self
            .compositor
            .CreateContainerVisual()
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateContainerVisual: {e}")))?;
        container
            .SetSize(Vector2 {
                X: local.w,
                Y: local.h,
            })
            .map_err(|e| GlassError::BackendUnavailable(format!("SetSize: {e}")))?;
        container
            .SetOffset(Vector3 {
                X: local.x,
                Y: local.y,
                Z: 0.0,
            })
            .map_err(|e| GlassError::BackendUnavailable(format!("SetOffset: {e}")))?;
        let _ = container.SetCenterPoint(Vector3 {
            X: local.w * 0.5,
            Y: local.h * 0.5,
            Z: 0.0,
        });

        let clip_spec = SquircleSpec::new(
            Rect::new(0.0, 0.0, local.w, local.h),
            card.spec.clamped_radius(),
            card.spec.clamped_smoothing(),
        );
        let backdrop = if card.docked || matches!(card.id, 96 | 98 | 99) {
            None
        } else {
            Some(self.attach_backdrop(&container, local, clip_spec)?)
        };

        let target_px = surface_px(local, scale);
        let local_card = self.local_card_copy(card);
        let (chrome, surface) = self.create_chrome_surface(target_px, scale, |dc| {
            paint_card_content(dc, self.device.factory(), &self.text, &local_card, &self.palette)
        })?;
        chrome
            .SetSize(Vector2 {
                X: local.w + SHADOW_PAD * 2.0,
                Y: local.h + SHADOW_PAD * 2.0,
            })
            .map_err(|e| GlassError::BackendUnavailable(format!("SetSize(chrome): {e}")))?;
        chrome
            .SetOffset(Vector3 {
                X: -SHADOW_PAD,
                Y: -SHADOW_PAD,
                Z: 0.0,
            })
            .map_err(|e| GlassError::BackendUnavailable(format!("SetOffset(chrome): {e}")))?;
        container
            .Children()
            .and_then(|c| c.InsertAtTop(&chrome))
            .map_err(|e| GlassError::BackendUnavailable(format!("InsertAtTop(chrome): {e}")))?;

        if let Some(idx) = stagger_idx
            && !card.docked
            && let Some(spring) = self.motion.squircle_expand()
            && let Ok(anim) = self.compositor.CreateSpringScalarAnimation()
        {
            let _ = anim.SetDampingRatio(spring.zeta);
            let _ = anim.SetPeriod(time_span(spring.compositor_period()));
            if card.id == 99 {
                let _ = anim.SetInitialValue(&single(local.x + 28.0)?);
                let _ = anim.SetFinalValue(&single(local.x)?);
                let _ = container.StartAnimation(&HSTRING::from("Offset.X"), &anim);
            } else if card.id == 98 {
                let _ = anim.SetInitialValue(&single(local.y - 24.0)?);
                let _ = anim.SetFinalValue(&single(local.y)?);
                let _ = container.StartAnimation(&HSTRING::from("Offset.Y"), &anim);
            } else {
                let _ = anim.SetInitialValue(&single(local.y + 22.0)?);
                let _ = anim.SetFinalValue(&single(local.y)?);
                let _ = anim.SetDelayTime(time_span(Duration::from_millis((idx as u64) * 22)));
                let _ = anim.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay);
                let _ = container.StartAnimation(&HSTRING::from("Offset.Y"), &anim);
            }
        }

        Ok(InteractiveVisual {
            id: card.id,
            container,
            backdrop,
            chrome,
            surface,
            surf_px: target_px,
            last_spec: card.spec,
            last_card: card.clone(),
            hovered: card.hovered,
            pressed: card.pressed,
        })
    }

    fn build_panel_visual(
        &self,
        panel: &GlassPanelView,
        animate_open: bool,
    ) -> Result<InteractivePanelVisual, GlassError> {
        let local = self.local_rect(panel.spec.rect);
        let scale = self.monitor.scale_factor.max(0.5);
        let container = self
            .compositor
            .CreateContainerVisual()
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateContainerVisual(panel): {e}")))?;
        container
            .SetSize(Vector2 {
                X: local.w,
                Y: local.h,
            })
            .map_err(|e| GlassError::BackendUnavailable(format!("SetSize: {e}")))?;
        container
            .SetOffset(Vector3 {
                X: local.x,
                Y: local.y,
                Z: 0.0,
            })
            .map_err(|e| GlassError::BackendUnavailable(format!("SetOffset: {e}")))?;
        let is_top_panel = local.y < self.monitor.bounds.h * 0.35;
        let _ = container.SetCenterPoint(Vector3 {
            X: local.w * 0.5,
            Y: if is_top_panel { 0.0 } else { local.h },
            Z: 0.0,
        });

        let clip_spec = SquircleSpec::new(
            Rect::new(0.0, 0.0, local.w, local.h),
            panel.spec.clamped_radius(),
            panel.spec.clamped_smoothing(),
        );
        let backdrop = self.attach_backdrop(&container, local, clip_spec)?;

        let target_px = surface_px(local, scale);
        let local_panel = self.local_panel_copy(panel);
        let (chrome, surface) = self.create_chrome_surface(target_px, scale, |dc| {
            paint_panel_content(dc, self.device.factory(), &self.text, &local_panel, &self.palette)
        })?;
        chrome
            .SetSize(Vector2 {
                X: local.w + SHADOW_PAD * 2.0,
                Y: local.h + SHADOW_PAD * 2.0,
            })
            .map_err(|e| GlassError::BackendUnavailable(format!("SetSize(panel chrome): {e}")))?;
        chrome
            .SetOffset(Vector3 {
                X: -SHADOW_PAD,
                Y: -SHADOW_PAD,
                Z: 0.0,
            })
            .map_err(|e| GlassError::BackendUnavailable(format!("SetOffset(panel chrome): {e}")))?;
        container
            .Children()
            .and_then(|c| c.InsertAtTop(&chrome))
            .map_err(|e| GlassError::BackendUnavailable(format!("InsertAtTop(panel chrome): {e}")))?;

        if animate_open {
            let y_drop = if is_top_panel { -18.0 } else { 22.0 };
            self.animate_morph_pulse(&container, 0.92, y_drop, 0.25);
        }

        Ok(InteractivePanelVisual {
            id: panel.id,
            container,
            backdrop,
            chrome,
            surface,
            surf_px: target_px,
            last_spec: panel.spec,
            last_panel: panel.clone(),
        })
    }

    fn attach_backdrop(
        &self,
        container: &ContainerVisual,
        local: Rect,
        clip_spec: SquircleSpec,
    ) -> Result<SpriteVisual, GlassError> {
        let backdrop = self
            .compositor
            .CreateSpriteVisual()
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateSpriteVisual(backdrop): {e}")))?;
        backdrop
            .SetSize(Vector2 {
                X: local.w,
                Y: local.h,
            })
            .map_err(|e| GlassError::BackendUnavailable(format!("SetSize: {e}")))?;
        if let Ok(clip) = create_composition_squircle_clip(&self.compositor, self.device.factory(), clip_spec)
        {
            let _ = backdrop.SetClip(&clip);
        }
        if let Some(brush) = &self.backdrop_brush {
            let _ = backdrop.SetBrush(brush);
        }
        container
            .Children()
            .and_then(|c| c.InsertAtTop(&backdrop))
            .map_err(|e| GlassError::BackendUnavailable(format!("InsertAtTop(backdrop): {e}")))?;
        Ok(backdrop)
    }

    fn create_chrome_surface(
        &self,
        target_px: (i32, i32),
        scale: f32,
        draw: impl FnOnce(&ID2D1DeviceContext) -> Result<(), GlassError>,
    ) -> Result<(SpriteVisual, CompositionDrawingSurface), GlassError> {
        let surface = self
            .comp_gfx
            .CreateDrawingSurface(
                Size {
                    Width: target_px.0 as f32,
                    Height: target_px.1 as f32,
                },
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                DirectXAlphaMode::Premultiplied,
            )
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateDrawingSurface: {e}")))?;
        let mut current_px = target_px;
        repaint_surface_in_place(&surface, &mut current_px, target_px, scale, draw)?;

        let brush = self
            .compositor
            .CreateSurfaceBrushWithSurface(&surface)
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateSurfaceBrush: {e}")))?;
        let _ = brush.SetStretch(CompositionStretch::Fill);
        let visual = self
            .compositor
            .CreateSpriteVisual()
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateSpriteVisual: {e}")))?;
        let _ = visual.SetBrush(&brush);
        Ok((visual, surface))
    }

    fn animate_morph_pulse(
        &self,
        container: &ContainerVisual,
        start_scale: f32,
        y_drop: f32,
        start_opacity: f32,
    ) {
        let Some(spring) = self.motion.squircle_expand() else {
            return;
        };
        let period = time_span(spring.compositor_period());
        if y_drop.abs() > 0.1
            && let Ok(off) = container.Offset()
            && let Ok(anim_y) = self.compositor.CreateSpringScalarAnimation()
            && let (Ok(iv), Ok(fv)) = (single(off.Y + y_drop), single(off.Y))
        {
            let _ = anim_y.SetDampingRatio(spring.zeta);
            let _ = anim_y.SetPeriod(period);
            let _ = anim_y.SetInitialValue(&iv);
            let _ = anim_y.SetFinalValue(&fv);
            let _ = container.StartAnimation(&HSTRING::from("Offset.Y"), &anim_y);
        }
        for axis in ["Scale.X", "Scale.Y"] {
            if let Ok(anim_s) = self.compositor.CreateSpringScalarAnimation()
                && let (Ok(iv), Ok(fv)) = (single(start_scale), single(1.0))
            {
                let _ = anim_s.SetDampingRatio(spring.zeta);
                let _ = anim_s.SetPeriod(period);
                let _ = anim_s.SetInitialValue(&iv);
                let _ = anim_s.SetFinalValue(&fv);
                let _ = container.StartAnimation(&HSTRING::from(axis), &anim_s);
            }
        }
        if let Ok(anim_o) = self.compositor.CreateScalarKeyFrameAnimation() {
            let _ = anim_o.InsertKeyFrame(0.0, start_opacity);
            let _ = anim_o.InsertKeyFrame(1.0, 1.0);
            let _ = anim_o.SetDuration(time_span(std::time::Duration::from_millis(180)));
            let _ = container.StartAnimation(&HSTRING::from("Opacity"), &anim_o);
        }
    }

    fn trigger_ping_ripple(&mut self, spec: SquircleSpec, color: Rgba) {
        if self.motion.squircle_expand().is_none() {
            return;
        }
        let local = self.local_rect(spec.rect);
        let scale = self.monitor.scale_factor.max(0.5);
        let target_px = surface_px(local, scale);

        if self.ping_visual.is_none() || self.ping_surface.is_none() {
            let Ok(surface) = self.comp_gfx.CreateDrawingSurface(
                Size {
                    Width: target_px.0 as f32,
                    Height: target_px.1 as f32,
                },
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                DirectXAlphaMode::Premultiplied,
            ) else {
                return;
            };
            let Ok(brush) = self.compositor.CreateSurfaceBrushWithSurface(&surface) else {
                return;
            };
            let _ = brush.SetStretch(CompositionStretch::Fill);
            let Ok(vis) = self.compositor.CreateSpriteVisual() else {
                return;
            };
            let _ = vis.SetBrush(&brush);
            let _ = vis.SetOpacity(0.0);
            self.ping_surface = Some(surface);
            self.ping_visual = Some(vis);
            self.ping_px = target_px;
        }

        let local_spec = SquircleSpec::new(
            Rect::new(SHADOW_PAD, SHADOW_PAD, local.w, local.h),
            spec.clamped_radius(),
            spec.clamped_smoothing(),
        );
        let factory = self.device.factory();
        if let Some(surface) = &self.ping_surface {
            let c = color.clamped();
            let _ = repaint_surface_in_place(surface, &mut self.ping_px, target_px, scale, |dc| {
                if let Ok(geo) = build_squircle_geometry(factory, local_spec) {
                    let halo = D2D1_COLOR_F {
                        r: c.r,
                        g: c.g,
                        b: c.b,
                        a: 0.36,
                    };
                    let core = D2D1_COLOR_F {
                        r: (c.r + 0.25).min(1.0),
                        g: (c.g + 0.25).min(1.0),
                        b: (c.b + 0.25).min(1.0),
                        a: 0.96,
                    };
                    if let Ok(br) = unsafe { dc.CreateSolidColorBrush(&halo, None) } {
                        unsafe {
                            dc.DrawGeometry(&geo, &br, 4.0, None);
                        }
                    }
                    if let Ok(br) = unsafe { dc.CreateSolidColorBrush(&core, None) } {
                        unsafe {
                            dc.DrawGeometry(&geo, &br, 1.8, None);
                        }
                    }
                }
                Ok(())
            });
        }

        if let Some(vis) = &self.ping_visual {
            let w = local.w + SHADOW_PAD * 2.0;
            let h = local.h + SHADOW_PAD * 2.0;
            let _ = vis.SetSize(Vector2 { X: w, Y: h });
            let _ = vis.SetOffset(Vector3 {
                X: local.x - SHADOW_PAD,
                Y: local.y - SHADOW_PAD,
                Z: 0.0,
            });
            let _ = vis.SetCenterPoint(Vector3 {
                X: w * 0.5,
                Y: h * 0.5,
                Z: 0.0,
            });
            if let Ok(children) = self.root.Children() {
                let _ = children.Remove(vis);
                let _ = children.InsertAtTop(vis);
            }
            for axis in ["Scale.X", "Scale.Y"] {
                if let Ok(anim_s) = self.compositor.CreateScalarKeyFrameAnimation() {
                    let _ = anim_s.InsertKeyFrame(0.0, 0.96);
                    let _ = anim_s.InsertKeyFrame(1.0, 1.24);
                    let _ = anim_s.SetDuration(time_span(Duration::from_millis(340)));
                    let _ = vis.StartAnimation(&HSTRING::from(axis), &anim_s);
                }
            }
            if let Ok(anim_o) = self.compositor.CreateScalarKeyFrameAnimation() {
                let _ = anim_o.InsertKeyFrame(0.0, 0.92);
                let _ = anim_o.InsertKeyFrame(0.35, 0.60);
                let _ = anim_o.InsertKeyFrame(1.0, 0.0);
                let _ = anim_o.SetDuration(time_span(Duration::from_millis(360)));
                let _ = vis.StartAnimation(&HSTRING::from("Opacity"), &anim_o);
            }
        }
    }

    fn animate_hover(&self, container: &ContainerVisual, card: &GlassCardView) {
        let local = self.local_rect(card.spec.rect);
        let target_y = if card.hovered && !card.docked {
            local.y - 2.5
        } else {
            local.y
        };
        if let Some(spring) = self.motion.squircle_hover()
            && let Ok(anim) = self.compositor.CreateSpringScalarAnimation()
        {
            let _ = anim.SetDampingRatio(spring.zeta);
            let _ = anim.SetPeriod(time_span(spring.compositor_period()));
            if let Ok(fv) = single(target_y) {
                let _ = anim.SetFinalValue(&fv);
                let _ = container.StartAnimation(&HSTRING::from("Offset.Y"), &anim);
            }
        } else {
            let _ = container.SetOffset(Vector3 {
                X: local.x,
                Y: target_y,
                Z: 0.0,
            });
        }
    }

    fn animate_press(&self, container: &ContainerVisual, card: &GlassCardView) {
        let target = if card.pressed { 0.96 } else { 1.0 };
        if let Some(spring) = self.motion.squircle_press()
            && let Ok(anim) = self.compositor.CreateSpringScalarAnimation()
        {
            let _ = anim.SetDampingRatio(spring.zeta);
            let _ = anim.SetPeriod(time_span(spring.compositor_period()));
            if let Ok(fv) = single(target) {
                let _ = anim.SetFinalValue(&fv);
                let _ = container.StartAnimation(&HSTRING::from("Scale.X"), &anim);
                let _ = container.StartAnimation(&HSTRING::from("Scale.Y"), &anim);
            }
        } else {
            let _ = container.SetScale(Vector3 {
                X: target,
                Y: target,
                Z: 1.0,
            });
        }
    }

    fn update_input_region(&self, scene: &GlassScene) {
        let scale = self.monitor.scale_factor.max(0.5);
        let mut rects: Vec<SquircleSpec> = Vec::with_capacity(scene.cards.len() + 2);
        if let Some(shell) = scene.bar_shell {
            rects.push(shell);
        }
        rects.extend(scene.cards.iter().map(|c| c.spec));
        if let Some(panel) = &scene.panel {
            rects.push(panel.spec);
        }
        unsafe {
            let mut combined = None;
            for spec in rects {
                let r = self.local_rect(spec.rect);
                let l = (r.x * scale).floor() as i32;
                let t = (r.y * scale).floor() as i32;
                let ri = (r.right() * scale).ceil() as i32;
                let b = (r.bottom() * scale).ceil() as i32;
                let dia = ((spec.clamped_radius() * 2.0) * scale).round() as i32;
                let part = CreateRoundRectRgn(l, t, ri, b, dia, dia);
                if let Some(acc) = combined {
                    CombineRgn(Some(acc), Some(acc), Some(part), RGN_OR);
                    let _ = DeleteObject(part.into());
                } else {
                    combined = Some(part);
                }
            }
            if let Some(rgn) = combined {
                if SetWindowRgn(self.input_hwnd, Some(rgn), false) == 0 {
                    let _ = DeleteObject(rgn.into());
                }
            } else {
                let _ = SetWindowRgn(self.input_hwnd, None, false);
            }
        }
    }
}

/// Runs the live interactive two-window DirectComposition squircle overlay on `monitor`.
pub fn run_interactive_overlay(
    monitor: &MonitorInfo,
    initial_scene: GlassScene,
    initial_palette: GlassPalette,
    initial_motion: MotionProfile,
    auto_close_ms: Option<u64>,
    mut on_event: impl FnMut(OverlayEvent) -> Option<OverlayCommand>,
) -> Result<(), GlassError> {
    let device = GlassDevice::new(false)?;
    let text = TextEngine::new()?;

    let opts = DispatcherQueueOptions {
        dwSize: size_of::<DispatcherQueueOptions>() as u32,
        threadType: DQTYPE_THREAD_CURRENT,
        apartmentType: DQTAT_COM_NONE,
    };
    let _dq: DispatcherQueueController = unsafe { CreateDispatcherQueueController(opts) }
        .map_err(|e| GlassError::BackendUnavailable(format!("CreateDispatcherQueueController: {e}")))?;
    let compositor =
        Compositor::new().map_err(|e| GlassError::BackendUnavailable(format!("Compositor::new: {e}")))?;
    let comp_interop: ICompositorInterop = compositor
        .cast()
        .map_err(|e| GlassError::BackendUnavailable(format!("ICompositorInterop: {e}")))?;
    let comp_gfx = unsafe { comp_interop.CreateGraphicsDevice(device.d2d_device()) }
        .map_err(|e| GlassError::BackendUnavailable(format!("CreateGraphicsDevice: {e}")))?;

    let hinstance: HINSTANCE = unsafe { GetModuleHandleW(None) }
        .map_err(|e| GlassError::BackendUnavailable(format!("GetModuleHandleW: {e}")))?
        .into();

    let display_class = w!("RedemptionBarDisplay");
    let input_class = w!("RedemptionBarInput");
    unsafe {
        let arrow = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(display_wnd_proc),
            hInstance: hinstance,
            hCursor: arrow,
            lpszClassName: display_class,
            ..Default::default()
        });
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(input_wnd_proc),
            hInstance: hinstance,
            hCursor: arrow,
            lpszClassName: input_class,
            ..Default::default()
        });
    }

    let b = monitor.bounds;
    let display_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_TRANSPARENT
                | WS_EX_LAYERED
                | WS_EX_NOACTIVATE,
            display_class,
            w!("Redemption 2.0 Bar Display"),
            WS_POPUP,
            b.x as i32,
            b.y as i32,
            b.w.max(1.0) as i32,
            b.h.max(1.0) as i32,
            None,
            None,
            Some(hinstance),
            None,
        )
    }
    .map_err(|e| GlassError::BackendUnavailable(format!("CreateWindowExW(display): {e}")))?;

    let input_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            input_class,
            w!("Redemption 2.0 Bar Input"),
            WS_POPUP,
            b.x as i32,
            b.y as i32,
            b.w.max(1.0) as i32,
            b.h.max(1.0) as i32,
            None,
            None,
            Some(hinstance),
            None,
        )
    }
    .map_err(|e| {
        unsafe {
            let _ = DestroyWindow(display_hwnd);
            let _ = UnregisterClassW(display_class, Some(hinstance));
            let _ = UnregisterClassW(input_class, Some(hinstance));
        }
        GlassError::BackendUnavailable(format!("CreateWindowExW(input): {e}"))
    })?;

    unsafe {
        let _ = SetLayeredWindowAttributes(display_hwnd, COLORREF(0), 255, LWA_ALPHA);
        let _ = SetLayeredWindowAttributes(input_hwnd, COLORREF(0), 1, LWA_ALPHA);
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(
            display_hwnd,
            DWMWA_USE_HOSTBACKDROPBRUSH,
            (&on as *const BOOL).cast(),
            size_of::<BOOL>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            display_hwnd,
            DWMWA_EXCLUDED_FROM_PEEK,
            (&on as *const BOOL).cast(),
            size_of::<BOOL>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            input_hwnd,
            DWMWA_EXCLUDED_FROM_PEEK,
            (&on as *const BOOL).cast(),
            size_of::<BOOL>() as u32,
        );
    }
    TRACK_SCALE.with_borrow_mut(|s| *s = monitor.scale_factor.max(0.5));
    TRACKING_MOUSE.with_borrow_mut(|b| *b = false);
    WHEEL_ACCUM.with(|c| c.set(0));
    let _ = drain_events();

    let desk_interop: ICompositorDesktopInterop = compositor
        .cast()
        .map_err(|e| GlassError::BackendUnavailable(format!("ICompositorDesktopInterop: {e}")))?;
    let target: DesktopWindowTarget =
        unsafe { desk_interop.CreateDesktopWindowTarget(display_hwnd, true) }
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateDesktopWindowTarget: {e}")))?;

    let root = compositor
        .CreateContainerVisual()
        .map_err(|e| GlassError::BackendUnavailable(format!("CreateContainerVisual: {e}")))?;
    root.SetSize(Vector2 { X: b.w, Y: b.h })
        .map_err(|e| GlassError::BackendUnavailable(format!("SetSize: {e}")))?;
    target
        .SetRoot(&root)
        .map_err(|e| GlassError::BackendUnavailable(format!("SetRoot: {e}")))?;

    let backdrop_brush = HostState::build_backdrop_brush(&compositor, &initial_palette);
    let mut host = HostState {
        compositor,
        comp_gfx,
        root,
        device,
        text,
        monitor: monitor.clone(),
        palette: initial_palette,
        motion: initial_motion,
        backdrop_brush,
        cards: Vec::new(),
        panel: None,
        ping_visual: None,
        ping_surface: None,
        ping_px: (0, 0),
        visible: false,
        input_hwnd,
        display_hwnd,
    };

    host.apply_scene(initial_scene, initial_palette, initial_motion, true)?;

    unsafe {
        SetTimer(Some(input_hwnd), TIMER_TICK, 1000, None);
        if let Some(ms) = auto_close_ms {
            SetTimer(
                Some(input_hwnd),
                TIMER_CLOSE,
                ms.clamp(250, 3_600_000) as u32,
                None,
            );
        }

        let mut msg = MSG::default();
        let mut quit = false;
        let mut had_kb_focus = false;
        while !quit && GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            for ev in drain_events() {
                if let Some(cmd) = on_event(ev) {
                    match cmd {
                        OverlayCommand::Update {
                            scene,
                            palette,
                            motion,
                            keyboard_focus,
                        } => {
                            let _ = host.apply_scene(*scene, palette, motion, false);
                            if keyboard_focus && !had_kb_focus {
                                let _ = SetForegroundWindow(host.input_hwnd);
                            }
                            had_kb_focus = keyboard_focus;
                        }
                        OverlayCommand::Quit => {
                            quit = true;
                            break;
                        }
                    }
                }
            }
        }

        let _ = KillTimer(Some(input_hwnd), TIMER_TICK);
        let _ = KillTimer(Some(input_hwnd), TIMER_CLOSE);
        let _ = DestroyWindow(input_hwnd);
        let _ = DestroyWindow(display_hwnd);
        let _ = UnregisterClassW(input_class, Some(hinstance));
        let _ = UnregisterClassW(display_class, Some(hinstance));
    }

    host.device.trim_idle_resources();
    Ok(())
}
