//! DirectWrite typography, crisp Direct2D vector glyphs, and card/panel content painting.

use crate::GlassError;
use crate::scene::{GlassButtonIcon, GlassCardView, GlassGlyph, GlassPanelView, GlassTileKind};
use crate::win::d2d_path::{build_squircle_geometry, paint_solid_azure_bar, vec2, vertical_gradient_brush};
use velvet_core::color::{GlassPalette, Rgba, ThemeMode};
use velvet_core::squircle::Rect;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
    D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ROUNDED_RECT, ID2D1DeviceContext, ID2D1Factory1,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_READING_DIRECTION_LEFT_TO_RIGHT,
    DWRITE_READING_DIRECTION_RIGHT_TO_LEFT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_core::{HSTRING, w};

fn d2d_color(c: Rgba) -> D2D1_COLOR_F {
    let c = c.clamped();
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn d2d_rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn rounded_rect(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}

/// Cached DirectWrite text formats shared by all islands and panels.
pub struct TextEngine {
    pub title: IDWriteTextFormat,
    pub body: IDWriteTextFormat,
    pub body_medium: IDWriteTextFormat,
    pub caption: IDWriteTextFormat,
    pub mono: IDWriteTextFormat,
    rtl: std::cell::Cell<bool>,
}

impl TextEngine {
    pub fn new() -> Result<Self, GlassError> {
        let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
            .map_err(|e| GlassError::BackendUnavailable(format!("DWriteCreateFactory: {e}")))?;

        let make = |family: &HSTRING, weight, size: f32| -> Result<IDWriteTextFormat, GlassError> {
            let fmt = unsafe {
                factory.CreateTextFormat(
                    family,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-US"),
                )
            }
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateTextFormat: {e}")))?;
            unsafe {
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let _ = fmt.SetTrimming(&trimming, None);
            }
            Ok(fmt)
        };

        let ui = HSTRING::from("Segoe UI Variable");
        let mono = HSTRING::from("Cascadia Mono");
        Ok(Self {
            title: make(&ui, DWRITE_FONT_WEIGHT_SEMI_BOLD, 15.5)?,
            body: make(&ui, DWRITE_FONT_WEIGHT_REGULAR, 12.5)?,
            body_medium: make(&ui, DWRITE_FONT_WEIGHT_MEDIUM, 12.5)?,
            caption: make(&ui, DWRITE_FONT_WEIGHT_REGULAR, 10.5)?,
            mono: make(&mono, DWRITE_FONT_WEIGHT_MEDIUM, 11.5)?,
            rtl: std::cell::Cell::new(false),
        })
    }

    pub fn set_rtl(&self, rtl: bool) {
        self.rtl.set(rtl);
        let dir = if rtl {
            DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
        } else {
            DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
        };
        unsafe {
            let _ = self.title.SetReadingDirection(dir);
            let _ = self.body.SetReadingDirection(dir);
            let _ = self.body_medium.SetReadingDirection(dir);
            let _ = self.caption.SetReadingDirection(dir);
            let _ = self.mono.SetReadingDirection(dir);
        }
    }

    pub fn draw_text(
        &self,
        dc: &ID2D1DeviceContext,
        format: &IDWriteTextFormat,
        text: &str,
        rect: Rect,
        color: Rgba,
        align: TextAlign,
    ) {
        if text.is_empty() || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let brush = match unsafe { dc.CreateSolidColorBrush(&d2d_color(color), None) } {
            Ok(b) => b,
            Err(_) => return,
        };
        // Alignment is always physical (Left/Right on screen) regardless of reading direction.
        let rtl = self.rtl.get();
        let dw_align = match (align, rtl) {
            (TextAlign::Left, false) | (TextAlign::Right, true) => DWRITE_TEXT_ALIGNMENT_LEADING,
            (TextAlign::Right, false) | (TextAlign::Left, true) => DWRITE_TEXT_ALIGNMENT_TRAILING,
            (TextAlign::Center, _) => DWRITE_TEXT_ALIGNMENT_CENTER,
        };
        unsafe {
            let _ = format.SetTextAlignment(dw_align);
            let utf16: Vec<u16> = text.encode_utf16().collect();
            dc.DrawText(
                &utf16,
                format,
                &d2d_rect(rect),
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

fn draw_icon_bitmap(dc: &ID2D1DeviceContext, bmp: &velvet_core::models::IconBitmap, rect: Rect) -> bool {
    if bmp.width == 0 || bmp.height == 0 || bmp.premul_bgra.len() != (bmp.width * bmp.height * 4) as usize {
        return false;
    }
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
        colorContext: std::mem::ManuallyDrop::new(None),
    };
    let Ok(d2d_bmp) = (unsafe {
        dc.CreateBitmap(
            D2D_SIZE_U {
                width: bmp.width,
                height: bmp.height,
            },
            Some(bmp.premul_bgra.as_ptr().cast()),
            bmp.width * 4,
            &props,
        )
    }) else {
        return false;
    };
    let dst = d2d_rect(rect);
    unsafe {
        windows::Win32::Graphics::Direct2D::ID2D1RenderTarget::DrawBitmap(
            dc,
            &d2d_bmp,
            Some(&dst),
            1.0,
            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            None,
        );
    }
    true
}

fn draw_fallback_app_icon(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    app_id: &str,
    rect: Rect,
    palette: &GlassPalette,
) {
    let low = app_id.to_ascii_lowercase();
    let cx = rect.center().x;
    let cy = rect.center().y;
    let s = rect.w.min(rect.h);
    let r = s * 0.48;

    if low.contains("chrome") {
        // Futuristic Chrome tri-sector ring + glowing cyan orb.
        fill_solid_rect(
            dc,
            Rect::new(cx - r, cy - r, r * 2.0, r * 2.0),
            r,
            Rgba::new(0.92, 0.24, 0.22, 0.98),
        );
        fill_triangle(
            dc,
            factory,
            (cx, cy),
            (cx + r * 0.98, cy - r * 0.15),
            (cx + r * 0.25, cy + r * 1.0),
            Rgba::new(0.99, 0.78, 0.12, 0.98),
        );
        fill_triangle(
            dc,
            factory,
            (cx, cy),
            (cx + r * 0.20, cy + r * 1.0),
            (cx - r * 0.95, cy + r * 0.35),
            Rgba::new(0.18, 0.72, 0.36, 0.98),
        );
        fill_solid_rect(
            dc,
            Rect::new(cx - r * 0.48, cy - r * 0.48, r * 0.96, r * 0.96),
            r * 0.48,
            Rgba::new(0.98, 0.99, 1.0, 0.98),
        );
        fill_solid_rect(
            dc,
            Rect::new(cx - r * 0.34, cy - r * 0.34, r * 0.68, r * 0.68),
            r * 0.34,
            Rgba::new(0.16, 0.56, 0.98, 0.98),
        );
    } else if low.contains("code") || low.contains("vscode") {
        let box_r = Rect::new(cx - r * 0.96, cy - r * 0.96, r * 1.92, r * 1.92);
        fill_solid_rect(dc, box_r, r * 0.36, Rgba::new(0.08, 0.18, 0.34, 0.96));
        stroke_solid_rect(dc, box_r, r * 0.36, 1.0, Rgba::new(0.24, 0.68, 1.0, 0.68));
        if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
            && let Ok(sink) = unsafe { geo.Open() }
        {
            unsafe {
                sink.BeginFigure(vec2(cx - r * 0.52, cy - r * 0.32), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddLine(vec2(cx + r * 0.38, cy + r * 0.46));
                sink.AddLine(vec2(cx + r * 0.38, cy - r * 0.46));
                sink.AddLine(vec2(cx - r * 0.52, cy + r * 0.32));
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            if unsafe { sink.Close() }.is_ok()
                && let Ok(br) =
                    unsafe { dc.CreateSolidColorBrush(&d2d_color(Rgba::new(0.18, 0.68, 1.0, 0.99)), None) }
            {
                unsafe {
                    dc.DrawGeometry(&geo, &br, 2.6, None);
                }
            }
        }
    } else if low.contains("terminal") || low.contains("powershell") || low.contains("wt") {
        let box_r = Rect::new(cx - r * 0.98, cy - r * 0.84, r * 1.96, r * 1.68);
        fill_solid_rect(dc, box_r, r * 0.30, Rgba::new(0.09, 0.11, 0.16, 0.98));
        stroke_solid_rect(dc, box_r, r * 0.30, 1.0, Rgba::new(0.55, 0.72, 0.95, 0.55));
        if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
            && let Ok(sink) = unsafe { geo.Open() }
        {
            unsafe {
                sink.BeginFigure(vec2(cx - r * 0.52, cy - r * 0.28), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddLine(vec2(cx - r * 0.12, cy));
                sink.AddLine(vec2(cx - r * 0.52, cy + r * 0.28));
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            if unsafe { sink.Close() }.is_ok()
                && let Ok(br) =
                    unsafe { dc.CreateSolidColorBrush(&d2d_color(Rgba::new(0.38, 0.88, 1.0, 0.98)), None) }
            {
                unsafe {
                    dc.DrawGeometry(&geo, &br, 2.0, None);
                }
            }
        }
        fill_solid_rect(
            dc,
            Rect::new(cx + r * 0.04, cy + r * 0.16, r * 0.48, 2.2),
            1.1,
            Rgba::new(0.95, 0.97, 1.0, 0.95),
        );
    } else if low.contains("steam") {
        fill_solid_rect(
            dc,
            Rect::new(cx - r, cy - r, r * 2.0, r * 2.0),
            r,
            Rgba::new(0.07, 0.18, 0.38, 0.98),
        );
        stroke_solid_rect(
            dc,
            Rect::new(cx - r, cy - r, r * 2.0, r * 2.0),
            r,
            1.0,
            Rgba::new(0.45, 0.74, 1.0, 0.55),
        );
        if let Ok(br) =
            unsafe { dc.CreateSolidColorBrush(&d2d_color(Rgba::new(0.95, 0.97, 1.0, 0.96)), None) }
        {
            unsafe {
                dc.DrawLine(
                    vec2(cx - r * 0.68, cy + r * 0.22),
                    vec2(cx + r * 0.24, cy - r * 0.22),
                    &br,
                    3.0,
                    None,
                );
            }
        }
        fill_solid_rect(
            dc,
            Rect::new(cx + r * 0.02, cy - r * 0.54, r * 0.62, r * 0.62),
            r * 0.31,
            Rgba::new(0.95, 0.97, 1.0, 0.98),
        );
        fill_solid_rect(
            dc,
            Rect::new(cx + r * 0.16, cy - r * 0.40, r * 0.34, r * 0.34),
            r * 0.17,
            Rgba::new(0.07, 0.18, 0.38, 0.98),
        );
        fill_solid_rect(
            dc,
            Rect::new(cx - r * 0.62, cy + r * 0.04, r * 0.44, r * 0.44),
            r * 0.22,
            Rgba::new(0.95, 0.97, 1.0, 0.96),
        );
    } else if low.contains("edge") {
        fill_solid_rect(
            dc,
            Rect::new(cx - r, cy - r, r * 2.0, r * 2.0),
            r,
            Rgba::new(0.10, 0.68, 0.92, 0.98),
        );
        fill_solid_rect(
            dc,
            Rect::new(cx - r * 0.7, cy - r * 0.9, r * 1.4, r * 0.9),
            r * 0.45,
            Rgba::new(0.22, 0.88, 0.64, 0.95),
        );
        fill_solid_rect(
            dc,
            Rect::new(cx - r * 0.24, cy - r * 0.24, r * 0.76, r * 0.76),
            r * 0.38,
            Rgba::new(0.06, 0.20, 0.42, 0.92),
        );
    } else if low.contains("spotify") {
        fill_solid_rect(
            dc,
            Rect::new(cx - r, cy - r, r * 2.0, r * 2.0),
            r,
            Rgba::new(0.12, 0.84, 0.38, 0.98),
        );
        for (dy, w) in [(-r * 0.28, r * 1.05), (r * 0.02, r * 0.86), (r * 0.30, r * 0.66)] {
            fill_solid_rect(
                dc,
                Rect::new(cx - w * 0.5, cy + dy, w, 1.9),
                0.95,
                Rgba::new(0.05, 0.14, 0.07, 0.95),
            );
        }
    } else if low.contains("defender") || low.contains("security") {
        // Crisp Azure Windows Security shield icon.
        if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
            && let Ok(sink) = unsafe { geo.Open() }
        {
            unsafe {
                sink.BeginFigure(vec2(cx, cy - r * 0.92), D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(vec2(cx + r * 0.78, cy - r * 0.56));
                sink.AddLine(vec2(cx + r * 0.72, cy + r * 0.14));
                sink.AddLine(vec2(cx, cy + r * 0.92));
                sink.AddLine(vec2(cx - r * 0.72, cy + r * 0.14));
                sink.AddLine(vec2(cx - r * 0.78, cy - r * 0.56));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
            if unsafe { sink.Close() }.is_ok() {
                if let Ok(fill) =
                    unsafe { dc.CreateSolidColorBrush(&d2d_color(Rgba::new(0.0, 0.471, 0.831, 0.95)), None) }
                {
                    unsafe {
                        dc.FillGeometry(&geo, &fill, None);
                    }
                }
                if let Ok(br) =
                    unsafe { dc.CreateSolidColorBrush(&d2d_color(Rgba::new(0.361, 0.784, 1.0, 0.95)), None) }
                {
                    unsafe {
                        dc.DrawGeometry(&geo, &br, 1.1, None);
                    }
                }
            }
        }
        // Subtle checkmark inside shield.
        if let Ok(br) =
            unsafe { dc.CreateSolidColorBrush(&d2d_color(Rgba::new(0.98, 0.99, 1.0, 0.98)), None) }
        {
            unsafe {
                dc.DrawLine(
                    vec2(cx - r * 0.30, cy + r * 0.02),
                    vec2(cx - r * 0.06, cy + r * 0.28),
                    &br,
                    1.7,
                    None,
                );
                dc.DrawLine(
                    vec2(cx - r * 0.06, cy + r * 0.28),
                    vec2(cx + r * 0.36, cy - r * 0.24),
                    &br,
                    1.7,
                    None,
                );
            }
        }
    } else if low.contains("epic") {
        // Minimal monochrome Epic Games Launcher shield badge.
        if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
            && let Ok(sink) = unsafe { geo.Open() }
        {
            unsafe {
                sink.BeginFigure(vec2(cx - r * 0.72, cy - r * 0.88), D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(vec2(cx + r * 0.72, cy - r * 0.88));
                sink.AddLine(vec2(cx + r * 0.72, cy + r * 0.44));
                sink.AddLine(vec2(cx, cy + r * 0.90));
                sink.AddLine(vec2(cx - r * 0.72, cy + r * 0.44));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
            if unsafe { sink.Close() }.is_ok() {
                if let Ok(fill) =
                    unsafe { dc.CreateSolidColorBrush(&d2d_color(Rgba::new(0.14, 0.16, 0.20, 0.98)), None) }
                {
                    unsafe {
                        dc.FillGeometry(&geo, &fill, None);
                    }
                }
                if let Ok(br) =
                    unsafe { dc.CreateSolidColorBrush(&d2d_color(Rgba::new(0.92, 0.95, 0.99, 0.88)), None) }
                {
                    unsafe {
                        dc.DrawGeometry(&geo, &br, 1.1, None);
                    }
                }
            }
        }
        // Clean geometric "E" glyph.
        let fg = Rgba::new(0.96, 0.97, 0.99, 0.98);
        fill_solid_rect(
            dc,
            Rect::new(cx - r * 0.30, cy - r * 0.46, r * 0.18, r * 0.82),
            0.8,
            fg,
        );
        fill_solid_rect(
            dc,
            Rect::new(cx - r * 0.30, cy - r * 0.46, r * 0.60, r * 0.16),
            0.8,
            fg,
        );
        fill_solid_rect(
            dc,
            Rect::new(cx - r * 0.30, cy - r * 0.12, r * 0.48, r * 0.15),
            0.8,
            fg,
        );
        fill_solid_rect(
            dc,
            Rect::new(cx - r * 0.30, cy + r * 0.20, r * 0.60, r * 0.16),
            0.8,
            fg,
        );
    } else if low.contains("discord") {
        let box_r = Rect::new(cx - r * 0.92, cy - r * 0.92, r * 1.84, r * 1.84);
        fill_solid_rect(dc, box_r, r * 0.48, Rgba::new(0.345, 0.396, 0.949, 0.98));
        fill_solid_rect(
            dc,
            Rect::new(cx - r * 0.42, cy - r * 0.20, r * 0.24, r * 0.28),
            r * 0.12,
            Rgba::new(1.0, 1.0, 1.0, 0.98),
        );
        fill_solid_rect(
            dc,
            Rect::new(cx + r * 0.18, cy - r * 0.20, r * 0.24, r * 0.28),
            r * 0.12,
            Rgba::new(1.0, 1.0, 1.0, 0.98),
        );
    } else if low.contains("explorer") {
        fill_solid_rect(
            dc,
            Rect::new(cx - r * 0.9, cy - r * 0.72, r * 0.8, r * 0.44),
            2.5,
            Rgba::new(0.90, 0.62, 0.12, 1.0),
        );
        fill_solid_rect(
            dc,
            Rect::new(cx - r * 0.9, cy - r * 0.44, r * 1.8, r * 1.24),
            4.0,
            Rgba::new(1.0, 0.80, 0.26, 1.0),
        );
    } else {
        // Futuristic neon squircle prism fallback (never plain text).
        let box_r = Rect::new(cx - r * 0.86, cy - r * 0.86, r * 1.72, r * 1.72);
        fill_solid_rect(dc, box_r, r * 0.42, palette.accent.with_alpha(0.32));
        stroke_solid_rect(dc, box_r, r * 0.42, 1.3, palette.accent.with_alpha(0.92));
        fill_solid_rect(
            dc,
            Rect::new(cx - 3.5, cy - 3.5, 7.0, 7.0),
            3.5,
            Rgba::new(0.98, 0.99, 1.0, 0.95),
        );
    }
}

fn draw_button_icon(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    icon: GlassButtonIcon,
    rect: Rect,
    color: Rgba,
    accent: Rgba,
) {
    let cx = rect.center().x;
    let cy = rect.center().y;
    let half = (rect.w.min(rect.h) * 0.34).clamp(6.0, 9.5);
    match icon {
        GlassButtonIcon::None => {}
        GlassButtonIcon::Prev => {
            fill_solid_rect(
                dc,
                Rect::new(cx - half * 0.88, cy - half * 0.72, 2.4, half * 1.44),
                1.2,
                color,
            );
            fill_triangle(
                dc,
                factory,
                (cx + half * 0.82, cy - half * 0.72),
                (cx - half * 0.42, cy),
                (cx + half * 0.82, cy + half * 0.72),
                color,
            );
        }
        GlassButtonIcon::Next => {
            fill_triangle(
                dc,
                factory,
                (cx - half * 0.82, cy - half * 0.72),
                (cx + half * 0.42, cy),
                (cx - half * 0.82, cy + half * 0.72),
                color,
            );
            fill_solid_rect(
                dc,
                Rect::new(cx + half * 0.62, cy - half * 0.72, 2.4, half * 1.44),
                1.2,
                color,
            );
        }
        GlassButtonIcon::Play => {
            fill_triangle(
                dc,
                factory,
                (cx - half * 0.56, cy - half * 0.82),
                (cx + half * 0.86, cy),
                (cx - half * 0.56, cy + half * 0.82),
                color,
            );
        }
        GlassButtonIcon::Pause => {
            fill_solid_rect(
                dc,
                Rect::new(cx - half * 0.62, cy - half * 0.76, half * 0.42, half * 1.52),
                1.8,
                color,
            );
            fill_solid_rect(
                dc,
                Rect::new(cx + half * 0.20, cy - half * 0.76, half * 0.42, half * 1.52),
                1.8,
                color,
            );
        }
        GlassButtonIcon::SoundOn => {
            fill_solid_rect(
                dc,
                Rect::new(cx - half * 0.90, cy - half * 0.34, half * 0.42, half * 0.68),
                1.2,
                color,
            );
            fill_triangle(
                dc,
                factory,
                (cx - half * 0.56, cy - half * 0.32),
                (cx - half * 0.04, cy - half * 0.76),
                (cx - half * 0.04, cy + half * 0.76),
                color,
            );
            fill_triangle(
                dc,
                factory,
                (cx - half * 0.56, cy + half * 0.32),
                (cx - half * 0.04, cy + half * 0.76),
                (cx - half * 0.56, cy - half * 0.32),
                color,
            );
            for (dx, h) in [(half * 0.28, half * 0.68), (half * 0.68, half * 1.22)] {
                fill_solid_rect(dc, Rect::new(cx + dx, cy - h * 0.5, 2.0, h), 1.0, accent);
            }
        }
        GlassButtonIcon::SoundOff => {
            fill_solid_rect(
                dc,
                Rect::new(cx - half * 0.88, cy - half * 0.34, half * 0.40, half * 0.68),
                1.2,
                color.with_alpha(0.75),
            );
            fill_triangle(
                dc,
                factory,
                (cx - half * 0.56, cy - half * 0.32),
                (cx - half * 0.08, cy - half * 0.72),
                (cx - half * 0.08, cy + half * 0.72),
                color.with_alpha(0.75),
            );
            fill_diag_x(
                dc,
                factory,
                cx + half * 0.48,
                cy,
                half * 0.34,
                1.0,
                Rgba::new(1.0, 0.42, 0.46, 0.96),
            );
        }
        GlassButtonIcon::Back | GlassButtonIcon::PagePrev => {
            if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                && let Ok(sink) = unsafe { geo.Open() }
            {
                unsafe {
                    sink.BeginFigure(vec2(cx + half * 0.32, cy - half * 0.68), D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddLine(vec2(cx - half * 0.42, cy));
                    sink.AddLine(vec2(cx + half * 0.32, cy + half * 0.68));
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                if unsafe { sink.Close() }.is_ok()
                    && let Ok(br) = unsafe { dc.CreateSolidColorBrush(&d2d_color(color), None) }
                {
                    unsafe {
                        dc.DrawGeometry(&geo, &br, 2.1, None);
                    }
                }
            }
            if icon == GlassButtonIcon::Back {
                fill_solid_rect(
                    dc,
                    Rect::new(cx - half * 0.32, cy - 1.05, half * 1.12, 2.1),
                    1.0,
                    color,
                );
            }
        }
        GlassButtonIcon::PageNext => {
            if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                && let Ok(sink) = unsafe { geo.Open() }
            {
                unsafe {
                    sink.BeginFigure(vec2(cx - half * 0.32, cy - half * 0.68), D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddLine(vec2(cx + half * 0.42, cy));
                    sink.AddLine(vec2(cx - half * 0.32, cy + half * 0.68));
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                if unsafe { sink.Close() }.is_ok()
                    && let Ok(br) = unsafe { dc.CreateSolidColorBrush(&d2d_color(color), None) }
                {
                    unsafe {
                        dc.DrawGeometry(&geo, &br, 2.1, None);
                    }
                }
            }
        }
        GlassButtonIcon::Up => {
            if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                && let Ok(sink) = unsafe { geo.Open() }
            {
                unsafe {
                    sink.BeginFigure(vec2(cx - half * 0.64, cy - half * 0.08), D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddLine(vec2(cx, cy - half * 0.72));
                    sink.AddLine(vec2(cx + half * 0.64, cy - half * 0.08));
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                if unsafe { sink.Close() }.is_ok()
                    && let Ok(br) = unsafe { dc.CreateSolidColorBrush(&d2d_color(color), None) }
                {
                    unsafe {
                        dc.DrawGeometry(&geo, &br, 2.1, None);
                    }
                }
            }
            fill_solid_rect(
                dc,
                Rect::new(cx - 1.05, cy - half * 0.62, 2.1, half * 1.38),
                1.0,
                color,
            );
        }
        GlassButtonIcon::Close => {
            fill_diag_x(dc, factory, cx, cy, half * 0.54, 1.15, color);
        }
        GlassButtonIcon::Drives => {
            for dy in [-half * 0.52, half * 0.14] {
                let drect = Rect::new(cx - half * 0.84, cy + dy, half * 1.68, half * 0.54);
                stroke_solid_rect(dc, drect, 2.2, 1.4, color);
                fill_solid_rect(
                    dc,
                    Rect::new(drect.right() - 5.0, drect.center().y - 1.4, 2.8, 2.8),
                    1.4,
                    accent,
                );
            }
        }
        GlassButtonIcon::Wifi => {
            let wy = cy + half * 0.52;
            fill_solid_rect(dc, Rect::new(cx - 1.8, wy - 1.8, 3.6, 3.6), 1.8, accent);
            for rad in [half * 0.58, half * 1.05] {
                if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                    && let Ok(sink) = unsafe { geo.Open() }
                {
                    unsafe {
                        sink.BeginFigure(vec2(cx - rad * 0.72, wy - rad * 0.68), D2D1_FIGURE_BEGIN_HOLLOW);
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: vec2(cx - rad * 0.25, wy - rad * 1.15),
                            point2: vec2(cx + rad * 0.25, wy - rad * 1.15),
                            point3: vec2(cx + rad * 0.72, wy - rad * 0.68),
                        });
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    if unsafe { sink.Close() }.is_ok()
                        && let Ok(br) = unsafe { dc.CreateSolidColorBrush(&d2d_color(color), None) }
                    {
                        unsafe {
                            dc.DrawGeometry(&geo, &br, 1.6, None);
                        }
                    }
                }
            }
        }
        GlassButtonIcon::Bluetooth => {
            if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                && let Ok(sink) = unsafe { geo.Open() }
            {
                unsafe {
                    sink.BeginFigure(vec2(cx - half * 0.42, cy - half * 0.42), D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddLine(vec2(cx + half * 0.42, cy + half * 0.42));
                    sink.AddLine(vec2(cx, cy + half * 0.84));
                    sink.AddLine(vec2(cx, cy - half * 0.84));
                    sink.AddLine(vec2(cx + half * 0.42, cy - half * 0.42));
                    sink.AddLine(vec2(cx - half * 0.42, cy + half * 0.42));
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                if unsafe { sink.Close() }.is_ok()
                    && let Ok(br) = unsafe { dc.CreateSolidColorBrush(&d2d_color(accent), None) }
                {
                    unsafe {
                        dc.DrawGeometry(&geo, &br, 1.6, None);
                    }
                }
            }
        }
        GlassButtonIcon::Send => {
            fill_triangle(
                dc,
                factory,
                (cx - half * 0.78, cy - half * 0.66),
                (cx + half * 0.84, cy),
                (cx - half * 0.78, cy + half * 0.66),
                accent,
            );
            fill_solid_rect(
                dc,
                Rect::new(cx - half * 0.60, cy - 0.9, half * 0.78, 1.8),
                0.9,
                Rgba::new(0.05, 0.08, 0.14, 0.85),
            );
        }
        GlassButtonIcon::Spark => {
            fill_triangle(
                dc,
                factory,
                (cx, cy - half * 0.92),
                (cx + half * 0.28, cy),
                (cx, cy + half * 0.92),
                accent,
            );
            fill_triangle(
                dc,
                factory,
                (cx, cy - half * 0.92),
                (cx - half * 0.28, cy),
                (cx, cy + half * 0.92),
                accent,
            );
            fill_triangle(
                dc,
                factory,
                (cx - half * 0.92, cy),
                (cx, cy - half * 0.28),
                (cx + half * 0.92, cy),
                color,
            );
            fill_triangle(
                dc,
                factory,
                (cx - half * 0.92, cy),
                (cx, cy + half * 0.28),
                (cx + half * 0.92, cy),
                color,
            );
        }
        GlassButtonIcon::Power => {
            let pcol = Rgba::new(1.0, 0.38, 0.40, 0.98);
            let rad = half * 0.78;
            if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                && let Ok(sink) = unsafe { geo.Open() }
            {
                unsafe {
                    // Open circular arc leaving a crisp gap at top for the power stem.
                    sink.BeginFigure(vec2(cx + rad * 0.56, cy - rad * 0.80), D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: vec2(cx + rad * 1.18, cy - rad * 0.30),
                        point2: vec2(cx + rad * 1.06, cy + rad * 0.96),
                        point3: vec2(cx, cy + rad * 0.98),
                    });
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: vec2(cx - rad * 1.06, cy + rad * 0.96),
                        point2: vec2(cx - rad * 1.18, cy - rad * 0.30),
                        point3: vec2(cx - rad * 0.56, cy - rad * 0.80),
                    });
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                if unsafe { sink.Close() }.is_ok()
                    && let Ok(br) = unsafe { dc.CreateSolidColorBrush(&d2d_color(pcol), None) }
                {
                    unsafe {
                        dc.DrawGeometry(&geo, &br, 1.9, None);
                    }
                }
            }
            fill_solid_rect(
                dc,
                Rect::new(cx - 1.05, cy - half * 0.90, 2.1, half * 0.82),
                1.05,
                pcol,
            );
        }
        GlassButtonIcon::Restart => {
            let rcol = Rgba::new(0.36, 0.86, 1.0, 0.98);
            let rad = half * 0.78;
            if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                && let Ok(sink) = unsafe { geo.Open() }
            {
                unsafe {
                    sink.BeginFigure(vec2(cx + rad * 0.86, cy - rad * 0.16), D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: vec2(cx + rad * 0.92, cy + rad * 0.94),
                        point2: vec2(cx - rad * 0.62, cy + rad * 1.16),
                        point3: vec2(cx - rad * 0.88, cy + rad * 0.12),
                    });
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: vec2(cx - rad * 1.02, cy - rad * 0.78),
                        point2: vec2(cx - rad * 0.08, cy - rad * 1.18),
                        point3: vec2(cx + rad * 0.62, cy - rad * 0.66),
                    });
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                if unsafe { sink.Close() }.is_ok()
                    && let Ok(br) = unsafe { dc.CreateSolidColorBrush(&d2d_color(rcol), None) }
                {
                    unsafe {
                        dc.DrawGeometry(&geo, &br, 1.85, None);
                    }
                }
            }
            fill_triangle(
                dc,
                factory,
                (cx + rad * 0.24, cy - rad * 0.94),
                (cx + rad * 0.92, cy - rad * 0.88),
                (cx + rad * 0.78, cy - rad * 0.22),
                rcol,
            );
        }
        GlassButtonIcon::Hibernate => {
            let hcol = Rgba::new(0.72, 0.60, 1.0, 0.98);
            if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                && let Ok(sink) = unsafe { geo.Open() }
            {
                unsafe {
                    // Sleek crescent moon silhouette.
                    sink.BeginFigure(vec2(cx + half * 0.16, cy - half * 0.84), D2D1_FIGURE_BEGIN_FILLED);
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: vec2(cx - half * 0.82, cy - half * 0.76),
                        point2: vec2(cx - half * 0.92, cy + half * 0.78),
                        point3: vec2(cx + half * 0.28, cy + half * 0.82),
                    });
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: vec2(cx - half * 0.26, cy + half * 0.56),
                        point2: vec2(cx - half * 0.30, cy - half * 0.42),
                        point3: vec2(cx + half * 0.16, cy - half * 0.84),
                    });
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                }
                if unsafe { sink.Close() }.is_ok()
                    && let Ok(br) = unsafe { dc.CreateSolidColorBrush(&d2d_color(hcol), None) }
                {
                    unsafe {
                        dc.FillGeometry(&geo, &br, None);
                    }
                }
            }
            // Subtle twinkle dot beside the crescent.
            fill_solid_rect(
                dc,
                Rect::new(cx + half * 0.36, cy - half * 0.46, 3.0, 3.0),
                1.5,
                Rgba::new(0.92, 0.88, 1.0, 0.95),
            );
        }
    }
}

fn fill_solid_rect(dc: &ID2D1DeviceContext, rect: Rect, radius: f32, color: Rgba) {
    if let Ok(brush) = unsafe { dc.CreateSolidColorBrush(&d2d_color(color), None) } {
        unsafe {
            dc.FillRoundedRectangle(&rounded_rect(rect, radius), &brush);
        }
    }
}

fn stroke_solid_rect(dc: &ID2D1DeviceContext, rect: Rect, radius: f32, width: f32, color: Rgba) {
    if let Ok(brush) = unsafe { dc.CreateSolidColorBrush(&d2d_color(color), None) } {
        unsafe {
            dc.DrawRoundedRectangle(&rounded_rect(rect, radius), &brush, width, None);
        }
    }
}

fn fill_triangle(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    color: Rgba,
) {
    if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
        && let Ok(sink) = unsafe { geo.Open() }
    {
        unsafe {
            sink.BeginFigure(vec2(p0.0, p0.1), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(vec2(p1.0, p1.1));
            sink.AddLine(vec2(p2.0, p2.1));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
        if unsafe { sink.Close() }.is_ok()
            && let Ok(brush) = unsafe { dc.CreateSolidColorBrush(&d2d_color(color), None) }
        {
            unsafe {
                dc.FillGeometry(&geo, &brush, None);
            }
        }
    }
}

fn draw_tile_icon(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    text: &TextEngine,
    kind: GlassTileKind,
    rect: Rect,
    ext_badge: &str,
    palette: &GlassPalette,
) {
    let cx = rect.center().x;
    let cy = rect.center().y;
    match kind {
        GlassTileKind::DriveFixed | GlassTileKind::DriveRemovable | GlassTileKind::DriveNetwork => {
            let (led, top_col, bot_col) = match kind {
                GlassTileKind::DriveRemovable => (
                    Rgba::new(0.28, 0.90, 0.62, 0.98),
                    Rgba::new(0.32, 0.37, 0.48, 0.95),
                    Rgba::new(0.16, 0.19, 0.26, 0.95),
                ),
                GlassTileKind::DriveNetwork => (
                    Rgba::new(0.66, 0.54, 1.0, 0.98),
                    Rgba::new(0.28, 0.34, 0.48, 0.95),
                    Rgba::new(0.14, 0.18, 0.28, 0.95),
                ),
                _ => (
                    Rgba::new(0.21, 0.61, 1.0, 0.98),
                    Rgba::new(0.42, 0.46, 0.54, 0.96),
                    Rgba::new(0.20, 0.23, 0.30, 0.96),
                ),
            };
            let body = Rect::new(cx - 22.0, cy - 13.0, 44.0, 26.0);
            if let Ok(brush) = vertical_gradient_brush(dc, body, top_col, bot_col)
                && let Ok(geo) = build_squircle_geometry(
                    factory,
                    velvet_core::squircle::SquircleSpec::new(body, 6.0, 0.65),
                )
            {
                unsafe {
                    dc.FillGeometry(&geo, &brush, None);
                }
            }
            stroke_solid_rect(dc, body, 6.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.42));
            // Metallic top platter bevel line & recessed front bay.
            fill_solid_rect(
                dc,
                Rect::new(body.x + 5.0, body.y + 4.0, body.w - 10.0, 3.0),
                1.5,
                Rgba::new(1.0, 1.0, 1.0, 0.24),
            );
            fill_solid_rect(
                dc,
                Rect::new(body.x + 3.0, body.bottom() - 9.0, body.w - 6.0, 6.0),
                2.5,
                Rgba::new(0.06, 0.08, 0.12, 0.85),
            );
            // Status LED.
            fill_solid_rect(
                dc,
                Rect::new(body.right() - 10.0, body.bottom() - 7.5, 4.0, 3.0),
                1.5,
                led,
            );
            if !ext_badge.is_empty() {
                text.draw_text(
                    dc,
                    &text.caption,
                    ext_badge,
                    Rect::new(body.x + 5.0, body.y + 7.0, 26.0, 12.0),
                    Rgba::new(0.98, 0.99, 1.0, 0.96),
                    TextAlign::Left,
                );
            }
        }
        GlassTileKind::Folder => {
            // Iconic Windows 11 golden-amber layered folder.
            let back = Rect::new(cx - 20.0, cy - 13.0, 40.0, 28.0);
            fill_solid_rect(
                dc,
                Rect::new(back.x, back.y - 3.0, 17.0, 9.0),
                3.0,
                Rgba::new(0.89, 0.62, 0.14, 1.0),
            );
            fill_solid_rect(dc, back, 5.0, Rgba::new(0.93, 0.67, 0.16, 1.0));
            let front = Rect::new(cx - 20.0, cy - 7.0, 40.0, 22.0);
            if let Ok(brush) = vertical_gradient_brush(
                dc,
                front,
                Rgba::new(1.0, 0.86, 0.36, 1.0),
                Rgba::new(0.95, 0.68, 0.14, 1.0),
            ) && let Ok(geo) = build_squircle_geometry(
                factory,
                velvet_core::squircle::SquircleSpec::new(front, 5.0, 0.65),
            ) {
                unsafe {
                    dc.FillGeometry(&geo, &brush, None);
                }
            }
            fill_solid_rect(
                dc,
                Rect::new(front.x + 3.0, front.y + 2.0, front.w - 6.0, 2.5),
                1.2,
                Rgba::new(1.0, 0.98, 0.82, 0.55),
            );
        }
        GlassTileKind::Image => {
            let frame = Rect::new(cx - 19.0, cy - 14.0, 38.0, 28.0);
            fill_solid_rect(dc, frame, 6.0, Rgba::new(0.14, 0.62, 0.92, 0.96));
            stroke_solid_rect(dc, frame, 6.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.45));
            fill_solid_rect(
                dc,
                Rect::new(frame.x + 6.0, frame.y + 5.0, 7.0, 7.0),
                3.5,
                Rgba::new(1.0, 0.90, 0.46, 0.96),
            );
            fill_triangle(
                dc,
                factory,
                (frame.x + 4.0, frame.bottom() - 4.0),
                (frame.x + 17.0, frame.y + 10.0),
                (frame.x + 28.0, frame.bottom() - 4.0),
                Rgba::new(0.12, 0.34, 0.56, 0.92),
            );
            fill_triangle(
                dc,
                factory,
                (frame.x + 16.0, frame.bottom() - 4.0),
                (frame.x + 26.0, frame.y + 13.0),
                (frame.right() - 4.0, frame.bottom() - 4.0),
                Rgba::new(0.86, 0.96, 1.0, 0.88),
            );
        }
        GlassTileKind::Video => {
            let frame = Rect::new(cx - 19.0, cy - 14.0, 38.0, 28.0);
            fill_solid_rect(dc, frame, 6.0, Rgba::new(0.60, 0.30, 0.92, 0.95));
            stroke_solid_rect(dc, frame, 6.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.40));
            fill_triangle(
                dc,
                factory,
                (cx - 5.0, cy - 7.0),
                (cx + 8.0, cy),
                (cx - 5.0, cy + 7.0),
                Rgba::new(1.0, 1.0, 1.0, 0.96),
            );
        }
        GlassTileKind::Audio => {
            let frame = Rect::new(cx - 18.0, cy - 14.0, 36.0, 28.0);
            fill_solid_rect(dc, frame, 6.0, Rgba::new(0.12, 0.68, 0.54, 0.92));
            let bars = [8.0_f32, 16.0, 12.0, 18.0];
            for (i, h) in bars.into_iter().enumerate() {
                fill_solid_rect(
                    dc,
                    Rect::new(cx - 11.0 + i as f32 * 6.5, cy - h * 0.5, 3.6, h),
                    1.8,
                    Rgba::new(0.92, 1.0, 0.96, 0.96),
                );
            }
        }
        GlassTileKind::Archive => {
            let box_r = Rect::new(cx - 17.0, cy - 14.0, 34.0, 28.0);
            fill_solid_rect(dc, box_r, 5.0, Rgba::new(0.76, 0.48, 0.22, 0.96));
            fill_solid_rect(
                dc,
                Rect::new(cx - 2.5, box_r.y, 5.0, box_r.h),
                1.0,
                Rgba::new(1.0, 0.88, 0.62, 0.92),
            );
            stroke_solid_rect(dc, box_r, 5.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.34));
        }
        GlassTileKind::App => {
            let win_r = Rect::new(cx - 18.0, cy - 14.0, 36.0, 28.0);
            fill_solid_rect(dc, win_r, 6.0, Rgba::new(0.18, 0.46, 0.94, 0.95));
            fill_solid_rect(
                dc,
                Rect::new(win_r.x + 2.0, win_r.y + 2.0, win_r.w - 4.0, 7.0),
                3.0,
                Rgba::new(1.0, 1.0, 1.0, 0.28),
            );
            fill_solid_rect(
                dc,
                Rect::new(win_r.x + 5.0, win_r.y + 4.0, 3.5, 3.5),
                1.7,
                Rgba::new(1.0, 1.0, 1.0, 0.95),
            );
            stroke_solid_rect(dc, win_r, 6.0, 1.0, Rgba::new(1.0, 1.0, 1.0, 0.38));
        }
        GlassTileKind::Document => {
            let doc = Rect::new(cx - 14.0, cy - 17.0, 28.0, 34.0);
            fill_solid_rect(dc, doc, 5.0, Rgba::new(0.95, 0.97, 1.0, 0.94));
            fill_solid_rect(
                dc,
                Rect::new(doc.x + 5.0, doc.y + 7.0, 18.0, 2.2),
                1.1,
                Rgba::new(0.28, 0.34, 0.44, 0.45),
            );
            fill_solid_rect(
                dc,
                Rect::new(doc.x + 5.0, doc.y + 12.0, 13.0, 2.2),
                1.1,
                Rgba::new(0.28, 0.34, 0.44, 0.35),
            );
            if !ext_badge.is_empty() {
                let pill = Rect::new(cx - 12.0, doc.bottom() - 13.0, 24.0, 10.5);
                fill_solid_rect(dc, pill, 3.0, palette.accent.with_alpha(0.95));
                text.draw_text(
                    dc,
                    &text.caption,
                    ext_badge,
                    pill,
                    Rgba::new(1.0, 1.0, 1.0, 0.98),
                    TextAlign::Center,
                );
            }
        }
    }
}

fn fill_diag_x(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    xc: f32,
    yc: f32,
    arm: f32,
    half_w: f32,
    color: Rgba,
) {
    let d = half_w * std::f32::consts::FRAC_1_SQRT_2;
    let Ok(geo) = (unsafe { factory.CreatePathGeometry() }) else {
        return;
    };
    let Ok(sink) = (unsafe { geo.Open() }) else {
        return;
    };
    unsafe {
        // Bar 1: top-left to bottom-right.
        sink.BeginFigure(vec2(xc - arm + d, yc - arm - d), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLine(vec2(xc + arm + d, yc + arm - d));
        sink.AddLine(vec2(xc + arm - d, yc + arm + d));
        sink.AddLine(vec2(xc - arm - d, yc - arm + d));
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        // Bar 2: top-right to bottom-left.
        sink.BeginFigure(vec2(xc + arm + d, yc - arm + d), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLine(vec2(xc - arm + d, yc + arm + d));
        sink.AddLine(vec2(xc - arm - d, yc + arm - d));
        sink.AddLine(vec2(xc + arm - d, yc - arm - d));
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    }
    if unsafe { sink.Close() }.is_ok()
        && let Ok(brush) = unsafe { dc.CreateSolidColorBrush(&d2d_color(color), None) }
    {
        unsafe {
            dc.FillGeometry(&geo, &brush, None);
        }
    }
}

fn draw_mini_door_logo(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    cx: f32,
    cy: f32,
    scale: f32,
    fg: Rgba,
) {
    // Option A — Ajar Mini-Door Mark (minimal doorway frame + slightly ajar door leaf + azure edge & dot).
    let azure = Rgba::new(0.220, 0.741, 0.973, 1.0); // #38BDF8
    let fw = 15.0 * scale;
    let fh = 18.0 * scale;
    let stroke_w = (1.55 * scale).max(1.1);
    let frame = Rect::new(cx - fw * 0.5, cy - fh * 0.5, fw, fh);
    stroke_solid_rect(dc, frame, 2.2 * scale, stroke_w, fg.with_alpha(0.95));

    // Slightly ajar inner door leaf angled inward.
    let lx = frame.x + 2.4 * scale;
    let rx = frame.right() - 4.4 * scale;
    let ty_l = frame.y + 1.8 * scale;
    let by_l = frame.bottom() - 1.8 * scale;
    let ty_r = frame.y + 3.4 * scale;
    let by_r = frame.bottom() - 3.4 * scale;
    if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
        && let Ok(sink) = unsafe { geo.Open() }
    {
        unsafe {
            sink.BeginFigure(vec2(lx, ty_l), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(vec2(rx, ty_r));
            sink.AddLine(vec2(rx, by_r));
            sink.AddLine(vec2(lx, by_l));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
        if unsafe { sink.Close() }.is_ok() {
            if let Ok(fill) =
                unsafe { dc.CreateSolidColorBrush(&d2d_color(Rgba::new(0.0, 0.471, 0.831, 0.34)), None) }
            {
                unsafe {
                    dc.FillGeometry(&geo, &fill, None);
                }
            }
            if let Ok(br) = unsafe { dc.CreateSolidColorBrush(&d2d_color(azure), None) } {
                unsafe {
                    dc.DrawGeometry(&geo, &br, (1.4 * scale).max(1.0), None);
                }
            }
        }
    }
    // Tiny azure handle dot on the ajar door edge.
    let dot_r = (1.5 * scale).max(1.1);
    fill_solid_rect(
        dc,
        Rect::new(rx - 3.0 * scale - dot_r, cy - dot_r, dot_r * 2.0, dot_r * 2.0),
        dot_r,
        Rgba::new(0.361, 0.784, 1.0, 1.0), // #5CC8FF
    );
}

fn draw_diamond_ai_logo(dc: &ID2D1DeviceContext, factory: &ID2D1Factory1, cx: f32, cy: f32, fg: Rgba) {
    // Option A — Minimal four-vertex diamond with central azure node dot (zero flame).
    let azure = Rgba::new(0.220, 0.741, 0.973, 1.0); // #38BDF8
    let r = 8.2_f32;
    if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
        && let Ok(sink) = unsafe { geo.Open() }
    {
        unsafe {
            sink.BeginFigure(vec2(cx, cy - r), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(vec2(cx + r, cy));
            sink.AddLine(vec2(cx, cy + r));
            sink.AddLine(vec2(cx - r, cy));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
        if unsafe { sink.Close() }.is_ok() {
            if let Ok(fill) =
                unsafe { dc.CreateSolidColorBrush(&d2d_color(Rgba::new(0.0, 0.471, 0.831, 0.16)), None) }
            {
                unsafe {
                    dc.FillGeometry(&geo, &fill, None);
                }
            }
            if let Ok(br) = unsafe { dc.CreateSolidColorBrush(&d2d_color(fg.with_alpha(0.92)), None) } {
                unsafe {
                    dc.DrawGeometry(&geo, &br, 1.55, None);
                }
            }
        }
    }
    fill_solid_rect(dc, Rect::new(cx - 2.3, cy - 2.3, 4.6, 4.6), 2.3, azure);
}

fn draw_apps_grid_logo(dc: &ID2D1DeviceContext, cx: f32, cy: f32, fg: Rgba) {
    // Clean minimal 3x3 rounded dot/square grid for All Apps (A-Z) — zero flame.
    let azure = Rgba::new(0.220, 0.741, 0.973, 1.0);
    let cell = 3.4_f32;
    let step = 5.4_f32;
    for row in -1..=1 {
        for col in -1..=1 {
            let x = cx + col as f32 * step - cell * 0.5;
            let y = cy + row as f32 * step - cell * 0.5;
            let color = if row == 0 && col == 0 {
                azure
            } else {
                fg.with_alpha(0.90)
            };
            fill_solid_rect(dc, Rect::new(x, y, cell, cell), 1.0, color);
        }
    }
}

fn draw_fire_x_logo_scaled(dc: &ID2D1DeviceContext, factory: &ID2D1Factory1, cx: f32, cy: f32, s: f32) {
    draw_mini_door_logo(dc, factory, cx, cy, s, Rgba::new(0.94, 0.96, 0.99, 1.0));
}

fn draw_mostate_prefix(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    r: Rect,
    glyph: GlassGlyph,
    accent: Rgba,
) {
    let cy = r.center().y;
    // Mini Fire-with-X logo + glowing vertical bar right next to it.
    draw_fire_x_logo_scaled(dc, factory, r.x + 17.0, cy, 0.72);
    let bar_color = match glyph {
        GlassGlyph::MoStateYouTube => Rgba::new(1.0, 0.25, 0.30, 0.95),
        GlassGlyph::MoStateSpotify => Rgba::new(0.12, 0.84, 0.38, 0.95),
        GlassGlyph::MoStateMusic => Rgba::new(0.32, 0.86, 0.98, 0.95),
        _ => accent,
    };
    fill_solid_rect(dc, Rect::new(r.x + 27.5, cy - 8.5, 2.5, 17.0), 1.25, bar_color);

    // Optional live media source badge next to the Fire-with-X bar.
    match glyph {
        GlassGlyph::MoStateYouTube => {
            let pill = Rect::new(r.x + 35.0, cy - 7.5, 20.0, 15.0);
            fill_solid_rect(dc, pill, 4.5, Rgba::new(1.0, 0.12, 0.18, 0.98));
            fill_triangle(
                dc,
                factory,
                (pill.x + 7.5, cy - 3.8),
                (pill.x + 14.0, cy),
                (pill.x + 7.5, cy + 3.8),
                Rgba::new(1.0, 1.0, 1.0, 0.98),
            );
        }
        GlassGlyph::MoStateSpotify => {
            let cx = r.x + 45.0;
            fill_solid_rect(
                dc,
                Rect::new(cx - 8.0, cy - 8.0, 16.0, 16.0),
                8.0,
                Rgba::new(0.12, 0.84, 0.38, 0.98),
            );
            for (dy, w) in [(-2.8_f32, 9.6_f32), (0.3, 8.2), (3.1, 6.4)] {
                if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                    && let Ok(sink) = unsafe { geo.Open() }
                {
                    unsafe {
                        sink.BeginFigure(vec2(cx - w * 0.5, cy + dy + 0.6), D2D1_FIGURE_BEGIN_HOLLOW);
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: vec2(cx - w * 0.18, cy + dy - 1.2),
                            point2: vec2(cx + w * 0.18, cy + dy - 1.2),
                            point3: vec2(cx + w * 0.5, cy + dy + 0.8),
                        });
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    if unsafe { sink.Close() }.is_ok()
                        && let Ok(br) = unsafe {
                            dc.CreateSolidColorBrush(&d2d_color(Rgba::new(0.05, 0.12, 0.06, 0.96)), None)
                        }
                    {
                        unsafe {
                            dc.DrawGeometry(&geo, &br, 1.45, None);
                        }
                    }
                }
            }
        }
        GlassGlyph::MoStateMusic => {
            let sx = r.x + 37.0;
            for (i, h) in [7.0_f32, 13.0, 9.5].into_iter().enumerate() {
                fill_solid_rect(
                    dc,
                    Rect::new(sx + i as f32 * 5.0, cy - h * 0.5, 3.0, h),
                    1.5,
                    if i == 1 {
                        Rgba::new(0.32, 0.86, 0.98, 0.98)
                    } else {
                        Rgba::new(0.92, 0.97, 1.0, 0.92)
                    },
                );
            }
        }
        _ => {}
    }
}

fn draw_visi_companion(dc: &ID2D1DeviceContext, factory: &ID2D1Factory1, rect: Rect, glyph: GlassGlyph) {
    let cx = rect.center().x;
    let cy = rect.center().y;
    let (aura, core_top, core_bot, eye_col) = match glyph {
        GlassGlyph::CompanionHappy => (
            Rgba::new(1.0, 0.78, 0.28, 0.42),
            Rgba::new(0.28, 0.20, 0.14, 0.94),
            Rgba::new(0.14, 0.10, 0.16, 0.96),
            Rgba::new(1.0, 0.94, 0.72, 0.98),
        ),
        GlassGlyph::CompanionThinking => (
            Rgba::new(0.68, 0.46, 1.0, 0.44),
            Rgba::new(0.18, 0.14, 0.30, 0.95),
            Rgba::new(0.08, 0.08, 0.18, 0.96),
            Rgba::new(0.84, 0.76, 1.0, 0.98),
        ),
        GlassGlyph::CompanionAlert => (
            Rgba::new(1.0, 0.28, 0.34, 0.50),
            Rgba::new(0.30, 0.10, 0.14, 0.95),
            Rgba::new(0.14, 0.05, 0.08, 0.96),
            Rgba::new(1.0, 0.62, 0.64, 0.98),
        ),
        GlassGlyph::CompanionSleepy => (
            Rgba::new(0.42, 0.56, 0.92, 0.30),
            Rgba::new(0.10, 0.13, 0.22, 0.94),
            Rgba::new(0.06, 0.08, 0.14, 0.96),
            Rgba::new(0.72, 0.80, 0.98, 0.85),
        ),
        _ => (
            Rgba::new(0.30, 0.82, 1.0, 0.36),
            Rgba::new(0.12, 0.20, 0.28, 0.94),
            Rgba::new(0.07, 0.10, 0.18, 0.96),
            Rgba::new(0.84, 0.96, 1.0, 0.98),
        ),
    };
    // Outer soft emotional aura ring.
    fill_solid_rect(dc, Rect::new(cx - 17.5, cy - 17.5, 35.0, 35.0), 17.5, aura);
    // Rounded companion face shell with hood/visor glow.
    let head = Rect::new(cx - 14.0, cy - 14.0, 28.0, 28.0);
    if let Ok(br) = vertical_gradient_brush(dc, head, core_top, core_bot)
        && let Ok(geo) =
            build_squircle_geometry(factory, velvet_core::squircle::SquircleSpec::new(head, 12.0, 0.7))
    {
        unsafe {
            dc.FillGeometry(&geo, &br, None);
        }
    }
    stroke_solid_rect(dc, head, 12.0, 1.1, aura.with_alpha(0.85));

    // Expressive glowing eyes + rosy cheek blush dots.
    fill_solid_rect(
        dc,
        Rect::new(cx - 10.0, cy + 1.5, 4.2, 2.4),
        1.2,
        Rgba::new(1.0, 0.52, 0.62, 0.40),
    );
    fill_solid_rect(
        dc,
        Rect::new(cx + 5.8, cy + 1.5, 4.2, 2.4),
        1.2,
        Rgba::new(1.0, 0.52, 0.62, 0.40),
    );

    match glyph {
        GlassGlyph::CompanionHappy => {
            // Curved ^ ^ joyful eyes.
            for ex in [cx - 5.2, cx + 5.2] {
                if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                    && let Ok(sink) = unsafe { geo.Open() }
                {
                    unsafe {
                        sink.BeginFigure(vec2(ex - 2.8, cy - 0.8), D2D1_FIGURE_BEGIN_HOLLOW);
                        sink.AddLine(vec2(ex, cy - 3.8));
                        sink.AddLine(vec2(ex + 2.8, cy - 0.8));
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    if unsafe { sink.Close() }.is_ok()
                        && let Ok(br) = unsafe { dc.CreateSolidColorBrush(&d2d_color(eye_col), None) }
                    {
                        unsafe {
                            dc.DrawGeometry(&geo, &br, 1.75, None);
                        }
                    }
                }
            }
            // Bright smile arc.
            if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                && let Ok(sink) = unsafe { geo.Open() }
            {
                unsafe {
                    sink.BeginFigure(vec2(cx - 4.2, cy + 4.4), D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: vec2(cx - 1.6, cy + 8.0),
                        point2: vec2(cx + 1.6, cy + 8.0),
                        point3: vec2(cx + 4.2, cy + 4.4),
                    });
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                if unsafe { sink.Close() }.is_ok()
                    && let Ok(br) = unsafe { dc.CreateSolidColorBrush(&d2d_color(eye_col), None) }
                {
                    unsafe {
                        dc.DrawGeometry(&geo, &br, 1.5, None);
                    }
                }
            }
        }
        GlassGlyph::CompanionBlink | GlassGlyph::CompanionSleepy => {
            fill_solid_rect(dc, Rect::new(cx - 7.8, cy - 2.2, 5.4, 1.8), 0.9, eye_col);
            fill_solid_rect(dc, Rect::new(cx + 2.4, cy - 2.2, 5.4, 1.8), 0.9, eye_col);
            fill_solid_rect(
                dc,
                Rect::new(cx - 2.2, cy + 5.0, 4.4, 1.6),
                0.8,
                eye_col.with_alpha(0.75),
            );
        }
        GlassGlyph::CompanionAlert => {
            // Wide startled eyes + surprised O mouth.
            fill_solid_rect(dc, Rect::new(cx - 7.8, cy - 5.2, 5.2, 5.8), 2.6, eye_col);
            fill_solid_rect(dc, Rect::new(cx + 2.6, cy - 5.2, 5.2, 5.8), 2.6, eye_col);
            stroke_solid_rect(dc, Rect::new(cx - 2.6, cy + 3.4, 5.2, 4.4), 2.2, 1.3, eye_col);
        }
        GlassGlyph::CompanionThinking => {
            // Looking up slightly with curious offset + thinking dots.
            fill_solid_rect(dc, Rect::new(cx - 7.2, cy - 5.4, 4.2, 4.6), 2.1, eye_col);
            fill_solid_rect(dc, Rect::new(cx + 3.2, cy - 5.4, 4.2, 4.6), 2.1, eye_col);
            for (dx, a) in [(-4.2_f32, 0.55_f32), (0.0, 0.80), (4.2, 1.0)] {
                fill_solid_rect(
                    dc,
                    Rect::new(cx + dx - 1.2, cy + 4.4, 2.4, 2.4),
                    1.2,
                    eye_col.with_alpha(a),
                );
            }
        }
        _ => {
            // Calm expressive eyes + gentle warm smile.
            fill_solid_rect(dc, Rect::new(cx - 7.4, cy - 4.4, 4.4, 5.2), 2.2, eye_col);
            fill_solid_rect(dc, Rect::new(cx + 3.0, cy - 4.4, 4.4, 5.2), 2.2, eye_col);
            if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                && let Ok(sink) = unsafe { geo.Open() }
            {
                unsafe {
                    sink.BeginFigure(vec2(cx - 3.6, cy + 4.6), D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: vec2(cx - 1.4, cy + 6.8),
                        point2: vec2(cx + 1.4, cy + 6.8),
                        point3: vec2(cx + 3.6, cy + 4.6),
                    });
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                if unsafe { sink.Close() }.is_ok()
                    && let Ok(br) = unsafe { dc.CreateSolidColorBrush(&d2d_color(eye_col), None) }
                {
                    unsafe {
                        dc.DrawGeometry(&geo, &br, 1.4, None);
                    }
                }
            }
        }
    }
}

fn surface_resting(palette: &GlassPalette) -> Rgba {
    match palette.mode {
        ThemeMode::Dark => Rgba::new(0.086, 0.106, 0.149, 1.0), // #161B26
        ThemeMode::Light => Rgba::new(0.906, 0.925, 0.953, 1.0), // #E7ECF3
        ThemeMode::HighContrast => Rgba::new(0.0, 0.0, 0.0, 1.0),
    }
}

fn surface_hover(palette: &GlassPalette) -> Rgba {
    match palette.mode {
        ThemeMode::Dark => Rgba::new(0.118, 0.149, 0.212, 1.0), // #1E2636
        ThemeMode::Light => Rgba::new(0.863, 0.894, 0.941, 1.0), // #DCE4F0
        ThemeMode::HighContrast => Rgba::new(0.10, 0.10, 0.10, 1.0),
    }
}

fn surface_active(palette: &GlassPalette) -> Rgba {
    match palette.mode {
        ThemeMode::Dark => Rgba::new(0.051, 0.145, 0.259, 1.0), // #0D2542
        ThemeMode::Light => Rgba::new(0.831, 0.910, 0.980, 1.0), // #D4E8FA
        ThemeMode::HighContrast => Rgba::new(0.0, 0.0, 0.0, 1.0),
    }
}

fn surface_pressed(palette: &GlassPalette) -> Rgba {
    match palette.mode {
        ThemeMode::Dark => Rgba::new(0.067, 0.196, 0.353, 1.0), // #11325A
        ThemeMode::Light => Rgba::new(0.761, 0.867, 0.969, 1.0), // #C2DDF7
        ThemeMode::HighContrast => Rgba::new(0.18, 0.18, 0.0, 1.0),
    }
}

fn surface_border(palette: &GlassPalette) -> Rgba {
    match palette.mode {
        ThemeMode::Dark => Rgba::new(0.149, 0.188, 0.267, 1.0), // #263044
        ThemeMode::Light => Rgba::new(0.796, 0.835, 0.882, 1.0), // #CBD5E1
        ThemeMode::HighContrast => palette.fg_primary,
    }
}

fn surface_active_border(palette: &GlassPalette) -> Rgba {
    match palette.mode {
        ThemeMode::Dark => Rgba::new(0.220, 0.741, 0.973, 0.92), // #38BDF8
        ThemeMode::Light => Rgba::new(0.0, 0.471, 0.831, 0.95),  // #0078D4
        ThemeMode::HighContrast => palette.accent,
    }
}

fn surface_hover_border(palette: &GlassPalette) -> Rgba {
    match palette.mode {
        ThemeMode::Dark => Rgba::new(0.220, 0.741, 0.973, 0.55), // #38BDF8 @ 55%
        ThemeMode::Light => Rgba::new(0.0, 0.471, 0.831, 0.65),
        ThemeMode::HighContrast => palette.accent,
    }
}

/// Renders minimal geometric icons using Direct2D vector primitives (no external font glyphs).
pub fn draw_glyph(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    glyph: GlassGlyph,
    rect: Rect,
    palette: &GlassPalette,
) {
    let cx = rect.center().x;
    let cy = rect.center().y;
    match glyph {
        GlassGlyph::None => {}
        GlassGlyph::StartLogo => {
            draw_mini_door_logo(dc, factory, cx, cy, 1.0, palette.fg_primary);
        }
        GlassGlyph::QwenFire => {
            draw_diamond_ai_logo(dc, factory, cx, cy, palette.fg_primary);
        }
        GlassGlyph::AllAppsFire => {
            draw_apps_grid_logo(dc, cx, cy, palette.fg_primary);
        }
        GlassGlyph::MoStateYouTube
        | GlassGlyph::MoStateSpotify
        | GlassGlyph::MoStateMusic
        | GlassGlyph::MoStateActivity => {
            draw_mostate_prefix(dc, factory, rect, glyph, palette.accent);
        }
        GlassGlyph::Weather => {
            let sun = Rect::new(cx - 5.5, cy - 6.5, 9.0, 9.0);
            fill_solid_rect(dc, sun, 4.5, Rgba::new(1.0, 0.78, 0.28, 0.95));
            let cloud = Rect::new(cx - 7.5, cy - 1.0, 14.0, 7.5);
            fill_solid_rect(dc, cloud, 3.7, palette.fg_primary.with_alpha(0.92));
        }
        GlassGlyph::TrayChevron => {
            if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                && let Ok(sink) = unsafe { geo.Open() }
            {
                unsafe {
                    sink.BeginFigure(vec2(cx - 4.5, cy + 2.2), D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddLine(vec2(cx, cy - 2.6));
                    sink.AddLine(vec2(cx + 4.5, cy + 2.2));
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                if unsafe { sink.Close() }.is_ok()
                    && let Ok(br) = unsafe {
                        dc.CreateSolidColorBrush(&d2d_color(palette.fg_primary.with_alpha(0.90)), None)
                    }
                {
                    unsafe {
                        dc.DrawGeometry(&geo, &br, 1.8, None);
                    }
                }
            }
        }
        GlassGlyph::Sound => {
            draw_button_icon(
                dc,
                factory,
                GlassButtonIcon::SoundOn,
                Rect::new(cx - 10.0, cy - 10.0, 20.0, 20.0),
                palette.fg_primary,
                palette.accent,
            );
        }
        GlassGlyph::Sliders => {
            if rect.w >= 56.0 {
                // Balanced miniature Wi-Fi + Bluetooth pair (HiddenTray ^ and Sound now have dedicated bar buttons).
                let wx = rect.x + rect.w * 0.34;
                let wy = cy + 4.5;
                fill_solid_rect(
                    dc,
                    Rect::new(wx - 1.6, wy - 1.6, 3.2, 3.2),
                    1.6,
                    palette.fg_primary,
                );
                for (r, alpha) in [(5.5_f32, 0.90_f32), (9.5_f32, 0.72_f32)] {
                    if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                        && let Ok(sink) = unsafe { geo.Open() }
                    {
                        unsafe {
                            let sx = wx - r * 0.72;
                            let sy = wy - r * 0.68;
                            let ex = wx + r * 0.72;
                            let ey = wy - r * 0.68;
                            sink.BeginFigure(vec2(sx, sy), D2D1_FIGURE_BEGIN_HOLLOW);
                            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                                point1: vec2(wx - r * 0.28, wy - r * 1.15),
                                point2: vec2(wx + r * 0.28, wy - r * 1.15),
                                point3: vec2(ex, ey),
                            });
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        if unsafe { sink.Close() }.is_ok()
                            && let Ok(br) = unsafe {
                                dc.CreateSolidColorBrush(
                                    &d2d_color(palette.fg_primary.with_alpha(alpha)),
                                    None,
                                )
                            }
                        {
                            unsafe {
                                dc.DrawGeometry(&geo, &br, 1.6, None);
                            }
                        }
                    }
                }

                // Miniature Bluetooth rune icon.
                let bx = rect.x + rect.w * 0.70;
                if let Ok(geo) = unsafe { factory.CreatePathGeometry() }
                    && let Ok(sink) = unsafe { geo.Open() }
                {
                    unsafe {
                        sink.BeginFigure(vec2(bx - 3.5, cy - 3.2), D2D1_FIGURE_BEGIN_HOLLOW);
                        sink.AddLine(vec2(bx + 3.5, cy + 3.2));
                        sink.AddLine(vec2(bx, cy + 6.4));
                        sink.AddLine(vec2(bx, cy - 6.4));
                        sink.AddLine(vec2(bx + 3.5, cy - 3.2));
                        sink.AddLine(vec2(bx - 3.5, cy + 3.2));
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    if unsafe { sink.Close() }.is_ok()
                        && let Ok(br) = unsafe { dc.CreateSolidColorBrush(&d2d_color(palette.accent), None) }
                    {
                        unsafe {
                            dc.DrawGeometry(&geo, &br, 1.5, None);
                        }
                    }
                }
            } else {
                let track = palette.fg_secondary.with_alpha(0.65);
                fill_solid_rect(dc, Rect::new(cx - 7.0, cy - 4.0, 14.0, 2.0), 1.0, track);
                fill_solid_rect(dc, Rect::new(cx - 7.0, cy + 2.0, 14.0, 2.0), 1.0, track);
                fill_solid_rect(dc, Rect::new(cx - 3.5, cy - 6.0, 6.0, 6.0), 3.0, palette.accent);
                fill_solid_rect(dc, Rect::new(cx + 0.5, cy, 6.0, 6.0), 3.0, palette.fg_primary);
            }
        }
        GlassGlyph::Pulse => {
            let heights = [6.0_f32, 13.0, 9.0];
            let start_x = cx - 6.5;
            for (i, h) in heights.into_iter().enumerate() {
                fill_solid_rect(
                    dc,
                    Rect::new(start_x + i as f32 * 5.0, cy - h * 0.5, 3.0, h),
                    1.5,
                    if i == 1 {
                        palette.accent
                    } else {
                        palette.fg_primary
                    },
                );
            }
        }
        GlassGlyph::Clock => {
            let ring = Rect::new(cx - 6.5, cy - 6.5, 13.0, 13.0);
            stroke_solid_rect(dc, ring, 6.5, 1.5, palette.fg_secondary);
            fill_solid_rect(
                dc,
                Rect::new(cx - 0.8, cy - 4.5, 1.6, 5.0),
                0.8,
                palette.fg_primary,
            );
            fill_solid_rect(dc, Rect::new(cx - 0.5, cy - 0.5, 4.0, 1.6), 0.8, palette.accent);
        }
        GlassGlyph::CompanionCalm
        | GlassGlyph::CompanionHappy
        | GlassGlyph::CompanionThinking
        | GlassGlyph::CompanionAlert
        | GlassGlyph::CompanionBlink
        | GlassGlyph::CompanionSleepy => {
            draw_visi_companion(dc, factory, rect, glyph);
        }
    }
}

/// Paints a single bar island card with squircle chrome, hover sheen, chips, glyph, and DirectWrite text.
pub fn paint_card_content(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    text: &TextEngine,
    card: &GlassCardView,
    palette: &GlassPalette,
) -> Result<(), GlassError> {
    let is_mostate = matches!(
        card.glyph,
        GlassGlyph::MoStateYouTube
            | GlassGlyph::MoStateSpotify
            | GlassGlyph::MoStateMusic
            | GlassGlyph::MoStateActivity
    );
    let mut card_palette = *palette;
    if is_mostate && palette.mode != ThemeMode::HighContrast {
        // Obsidian liquid-glass capsule tint for MoState™ Dynamic Island readability over any app.
        card_palette.tint_top = Rgba::new(0.05, 0.06, 0.10, 0.78);
        card_palette.tint_bottom = Rgba::new(0.02, 0.03, 0.06, 0.88);
        card_palette.rim_top = Rgba::new(1.0, 1.0, 1.0, 0.42);
        card_palette.fg_primary = Rgba::new(0.98, 0.99, 1.0, 0.98);
        card_palette.fg_secondary = Rgba::new(0.76, 0.82, 0.93, 0.86);
    }
    let r = card.spec.rect;
    if card.id == 96 || card.id == 99 || is_mostate {
        paint_solid_azure_bar(dc, factory, card.spec, palette, card.reactive_focus)?;
        if card.id == 96 {
            return Ok(());
        }
    } else if card.docked {
        if card.divider_left {
            fill_solid_rect(
                dc,
                Rect::new(r.x, r.y + 11.0, 1.0, (r.h - 22.0).max(8.0)),
                0.5,
                palette.fg_primary.with_alpha(0.12),
            );
        }
        if card.hovered || card.active || card.pressed {
            let inset = r.inset(3.0, 4.0);
            let rad = (card.spec.clamped_radius() - 5.0).clamp(8.0, inset.h * 0.5);
            let overlay = if card.pressed {
                Rgba::new(0.0, 0.471, 0.831, 0.28)
            } else if card.active {
                Rgba::new(0.0, 0.471, 0.831, 0.20)
            } else {
                Rgba::new(0.220, 0.741, 0.973, 0.11)
            };
            fill_solid_rect(dc, inset, rad, overlay);
            if card.active {
                let u = Rect::new(r.center().x - 10.0, r.bottom() - 4.0, 20.0, 2.2);
                fill_solid_rect(dc, u, 1.1, Rgba::new(0.361, 0.784, 1.0, 0.98));
            }
        }
    } else {
        // Option A Matte Obsidian: every island (Floating, Full Width, Left Aligned, Orb) is solid too.
        let focus = (card.hovered || card.active).then_some(0.5);
        paint_solid_azure_bar(dc, factory, card.spec, palette, focus)?;

        // Subtle interactive highlight or active border tint.
        if card.hovered || card.active || card.pressed {
            let overlay = if card.pressed {
                palette.fg_primary.with_alpha(0.14)
            } else if card.active {
                palette.accent.with_alpha(0.20)
            } else {
                palette.fg_primary.with_alpha(0.08)
            };
            if let Ok(geo) = build_squircle_geometry(factory, card.spec)
                && let Ok(brush) = unsafe { dc.CreateSolidColorBrush(&d2d_color(overlay), None) }
            {
                unsafe {
                    dc.FillGeometry(&geo, &brush, None);
                }
            }
            if card.active {
                let rim = card.spec.rect.inset(0.75, 0.75);
                stroke_solid_rect(
                    dc,
                    rim,
                    (card.spec.clamped_radius() - 0.75).max(0.0),
                    1.4,
                    palette.accent.with_alpha(0.72),
                );
            }
        }
    }

    if !card.chips.is_empty() {
        for chip in &card.chips {
            let bg = if chip.hovered {
                surface_hover(palette)
            } else if chip.active {
                surface_active(palette)
            } else {
                surface_resting(palette)
            };
            fill_solid_rect(dc, chip.rect, chip.radius, bg);
            if chip.active {
                stroke_solid_rect(dc, chip.rect, chip.radius, 1.1, surface_active_border(palette));
                let dot = Rect::new(chip.rect.center().x - 7.0, chip.rect.bottom() - 3.5, 14.0, 2.2);
                fill_solid_rect(dc, dot, 1.1, Rgba::new(0.361, 0.784, 1.0, 1.0));
            } else {
                stroke_solid_rect(
                    dc,
                    chip.rect.inset(0.5, 0.5),
                    (chip.radius - 0.5).max(0.0),
                    0.9,
                    if chip.hovered {
                        surface_hover_border(palette)
                    } else {
                        surface_border(palette)
                    },
                );
            }
            if !chip.label.is_empty() {
                let txt_rect = chip.rect.inset(6.0, 0.0);
                text.draw_text(
                    dc,
                    &text.body_medium,
                    &chip.label,
                    txt_rect,
                    palette.fg_primary,
                    TextAlign::Center,
                );
            } else {
                let icon_size = (chip.rect.w.min(chip.rect.h) - 12.0).clamp(18.0, 24.0);
                let icon_rect = Rect::new(
                    chip.rect.center().x - icon_size * 0.5,
                    chip.rect.center().y - icon_size * 0.5 - if chip.active { 1.0 } else { 0.0 },
                    icon_size,
                    icon_size,
                );
                let drawn = chip
                    .icon
                    .as_deref()
                    .is_some_and(|bmp| draw_icon_bitmap(dc, bmp, icon_rect));
                if !drawn {
                    draw_fallback_app_icon(dc, factory, &chip.app_id, icon_rect, palette);
                }
            }
        }
        return Ok(());
    }

    if card.primary.is_empty() && card.glyph != GlassGlyph::None {
        draw_glyph(dc, factory, card.glyph, r, palette);
        return Ok(());
    }

    let mut content_x = r.x + 12.0;
    if is_mostate {
        draw_mostate_prefix(dc, factory, r, card.glyph, card_palette.accent);
        content_x = if card.glyph == GlassGlyph::MoStateActivity {
            r.x + 38.0
        } else {
            r.x + 63.0
        };
    } else if card.glyph != GlassGlyph::None {
        draw_glyph(
            dc,
            factory,
            card.glyph,
            Rect::new(r.x + 10.0, r.y, 20.0, r.h),
            &card_palette,
        );
        content_x = r.x + 34.0;
    }

    if card.accent_dot {
        if is_mostate {
            let eq_color = match card.glyph {
                GlassGlyph::MoStateYouTube => Rgba::new(1.0, 0.34, 0.38, 0.98),
                GlassGlyph::MoStateSpotify => Rgba::new(0.18, 0.88, 0.44, 0.98),
                GlassGlyph::MoStateMusic => Rgba::new(0.32, 0.86, 0.98, 0.98),
                _ => card_palette.accent,
            };
            let eq_x = r.right() - 28.0;
            let cy = r.center().y;
            for (i, h) in [7.0_f32, 13.0, 9.0].into_iter().enumerate() {
                fill_solid_rect(
                    dc,
                    Rect::new(eq_x + i as f32 * 5.0, cy - h * 0.5, 2.8, h),
                    1.4,
                    eq_color,
                );
            }
        } else {
            let dot_r = Rect::new(r.right() - 16.0, r.center().y - 3.5, 7.0, 7.0);
            fill_solid_rect(dc, dot_r, 3.5, card_palette.accent);
        }
    }

    let right_pad = if card.accent_dot && is_mostate {
        36.0
    } else if card.accent_dot {
        22.0
    } else {
        12.0
    };
    let text_w = (r.right() - right_pad - content_x).max(8.0);
    if card.secondary.is_empty() {
        let fmt = if matches!(card.glyph, GlassGlyph::None) && card.primary.contains("CPU") {
            &text.mono
        } else {
            &text.body_medium
        };
        let align = if card.glyph == GlassGlyph::None {
            TextAlign::Center
        } else {
            TextAlign::Left
        };
        text.draw_text(
            dc,
            fmt,
            &card.primary,
            Rect::new(content_x, r.y, text_w, r.h),
            card_palette.fg_primary,
            align,
        );
    } else {
        let align = if card.glyph == GlassGlyph::None {
            TextAlign::Center
        } else {
            TextAlign::Left
        };
        let top_pad = if is_mostate { 3.0 } else { 6.0 };
        let top_rect = Rect::new(content_x, r.y + top_pad, text_w, r.h * 0.45);
        let bot_rect = Rect::new(content_x, r.y + r.h * 0.46, text_w, r.h * 0.40);
        let top_fmt = if card.glyph == GlassGlyph::None {
            &text.mono
        } else {
            &text.body_medium
        };
        text.draw_text(
            dc,
            top_fmt,
            &card.primary,
            top_rect,
            card_palette.fg_primary,
            align,
        );
        text.draw_text(
            dc,
            &text.caption,
            &card.secondary,
            bot_rect,
            card_palette.fg_secondary,
            align,
        );
    }

    Ok(())
}

/// Paints an expanded floating squircle panel with header, live stat progress bars, and action buttons.
pub fn paint_panel_content(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    text: &TextEngine,
    panel: &GlassPanelView,
    palette: &GlassPalette,
) -> Result<(), GlassError> {
    // Option A Matte Obsidian: solid opaque flyouts/panels with the azure gradient outline (zero glass).
    paint_solid_azure_bar(dc, factory, panel.spec, palette, None)?;

    let r = panel.spec.rect;
    let pad = 16.0_f32;
    let header_w = (r.w - pad * 2.0).max(40.0);
    let mut text_x = r.x + pad;
    let mut text_w = header_w;
    let primary_align = if panel.rtl {
        TextAlign::Right
    } else {
        TextAlign::Left
    };
    text.set_rtl(panel.rtl);
    if let Some(bmp) = panel.header_avatar.as_deref() {
        let av_rect = Rect::new(r.x + pad, r.y + 11.0, 38.0, 38.0);
        fill_solid_rect(dc, av_rect, 19.0, palette.accent.with_alpha(0.22));
        stroke_solid_rect(dc, av_rect, 19.0, 1.2, palette.accent.with_alpha(0.75));
        let _ = draw_icon_bitmap(dc, bmp, av_rect.inset(2.0, 2.0));
        text_x += 48.0;
        text_w = (text_w - 48.0).max(40.0);
    }
    text.draw_text(
        dc,
        &text.title,
        &panel.title,
        Rect::new(text_x, r.y + 12.0, text_w, 24.0),
        palette.fg_primary,
        primary_align,
    );
    text.draw_text(
        dc,
        &text.caption,
        &panel.subtitle,
        Rect::new(text_x, r.y + 34.0, text_w, 18.0),
        palette.fg_secondary,
        primary_align,
    );

    // Subtle solid divider under header.
    fill_solid_rect(
        dc,
        Rect::new(r.x + pad, r.y + 56.0, header_w, 1.0),
        0.5,
        surface_border(palette),
    );

    let mut sy = r.y + 64.0;

    // Optional live search box for Start & Search launcher.
    if let Some(query) = &panel.search_query {
        let box_rect = Rect::new(r.x + pad, sy, header_w, 34.0);
        fill_solid_rect(dc, box_rect, 11.0, surface_resting(palette));
        stroke_solid_rect(dc, box_rect, 11.0, 1.2, surface_active_border(palette));
        let display = if query.is_empty() {
            if panel.title.contains("Qwen") {
                "Ask Qwen3 anything (Enter to send)…"
            } else if panel.title.contains("All Apps") {
                "Filter installed apps A–Z (type to search)…"
            } else if panel.title.contains("Profile") {
                "Type custom display name (Enter to save)…"
            } else {
                "Type app name or math (e.g. 12*5)…"
            }
        } else {
            query.as_str()
        };
        let color = if query.is_empty() {
            palette.fg_secondary
        } else {
            palette.fg_primary
        };
        text.draw_text(
            dc,
            &text.body_medium,
            display,
            box_rect.inset(12.0, 0.0),
            color,
            TextAlign::Left,
        );
        sy += 42.0;
    }

    // Optional live hardware sparkline charts (CPU / RAM graphs for Task Manager).
    if !panel.sparklines.is_empty() {
        let cols = panel.sparklines.len().min(2);
        let gap = 10.0_f32;
        let card_w = ((header_w - gap * cols.saturating_sub(1) as f32) / cols as f32).max(80.0);
        let card_h = 72.0_f32;
        for (idx, sp) in panel.sparklines.iter().take(2).enumerate() {
            let cx = r.x + pad + idx as f32 * (card_w + gap);
            let card_rect = Rect::new(cx, sy, card_w, card_h);
            fill_solid_rect(dc, card_rect, 12.0, surface_resting(palette));
            stroke_solid_rect(dc, card_rect, 12.0, 1.0, surface_border(palette));
            text.draw_text(
                dc,
                &text.caption,
                &sp.label,
                Rect::new(cx + 10.0, sy + 6.0, card_w * 0.45, 16.0),
                palette.fg_secondary,
                TextAlign::Left,
            );
            text.draw_text(
                dc,
                &text.mono,
                &sp.value,
                Rect::new(cx + card_w * 0.35, sy + 6.0, card_w * 0.65 - 10.0, 16.0),
                palette.fg_primary,
                TextAlign::Right,
            );
            let plot = Rect::new(cx + 10.0, sy + 26.0, (card_w - 20.0).max(20.0), 36.0);
            if sp.points.len() >= 2 {
                let step = plot.w / (sp.points.len() - 1) as f32;
                let pts: Vec<windows_numerics::Vector2> = sp
                    .points
                    .iter()
                    .enumerate()
                    .map(|(i, v)| windows_numerics::Vector2 {
                        X: plot.x + i as f32 * step,
                        Y: plot.bottom() - v.clamp(0.0, 1.0) * plot.h,
                    })
                    .collect();

                if let Ok(area_geo) = unsafe { factory.CreatePathGeometry() }
                    && let Ok(sink) = unsafe { area_geo.Open() }
                {
                    unsafe {
                        sink.BeginFigure(
                            windows_numerics::Vector2 {
                                X: pts[0].X,
                                Y: plot.bottom(),
                            },
                            D2D1_FIGURE_BEGIN_FILLED,
                        );
                        for pt in &pts {
                            sink.AddLine(*pt);
                        }
                        sink.AddLine(windows_numerics::Vector2 {
                            X: pts[pts.len() - 1].X,
                            Y: plot.bottom(),
                        });
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    }
                    if unsafe { sink.Close() }.is_ok()
                        && let Ok(fill_brush) = vertical_gradient_brush(
                            dc,
                            plot,
                            palette.accent.with_alpha(0.34),
                            palette.accent.with_alpha(0.0),
                        )
                    {
                        unsafe {
                            dc.FillGeometry(&area_geo, &fill_brush, None);
                        }
                    }
                }

                if let Ok(line_geo) = unsafe { factory.CreatePathGeometry() }
                    && let Ok(sink) = unsafe { line_geo.Open() }
                {
                    unsafe {
                        sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_HOLLOW);
                        for pt in &pts[1..] {
                            sink.AddLine(*pt);
                        }
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    if unsafe { sink.Close() }.is_ok()
                        && let Ok(stroke_brush) =
                            unsafe { dc.CreateSolidColorBrush(&d2d_color(palette.accent), None) }
                    {
                        unsafe {
                            dc.DrawGeometry(&line_geo, &stroke_brush, 2.0, None);
                        }
                    }
                }
            }
        }
        sy += card_h + 12.0;
    }

    // Live stat bars.
    for stat in &panel.stats {
        text.draw_text(
            dc,
            &text.caption,
            &stat.label,
            Rect::new(r.x + pad, sy, header_w * 0.5, 16.0),
            palette.fg_secondary,
            TextAlign::Left,
        );
        text.draw_text(
            dc,
            &text.mono,
            &stat.value,
            Rect::new(r.x + pad + header_w * 0.45, sy, header_w * 0.55, 16.0),
            palette.fg_primary,
            TextAlign::Right,
        );
        let track = Rect::new(r.x + pad, sy + 18.0, header_w, 6.0);
        fill_solid_rect(dc, track, 3.0, palette.fg_primary.with_alpha(0.12));
        let fill_w = (track.w * stat.fill_ratio.clamp(0.0, 1.0)).max(6.0);
        if stat.fill_ratio > 0.001 {
            fill_solid_rect(
                dc,
                Rect::new(track.x, track.y, fill_w, track.h),
                3.0,
                palette.accent,
            );
        }
        sy += 32.0;
    }

    // Interactive squircle list rows (Search results, Task Manager alerts/hogs, Explorer entries).
    for row in &panel.rows {
        let rr = row.spec.rect;
        let radius = row.spec.clamped_radius();
        let (bg, border, title_color, badge_color) = match row.alert_tier {
            3 => (
                Rgba::new(0.95, 0.22, 0.26, if row.hovered { 0.34 } else { 0.24 }),
                Some((Rgba::new(1.0, 0.36, 0.38, 0.80), 1.1)),
                palette.fg_primary,
                Rgba::new(1.0, 0.58, 0.56, 0.98),
            ),
            2 => (
                Rgba::new(1.0, 0.58, 0.14, if row.hovered { 0.28 } else { 0.20 }),
                Some((Rgba::new(1.0, 0.70, 0.26, 0.68), 1.0)),
                palette.fg_primary,
                Rgba::new(1.0, 0.82, 0.40, 0.96),
            ),
            _ => {
                let bg = if row.selected {
                    surface_active(palette)
                } else if row.hovered {
                    surface_hover(palette)
                } else {
                    surface_resting(palette)
                };
                let border = if row.selected {
                    Some((surface_active_border(palette), 1.1))
                } else if row.hovered {
                    Some((surface_hover_border(palette), 1.0))
                } else {
                    Some((surface_border(palette), 0.9))
                };
                let tc = if row.danger {
                    palette.fg_secondary
                } else {
                    palette.fg_primary
                };
                let bc = if row.danger {
                    Rgba::new(0.98, 0.72, 0.30, 0.92)
                } else {
                    palette.fg_secondary
                };
                (bg, border, tc, bc)
            }
        };
        fill_solid_rect(dc, rr, radius, bg);
        if let Some((bcol, bw)) = border {
            stroke_solid_rect(dc, rr.inset(0.4, 0.4), (radius - 0.4).max(0.0), bw, bcol);
        }
        let title_w = if row.badge.is_empty() {
            (rr.w - 20.0).max(20.0)
        } else if row.badge.len() <= 6 {
            (rr.w - 76.0).max(20.0)
        } else {
            (rr.w * 0.58 - 12.0).max(20.0)
        };
        let (title_rect, title_align, badge_rect, badge_align) = if panel.rtl {
            (
                Rect::new(rr.right() - 10.0 - title_w, rr.y, title_w, rr.h),
                TextAlign::Right,
                Rect::new(rr.x + 10.0, rr.y, (rr.w * 0.46 - 10.0).max(20.0), rr.h),
                TextAlign::Left,
            )
        } else {
            (
                Rect::new(rr.x + 10.0, rr.y, title_w, rr.h),
                TextAlign::Left,
                Rect::new(rr.x + rr.w * 0.54, rr.y, (rr.w * 0.46 - 10.0).max(20.0), rr.h),
                TextAlign::Right,
            )
        };
        text.draw_text(dc, &text.body, &row.title, title_rect, title_color, title_align);
        if !row.badge.is_empty() {
            text.draw_text(dc, &text.mono, &row.badge, badge_rect, badge_color, badge_align);
        }
    }

    // Visual drive cards and icon grid tiles (Windows Explorer-style This PC & folder grid).
    for tile in &panel.tiles {
        let tr = tile.spec.rect;
        let bg = if tile.pressed {
            surface_pressed(palette)
        } else if tile.hovered {
            surface_hover(palette)
        } else {
            surface_resting(palette)
        };
        if let Ok(geo) = build_squircle_geometry(factory, tile.spec)
            && let Ok(brush) = unsafe { dc.CreateSolidColorBrush(&d2d_color(bg), None) }
        {
            unsafe {
                dc.FillGeometry(&geo, &brush, None);
            }
        }
        let border = if tile.pressed {
            surface_active_border(palette)
        } else if tile.hovered {
            surface_hover_border(palette)
        } else {
            surface_border(palette)
        };
        if let Ok(geo) = build_squircle_geometry(factory, tile.spec)
            && let Ok(brush) = unsafe { dc.CreateSolidColorBrush(&d2d_color(border), None) }
        {
            unsafe {
                dc.DrawGeometry(&geo, &brush, if tile.hovered { 1.15 } else { 0.95 }, None);
            }
        }

        if let Some(ratio) = tile.usage_ratio {
            // Wide horizontal Windows Explorer drive card with capacity bar.
            let icon_rect = Rect::new(tr.x + 12.0, tr.y + (tr.h - 44.0) * 0.5, 52.0, 44.0);
            draw_tile_icon(dc, factory, text, tile.kind, icon_rect, &tile.ext_badge, palette);
            let tx = tr.x + 74.0;
            let tw = (tr.w - 88.0).max(40.0);
            text.draw_text(
                dc,
                &text.body_medium,
                &tile.title,
                Rect::new(tx, tr.y + 12.0, tw, 20.0),
                palette.fg_primary,
                TextAlign::Left,
            );
            let track = Rect::new(tx, tr.y + 38.0, tw, 7.0);
            fill_solid_rect(dc, track, 3.5, palette.fg_primary.with_alpha(0.16));
            let clamped = ratio.clamp(0.0, 1.0);
            if clamped > 0.005 {
                let fill_color = if clamped >= 0.88 {
                    Rgba::new(0.95, 0.27, 0.30, 0.96)
                } else {
                    Rgba::new(0.21, 0.61, 1.0, 0.96)
                };
                fill_solid_rect(
                    dc,
                    Rect::new(track.x, track.y, (track.w * clamped).max(6.0), track.h),
                    3.5,
                    fill_color,
                );
            }
            text.draw_text(
                dc,
                &text.caption,
                &tile.subtitle,
                Rect::new(tx, tr.y + 50.0, tw, 18.0),
                palette.fg_secondary,
                TextAlign::Left,
            );
        } else {
            // Vertical visual icon tile (Folder / Image / Video / Audio / Archive / App / Document).
            if let Some(bmp) = tile.icon.as_deref() {
                let chip_rect = Rect::new(tr.center().x - 19.0, tr.y + 11.0, 38.0, 38.0);
                fill_solid_rect(dc, chip_rect, 11.0, surface_hover(palette));
                stroke_solid_rect(dc, chip_rect.inset(0.5, 0.5), 10.5, 0.9, surface_border(palette));
                let dst = Rect::new(tr.center().x - 15.0, tr.y + 15.0, 30.0, 30.0);
                if !draw_icon_bitmap(dc, bmp, dst) {
                    let key = format!("{} {}", tile.title, tile.ext_badge);
                    draw_fallback_app_icon(dc, factory, &key, dst, palette);
                }
            } else if tile.kind == GlassTileKind::App && !tile.ext_badge.is_empty() {
                let chip_rect = Rect::new(tr.center().x - 19.0, tr.y + 11.0, 38.0, 38.0);
                fill_solid_rect(dc, chip_rect, 11.0, surface_hover(palette));
                stroke_solid_rect(dc, chip_rect.inset(0.5, 0.5), 10.5, 0.9, surface_border(palette));
                let dst = Rect::new(tr.center().x - 14.0, tr.y + 16.0, 28.0, 28.0);
                let key = format!("{} {}", tile.title, tile.ext_badge);
                draw_fallback_app_icon(dc, factory, &key, dst, palette);
            } else {
                let icon_rect = Rect::new(tr.center().x - 24.0, tr.y + 10.0, 48.0, 42.0);
                draw_tile_icon(dc, factory, text, tile.kind, icon_rect, &tile.ext_badge, palette);
            }
            let inner_w = (tr.w - 14.0).max(32.0);
            text.draw_text(
                dc,
                &text.body_medium,
                &tile.title,
                Rect::new(tr.x + 7.0, tr.y + 55.0, inner_w, 18.0),
                palette.fg_primary,
                TextAlign::Center,
            );
            text.draw_text(
                dc,
                &text.caption,
                &tile.subtitle,
                Rect::new(tr.x + 7.0, tr.y + 73.0, inner_w, 15.0),
                palette.fg_secondary,
                TextAlign::Center,
            );
        }
    }

    // Squircle action buttons.
    for btn in &panel.buttons {
        let br = btn.spec.rect;
        let bg = if btn.pressed {
            surface_pressed(palette)
        } else if btn.active {
            if btn.hovered {
                surface_pressed(palette)
            } else {
                surface_active(palette)
            }
        } else if btn.hovered {
            surface_hover(palette)
        } else {
            surface_resting(palette)
        };
        if let Ok(geo) = build_squircle_geometry(factory, btn.spec)
            && let Ok(brush) = unsafe { dc.CreateSolidColorBrush(&d2d_color(bg), None) }
        {
            unsafe {
                dc.FillGeometry(&geo, &brush, None);
            }
        }
        let border = if btn.active {
            surface_active_border(palette)
        } else if btn.hovered {
            surface_hover_border(palette)
        } else {
            surface_border(palette)
        };
        if let Ok(geo) = build_squircle_geometry(factory, btn.spec)
            && let Ok(brush) = unsafe { dc.CreateSolidColorBrush(&d2d_color(border), None) }
        {
            unsafe {
                dc.DrawGeometry(&geo, &brush, 1.0, None);
            }
        }
        if btn.icon != GlassButtonIcon::None && btn.label.is_empty() {
            let fg = if btn.active || btn.hovered {
                palette.fg_primary
            } else {
                palette.fg_secondary
            };
            draw_button_icon(dc, factory, btn.icon, br, fg, palette.accent);
        } else {
            let tx = if btn.icon != GlassButtonIcon::None {
                draw_button_icon(
                    dc,
                    factory,
                    btn.icon,
                    Rect::new(br.x + 12.0, br.center().y - 10.0, 20.0, 20.0),
                    palette.fg_primary,
                    palette.accent,
                );
                br.x + 38.0
            } else {
                br.x + 12.0
            };
            let tw = (br.right() - 10.0 - tx).max(20.0);
            text.draw_text(
                dc,
                &text.body_medium,
                &btn.label,
                Rect::new(tx, br.y + 5.0, tw, 19.0),
                palette.fg_primary,
                primary_align,
            );
            text.draw_text(
                dc,
                &text.caption,
                &btn.detail,
                Rect::new(tx, br.y + 23.0, tw, 15.0),
                palette.fg_secondary,
                primary_align,
            );
        }
    }

    // Slim solid scrollbar indicator when panel content exceeds visible viewport.
    if let Some(sb) = &panel.scrollbar {
        let tr = sb.track;
        let radius = (tr.w * 0.5).max(1.5);
        fill_solid_rect(dc, tr, radius, surface_resting(palette));
        stroke_solid_rect(dc, tr, radius, 0.8, surface_border(palette));
        let thumb_h = (tr.h * sb.thumb_ratio.clamp(0.12, 1.0)).max(20.0).min(tr.h);
        let thumb_y = tr.y + (tr.h - thumb_h).max(0.0) * sb.offset_ratio.clamp(0.0, 1.0);
        let thumb = Rect::new(tr.x, thumb_y, tr.w, thumb_h);
        fill_solid_rect(dc, thumb, radius, surface_active_border(palette));
    }

    text.set_rtl(false);
    Ok(())
}
