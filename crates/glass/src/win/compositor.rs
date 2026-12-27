//! Safe, non-destructive DirectComposition preview window rendering squircle liquid-glass islands
//! with host backdrop blur and compositor-thread spring emergence animations.

use crate::win::d2d_path::{create_composition_squircle_clip, paint_squircle_layer};
use crate::win::device::GlassDevice;
use crate::win::effect::BackdropEffect;
use crate::{GlassBoxLayer, GlassError};
use std::time::Duration;
use velvet_core::color::{GlassPalette, Rgba};
use velvet_core::config::Config;
use velvet_core::models::{BarIslandKind, MonitorInfo};
use velvet_core::squircle::{Rect, SquircleSpec};
use velvet_motion::MotionProfile;
use windows::Foundation::{PropertyValue, Size, TimeSpan};
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::System::DispatcherQueueController;
use windows::UI::Color as UiColor;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    AnimationDelayBehavior, CompositionEffectSourceParameter, CompositionStretch, Compositor,
};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;
use windows::Win32::Graphics::Dwm::{
    DWMWA_EXCLUDED_FROM_PEEK, DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::{
    ICompositionDrawingSurfaceInterop, ICompositorDesktopInterop, ICompositorInterop,
};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer, LWA_ALPHA, MSG,
    PostQuitMessage, RegisterClassW, SW_SHOW, SetLayeredWindowAttributes, SetTimer, ShowWindow,
    TranslateMessage, UnregisterClassW, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_TIMER,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::{BOOL, HSTRING, Interface, w};
use windows_numerics::{Vector2, Vector3};

const TIMER_CLOSE: usize = 1;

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

unsafe extern "system" fn preview_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_TIMER => {
                let _ = KillTimer(Some(hwnd), TIMER_CLOSE);
                let _ = DestroyWindow(hwnd);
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

/// Hosts a live DirectComposition visual tree on one borderless per-monitor overlay window.
pub struct CompositionWindow {
    _dq: DispatcherQueueController,
    _target: DesktopWindowTarget,
    hwnd: HWND,
    hinstance: windows::Win32::Foundation::HINSTANCE,
    compositor: Compositor,
}

impl CompositionWindow {
    fn create(bounds: Rect) -> Result<Self, GlassError> {
        let opts = DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        let dq = unsafe { CreateDispatcherQueueController(opts) }
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateDispatcherQueueController: {e}")))?;
        let compositor =
            Compositor::new().map_err(|e| GlassError::BackendUnavailable(format!("Compositor::new: {e}")))?;

        let hinstance: windows::Win32::Foundation::HINSTANCE = unsafe { GetModuleHandleW(None) }
            .map_err(|e| GlassError::BackendUnavailable(format!("GetModuleHandleW: {e}")))?
            .into();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(preview_wnd_proc),
            hInstance: hinstance,
            lpszClassName: w!("RedemptionGlassHost"),
            ..Default::default()
        };
        unsafe { RegisterClassW(&wc) };

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                w!("RedemptionGlassHost"),
                w!("Redemption 2.0 Glass Preview"),
                WS_POPUP,
                bounds.x as i32,
                bounds.y as i32,
                bounds.w.max(1.0) as i32,
                bounds.h.max(1.0) as i32,
                None,
                None,
                Some(hinstance),
                None,
            )
        }
        .map_err(|e| GlassError::BackendUnavailable(format!("CreateWindowExW: {e}")))?;

        unsafe {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            let on = BOOL(1);
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_HOSTBACKDROPBRUSH,
                (&on as *const BOOL).cast(),
                size_of::<BOOL>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_EXCLUDED_FROM_PEEK,
                (&on as *const BOOL).cast(),
                size_of::<BOOL>() as u32,
            );
        }

        let interop: ICompositorDesktopInterop = compositor
            .cast()
            .map_err(|e| GlassError::BackendUnavailable(format!("ICompositorDesktopInterop: {e}")))?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, true) }
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateDesktopWindowTarget: {e}")))?;

        Ok(Self {
            _dq: dq,
            _target: target,
            hwnd,
            hinstance,
            compositor,
        })
    }
}

impl Drop for CompositionWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = UnregisterClassW(w!("RedemptionGlassHost"), Some(self.hinstance));
        }
    }
}

/// Shows a safe, non-destructive DirectComposition liquid-glass squircle bar preview.
///
/// Closes automatically after `duration_ms`, on clicking anywhere on the overlay, or on `Esc`.
pub fn run_glass_preview(
    config: &Config,
    monitor: &MonitorInfo,
    islands: &[(BarIslandKind, SquircleSpec)],
    duration_ms: u64,
) -> Result<(), GlassError> {
    let device = GlassDevice::new(false)?;
    let palette = GlassPalette::from_theme(config.theme, GlassPalette::default_accent());
    let motion = MotionProfile::new(config.motion.style, config.motion.reduced_motion);
    let win = CompositionWindow::create(monitor.bounds)?;

    let comp_interop: ICompositorInterop = win
        .compositor
        .cast()
        .map_err(|e| GlassError::BackendUnavailable(format!("ICompositorInterop: {e}")))?;
    let comp_gfx = unsafe { comp_interop.CreateGraphicsDevice(device.d2d_device()) }
        .map_err(|e| GlassError::BackendUnavailable(format!("CreateGraphicsDevice: {e}")))?;

    let root = win
        .compositor
        .CreateContainerVisual()
        .map_err(|e| GlassError::BackendUnavailable(format!("CreateContainerVisual: {e}")))?;
    root.SetSize(Vector2 {
        X: monitor.bounds.w,
        Y: monitor.bounds.h,
    })
    .map_err(|e| GlassError::BackendUnavailable(format!("SetSize: {e}")))?;
    win._target
        .SetRoot(&root)
        .map_err(|e| GlassError::BackendUnavailable(format!("SetRoot: {e}")))?;

    let children = root
        .Children()
        .map_err(|e| GlassError::BackendUnavailable(format!("Children: {e}")))?;
    let scale = monitor.scale_factor.max(0.5);

    for (idx, (_kind, world_spec)) in islands.iter().enumerate() {
        let local_rect = Rect::new(
            world_spec.rect.x - monitor.bounds.x,
            world_spec.rect.y - monitor.bounds.y,
            world_spec.rect.w,
            world_spec.rect.h,
        );
        let pad = 28.0_f32;
        let container = win
            .compositor
            .CreateContainerVisual()
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateContainerVisual: {e}")))?;
        container
            .SetSize(Vector2 {
                X: local_rect.w,
                Y: local_rect.h,
            })
            .map_err(|e| GlassError::BackendUnavailable(format!("SetSize: {e}")))?;
        container
            .SetOffset(Vector3 {
                X: local_rect.x,
                Y: local_rect.y,
                Z: 0.0,
            })
            .map_err(|e| GlassError::BackendUnavailable(format!("SetOffset: {e}")))?;

        // 1. Live host backdrop blur visual clipped to the exact squircle contour.
        let backdrop_visual = win
            .compositor
            .CreateSpriteVisual()
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateSpriteVisual: {e}")))?;
        backdrop_visual
            .SetSize(Vector2 {
                X: local_rect.w,
                Y: local_rect.h,
            })
            .map_err(|e| GlassError::BackendUnavailable(format!("SetSize: {e}")))?;
        let clip_spec = SquircleSpec::new(
            Rect::new(0.0, 0.0, local_rect.w, local_rect.h),
            world_spec.clamped_radius(),
            world_spec.clamped_smoothing(),
        );
        if let Ok(clip) = create_composition_squircle_clip(&win.compositor, device.factory(), clip_spec) {
            let _ = backdrop_visual.SetClip(&clip);
        }
        if let Ok(host_brush) = win.compositor.CreateHostBackdropBrush() {
            let src_name = HSTRING::from("behind");
            if let Ok(param) = CompositionEffectSourceParameter::Create(&src_name)
                && let Ok(src_iface) = param.cast::<IGraphicsEffectSource>()
                && let Ok(blurred_src) =
                    BackdropEffect::gaussian_blur(src_iface, 24.0).cast::<IGraphicsEffectSource>()
                && let Ok(factory) = win
                    .compositor
                    .CreateEffectFactory(&BackdropEffect::saturation(blurred_src, palette.saturation_boost))
                && let Ok(fx_brush) = factory.CreateBrush()
                && fx_brush.SetSourceParameter(&src_name, &host_brush).is_ok()
            {
                let _ = backdrop_visual.SetBrush(&fx_brush);
            } else if let Ok(param) = CompositionEffectSourceParameter::Create(&src_name)
                && let Ok(src_iface) = param.cast::<IGraphicsEffectSource>()
                && let Ok(factory) = win
                    .compositor
                    .CreateEffectFactory(&BackdropEffect::saturation(src_iface, palette.saturation_boost))
                && let Ok(fx_brush) = factory.CreateBrush()
                && fx_brush.SetSourceParameter(&src_name, &host_brush).is_ok()
            {
                let _ = backdrop_visual.SetBrush(&fx_brush);
            } else {
                let _ = backdrop_visual.SetBrush(&host_brush);
            }
        } else if let Ok(solid) = win
            .compositor
            .CreateColorBrushWithColor(ui_color(palette.tint_bottom))
        {
            let _ = backdrop_visual.SetBrush(&solid);
        }
        container
            .Children()
            .and_then(|c| c.InsertAtTop(&backdrop_visual))
            .map_err(|e| GlassError::BackendUnavailable(format!("InsertAtTop(backdrop): {e}")))?;

        // 2. Direct2D surface holding SDF shadow, vertical tint gradient, micro-grain, and Fresnel rim.
        let surf_w = ((local_rect.w + pad * 2.0) * scale).ceil().max(1.0);
        let surf_h = ((local_rect.h + pad * 2.0) * scale).ceil().max(1.0);
        let surface = comp_gfx
            .CreateDrawingSurface(
                Size {
                    Width: surf_w,
                    Height: surf_h,
                },
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                DirectXAlphaMode::Premultiplied,
            )
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateDrawingSurface: {e}")))?;
        let surf_interop: ICompositionDrawingSurfaceInterop = surface
            .cast()
            .map_err(|e| GlassError::BackendUnavailable(format!("ICompositionDrawingSurfaceInterop: {e}")))?;

        let mut origin = POINT::default();
        let dc: ID2D1DeviceContext = unsafe { surf_interop.BeginDraw(None, &mut origin) }
            .map_err(|e| GlassError::BackendUnavailable(format!("BeginDraw: {e}")))?;
        let layer_spec = SquircleSpec::new(
            Rect::new(pad, pad, local_rect.w, local_rect.h),
            world_spec.clamped_radius(),
            world_spec.clamped_smoothing(),
        );
        let glass_layer = GlassBoxLayer::new(layer_spec, palette);
        unsafe {
            dc.SetDpi(96.0, 96.0);
            dc.SetTransform(&windows_numerics::Matrix3x2 {
                M11: scale,
                M12: 0.0,
                M21: 0.0,
                M22: scale,
                M31: origin.x as f32,
                M32: origin.y as f32,
            });
            dc.Clear(None);
        }
        let paint_res = paint_squircle_layer(&dc, device.factory(), &glass_layer);
        let end_res = unsafe { surf_interop.EndDraw() };
        paint_res?;
        end_res.map_err(|e| GlassError::BackendUnavailable(format!("EndDraw: {e}")))?;

        let brush = win
            .compositor
            .CreateSurfaceBrushWithSurface(&surface)
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateSurfaceBrush: {e}")))?;
        let _ = brush.SetStretch(CompositionStretch::Fill);
        let chrome = win
            .compositor
            .CreateSpriteVisual()
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateSpriteVisual(chrome): {e}")))?;
        chrome
            .SetSize(Vector2 {
                X: local_rect.w + pad * 2.0,
                Y: local_rect.h + pad * 2.0,
            })
            .map_err(|e| GlassError::BackendUnavailable(format!("SetSize: {e}")))?;
        chrome
            .SetOffset(Vector3 {
                X: -pad,
                Y: -pad,
                Z: 0.0,
            })
            .map_err(|e| GlassError::BackendUnavailable(format!("SetOffset: {e}")))?;
        let _ = chrome.SetBrush(&brush);
        container
            .Children()
            .and_then(|c| c.InsertAtTop(&chrome))
            .map_err(|e| GlassError::BackendUnavailable(format!("InsertAtTop(chrome): {e}")))?;

        // 3. Compositor-thread staggered spring emergence animation.
        if let Some(spring) = motion.squircle_expand()
            && let Ok(anim) = win.compositor.CreateSpringScalarAnimation()
        {
            let _ = anim.SetDampingRatio(spring.zeta);
            let _ = anim.SetPeriod(time_span(spring.compositor_period()));
            let _ = anim.SetInitialValue(&single(local_rect.y + 36.0)?);
            let _ = anim.SetFinalValue(&single(local_rect.y)?);
            let _ = anim.SetDelayTime(time_span(Duration::from_millis((idx as u64) * 35)));
            let _ = anim.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay);
            let _ = container.StartAnimation(&HSTRING::from("Offset.Y"), &anim);
        }

        children
            .InsertAtTop(&container)
            .map_err(|e| GlassError::BackendUnavailable(format!("InsertAtTop(container): {e}")))?;
    }

    unsafe {
        let _ = ShowWindow(win.hwnd, SW_SHOW);
        SetTimer(
            Some(win.hwnd),
            TIMER_CLOSE,
            duration_ms.clamp(500, 60_000) as u32,
            None,
        );
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    device.trim_idle_resources();
    Ok(())
}
