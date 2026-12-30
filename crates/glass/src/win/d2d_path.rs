//! Direct2D squircle path geometry, Composition geometric clip interop, and liquid-glass layer painting.

use crate::{GlassBoxLayer, GlassError, render_squircle_shadow_rgba};
use std::sync::OnceLock;
use velvet_core::color::{GlassPalette, Rgba, ThemeMode};
use velvet_core::squircle::{PathCmd, Rect, SquircleSpec};
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::UI::Composition::{CompositionGeometricClip, CompositionPath, Compositor};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_END_CLOSED, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_PROPERTIES1, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_INTERPOLATION_MODE_LINEAR,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, ID2D1DeviceContext, ID2D1Factory, ID2D1Factory1, ID2D1Geometry,
    ID2D1PathGeometry,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    IGeometrySource2DInterop, IGeometrySource2DInterop_Impl,
};
use windows_core::{Interface, Ref, Result as WinResult, implement};
use windows_numerics::Vector2;

fn d2d_color(c: Rgba) -> D2D1_COLOR_F {
    let c = c.clamped();
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

pub(crate) fn vec2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

/// Converts a `SquircleSpec` G2-continuous cubic Bezier contour into a Direct2D `ID2D1PathGeometry`.
pub fn build_squircle_geometry(
    factory: &ID2D1Factory1,
    spec: SquircleSpec,
) -> Result<ID2D1PathGeometry, GlassError> {
    let geo = unsafe { factory.CreatePathGeometry() }
        .map_err(|e| GlassError::BackendUnavailable(format!("CreatePathGeometry: {e}")))?;
    let sink = unsafe { geo.Open() }
        .map_err(|e| GlassError::BackendUnavailable(format!("ID2D1PathGeometry::Open: {e}")))?;

    let mut figure_open = false;
    for cmd in spec.to_path() {
        match cmd {
            PathCmd::MoveTo(pt) => {
                if figure_open {
                    unsafe { sink.EndFigure(D2D1_FIGURE_END_CLOSED) };
                }
                unsafe { sink.BeginFigure(vec2(pt.x, pt.y), D2D1_FIGURE_BEGIN_FILLED) };
                figure_open = true;
            }
            PathCmd::LineTo(pt) => {
                if figure_open {
                    unsafe { sink.AddLine(vec2(pt.x, pt.y)) };
                }
            }
            PathCmd::CubicTo { c1, c2, to } => {
                if figure_open {
                    unsafe {
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: vec2(c1.x, c1.y),
                            point2: vec2(c2.x, c2.y),
                            point3: vec2(to.x, to.y),
                        });
                    }
                }
            }
            PathCmd::Close => {
                if figure_open {
                    unsafe { sink.EndFigure(D2D1_FIGURE_END_CLOSED) };
                    figure_open = false;
                }
            }
        }
    }
    if figure_open {
        unsafe { sink.EndFigure(D2D1_FIGURE_END_CLOSED) };
    }
    unsafe { sink.Close() }
        .map_err(|e| GlassError::BackendUnavailable(format!("ID2D1GeometrySink::Close: {e}")))?;
    Ok(geo.into())
}

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
pub struct SquircleGeometrySource(pub ID2D1Geometry);

impl IGeometrySource2D_Impl for SquircleGeometrySource_Impl {}

impl IGeometrySource2DInterop_Impl for SquircleGeometrySource_Impl {
    fn GetGeometry(&self) -> WinResult<ID2D1Geometry> {
        Ok(self.0.clone())
    }

    fn TryGetGeometryUsingFactory(&self, _factory: Ref<'_, ID2D1Factory>) -> WinResult<ID2D1Geometry> {
        Ok(self.0.clone())
    }
}

/// Builds a Windows `CompositionGeometricClip` matching the exact G2 squircle contour.
pub fn create_composition_squircle_clip(
    compositor: &Compositor,
    factory: &ID2D1Factory1,
    spec: SquircleSpec,
) -> Result<CompositionGeometricClip, GlassError> {
    let d2d_geo = build_squircle_geometry(factory, spec)?;
    let source: IGeometrySource2D = SquircleGeometrySource(
        d2d_geo
            .cast()
            .map_err(|e| GlassError::BackendUnavailable(format!("cast ID2D1Geometry: {e}")))?,
    )
    .into();
    let comp_path = CompositionPath::Create(&source)
        .map_err(|e| GlassError::BackendUnavailable(format!("CompositionPath::Create: {e}")))?;
    let comp_geo = compositor
        .CreatePathGeometryWithPath(&comp_path)
        .map_err(|e| GlassError::BackendUnavailable(format!("CreatePathGeometryWithPath: {e}")))?;
    compositor
        .CreateGeometricClipWithGeometry(&comp_geo)
        .map_err(|e| GlassError::BackendUnavailable(format!("CreateGeometricClipWithGeometry: {e}")))
}

pub(crate) fn vertical_gradient_brush(
    dc: &ID2D1DeviceContext,
    rect: Rect,
    top: Rgba,
    bottom: Rgba,
) -> Result<windows::Win32::Graphics::Direct2D::ID2D1LinearGradientBrush, GlassError> {
    gradient_brush_stops(
        dc,
        vec2(rect.x, rect.y),
        vec2(rect.x, rect.bottom()),
        &[
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: d2d_color(top),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: d2d_color(bottom),
            },
        ],
    )
}

pub(crate) fn gradient_brush_stops(
    dc: &ID2D1DeviceContext,
    start: Vector2,
    end: Vector2,
    stops: &[D2D1_GRADIENT_STOP],
) -> Result<windows::Win32::Graphics::Direct2D::ID2D1LinearGradientBrush, GlassError> {
    let collection = unsafe {
        windows::Win32::Graphics::Direct2D::ID2D1RenderTarget::CreateGradientStopCollection(
            dc,
            stops,
            D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        )
    }
    .map_err(|e| GlassError::BackendUnavailable(format!("CreateGradientStopCollection: {e}")))?;
    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
        startPoint: start,
        endPoint: end,
    };
    unsafe { dc.CreateLinearGradientBrush(&props, None, &collection) }
        .map_err(|e| GlassError::BackendUnavailable(format!("CreateLinearGradientBrush: {e}")))
}

/// Paints Option A's solid opaque **Matte Obsidian** bar (`#0F1117`, zero glass/blur)
/// wrapped in a crisp `1.5px` **reactive azure-blue gradient outline** (`#005A9E -> #0078D4 -> #38BDF8 -> #5CC8FF`)
/// whose bright peak tracks `focus_x_ratio` (`0.0..=1.0`).
pub fn paint_solid_azure_bar(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    spec: SquircleSpec,
    palette: &GlassPalette,
    focus_x_ratio: Option<f32>,
) -> Result<(), GlassError> {
    let rect = spec.rect;
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return Ok(());
    }
    let is_light = palette.mode == ThemeMode::Light;
    let is_hc = palette.mode == ThemeMode::HighContrast;

    // Subtle crisp elevation shadow (no heavy glass glow).
    if !is_hc {
        let reach = 14.0_f32;
        let strength = if is_light { 0.16 } else { 0.42 };
        let shadow = render_squircle_shadow_rgba(spec, reach, strength);
        let mut bgra = shadow.pixels_rgba;
        for px in bgra.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
        }
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        if let Ok(bitmap) = unsafe {
            dc.CreateBitmap(
                D2D_SIZE_U {
                    width: shadow.width,
                    height: shadow.height,
                },
                Some(bgra.as_ptr().cast()),
                shadow.width * 4,
                &props,
            )
        } {
            let y_off = 3.0_f32;
            let dest = D2D_RECT_F {
                left: rect.x - reach,
                top: rect.y - reach + y_off,
                right: rect.x - reach + shadow.width as f32,
                bottom: rect.y - reach + y_off + shadow.height as f32,
            };
            unsafe {
                dc.DrawBitmap(
                    &bitmap,
                    Some(&dest),
                    1.0,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    None,
                    None,
                );
            }
        }
    }

    // Solid opaque Matte Obsidian fill (#0F1117) or clean light matte (#F4F6F9).
    let fill_color = if is_hc {
        Rgba::new(0.0, 0.0, 0.0, 1.0)
    } else if is_light {
        Rgba::new(0.957, 0.965, 0.976, 1.0)
    } else {
        Rgba::new(0.059, 0.067, 0.090, 1.0)
    };
    let fill_geo = build_squircle_geometry(factory, spec)?;
    let fill_brush = unsafe { dc.CreateSolidColorBrush(&d2d_color(fill_color), None) }
        .map_err(|e| GlassError::BackendUnavailable(format!("CreateSolidColorBrush: {e}")))?;
    unsafe {
        dc.FillGeometry(&fill_geo, &fill_brush, None);
    }

    // Subtle 1px inner top highlight for machined precision (still 100% solid, zero glass).
    if !is_hc {
        let inner_spec = SquircleSpec::new(
            rect.inset(1.5, 1.5),
            (spec.clamped_radius() - 1.5).max(0.0),
            spec.clamped_smoothing(),
        );
        if let Ok(inner_geo) = build_squircle_geometry(factory, inner_spec)
            && let Ok(inner_br) = unsafe {
                dc.CreateSolidColorBrush(
                    &d2d_color(if is_light {
                        Rgba::new(1.0, 1.0, 1.0, 0.85)
                    } else {
                        Rgba::new(1.0, 1.0, 1.0, 0.06)
                    }),
                    None,
                )
            }
        {
            unsafe {
                dc.DrawGeometry(&inner_geo, &inner_br, 1.0, None);
            }
        }
    }

    // Reactive 1.5px azure-blue gradient outline (#005A9E -> #0078D4 -> #38BDF8 -> #5CC8FF).
    let stroke_spec = SquircleSpec::new(
        rect.inset(0.75, 0.75),
        (spec.clamped_radius() - 0.75).max(0.0),
        spec.clamped_smoothing(),
    );
    let stroke_geo = build_squircle_geometry(factory, stroke_spec)?;
    let peak = focus_x_ratio.unwrap_or(0.28).clamp(0.14, 0.86);
    let lo = (peak - 0.22).clamp(0.02, 0.90);
    let hi = (peak + 0.22).clamp(0.10, 0.98);
    let edge_col = if is_hc {
        palette.accent
    } else {
        Rgba::new(0.0, 0.353, 0.620, 0.88) // #005A9E
    };
    let mid_col = if is_hc {
        palette.accent
    } else {
        Rgba::new(0.0, 0.471, 0.831, 0.98) // #0078D4
    };
    let peak_col = if is_hc {
        palette.accent
    } else {
        Rgba::new(0.361, 0.784, 1.0, 1.0) // #5CC8FF
    };
    let sky_col = if is_hc {
        palette.accent
    } else {
        Rgba::new(0.220, 0.741, 0.973, 0.96) // #38BDF8
    };
    let outline_brush = gradient_brush_stops(
        dc,
        vec2(rect.x, rect.y),
        vec2(rect.right(), rect.bottom()),
        &[
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: d2d_color(edge_col),
            },
            D2D1_GRADIENT_STOP {
                position: lo,
                color: d2d_color(mid_col),
            },
            D2D1_GRADIENT_STOP {
                position: peak,
                color: d2d_color(peak_col),
            },
            D2D1_GRADIENT_STOP {
                position: hi,
                color: d2d_color(sky_col),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: d2d_color(edge_col),
            },
        ],
    )?;
    unsafe {
        dc.DrawGeometry(&stroke_geo, &outline_brush, 1.6, None);
    }
    Ok(())
}

/// Paints an 8-stage physically inspired thick liquid-glass squircle slab:
/// 1. Dual-layer SDF ambient + contact shadow.
/// 2. Underside physical glass slab thickness bevel lip.
/// 3. 3-stop layered translucent tint fill (over live GPU HostBackdrop blur).
/// 4. Single clipped optical interior: internal AO edge shading, bottom vignette,
///    curved top caustic sheen, bottom bounce reflection, chromatic edge dispersion glint,
///    and cached anti-banding micro-grain.
/// 5. Outer dark anchor hairline.
/// 6. Machined triple-rim specular bevel (Fresnel diagonal, inner bright bevel, AO crease ring).
pub fn paint_squircle_layer(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory1,
    layer: &GlassBoxLayer,
) -> Result<(), GlassError> {
    let rect = layer.spec.rect;
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return Ok(());
    }
    let is_hc = layer.palette.mode == ThemeMode::HighContrast;
    let is_light = layer.palette.mode == ThemeMode::Light;

    // 1. Precomputed SDF ambient + tight contact shadow.
    if layer.palette.shadow_strength > 0.0 && layer.elevation > 0.0 {
        let reach = (layer.elevation * 1.4).clamp(4.0, 48.0);
        let shadow = render_squircle_shadow_rgba(layer.spec, reach, layer.palette.shadow_strength);
        let mut bgra = shadow.pixels_rgba;
        for px in bgra.as_chunks_mut::<4>().0 {
            px.swap(0, 2); // RGBA -> BGRA (zeroes remain zeroes for black shadow)
        }
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let bitmap = unsafe {
            dc.CreateBitmap(
                D2D_SIZE_U {
                    width: shadow.width,
                    height: shadow.height,
                },
                Some(bgra.as_ptr().cast()),
                shadow.width * 4,
                &props,
            )
        }
        .map_err(|e| GlassError::BackendUnavailable(format!("CreateBitmap(shadow): {e}")))?;
        let y_off = (reach * 0.22).round();
        let dest = D2D_RECT_F {
            left: rect.x - reach,
            top: rect.y - reach + y_off,
            right: rect.x - reach + shadow.width as f32,
            bottom: rect.y - reach + y_off + shadow.height as f32,
        };
        unsafe {
            dc.DrawBitmap(
                &bitmap,
                Some(&dest),
                1.0,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
    }

    // 2. Underside physical glass slab thickness bevel lip.
    if !is_hc && rect.h >= 24.0 {
        let lip_spec = SquircleSpec::new(
            Rect::new(rect.x, rect.y + 2.2, rect.w, rect.h),
            layer.spec.clamped_radius(),
            layer.spec.clamped_smoothing(),
        );
        let lip_geo = build_squircle_geometry(factory, lip_spec)?;
        let lip_bottom = if is_light {
            Rgba::new(0.15, 0.22, 0.34, 0.16)
        } else {
            Rgba::new(0.58, 0.78, 1.0, 0.22)
        };
        let lip_brush = gradient_brush_stops(
            dc,
            vec2(lip_spec.rect.x, lip_spec.rect.y),
            vec2(lip_spec.rect.x, lip_spec.rect.bottom()),
            &[
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: d2d_color(Rgba::new(0.0, 0.0, 0.0, 0.0)),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.72,
                    color: d2d_color(Rgba::new(
                        lip_bottom.r,
                        lip_bottom.g,
                        lip_bottom.b,
                        lip_bottom.a * 0.15,
                    )),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: d2d_color(lip_bottom),
                },
            ],
        )?;
        unsafe {
            dc.FillGeometry(&lip_geo, &lip_brush, None);
        }
    }

    // 3. 3-stop vertical liquid-glass tint fill clipped to the exact G2 squircle geometry.
    let fill_geo = build_squircle_geometry(factory, layer.spec)?;
    let top = layer.palette.tint_top;
    let bot = layer.palette.tint_bottom;
    let lift = if is_hc { 0.0 } else { 0.025 };
    let mid = Rgba::new(
        top.r * 0.55 + bot.r * 0.45 + lift,
        top.g * 0.55 + bot.g * 0.45 + lift,
        top.b * 0.55 + bot.b * 0.45 + lift,
        top.a * 0.58 + bot.a * 0.42,
    );
    let tint_brush = gradient_brush_stops(
        dc,
        vec2(rect.x, rect.y),
        vec2(rect.x, rect.bottom()),
        &[
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: d2d_color(top),
            },
            D2D1_GRADIENT_STOP {
                position: 0.44,
                color: d2d_color(mid),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: d2d_color(bot),
            },
        ],
    )?;
    unsafe {
        dc.FillGeometry(&fill_geo, &tint_brush, None);
    }

    // 4. Single clipped optical interior: internal AO, caustic sheen, bounce light,
    // chromatic dispersion edge glint, and cached micro-grain.
    let want_optics = !is_hc;
    let want_grain = layer.noise_alpha > 0.001;
    if want_optics || want_grain {
        let g_rect = D2D_RECT_F {
            left: rect.x,
            top: rect.y,
            right: rect.right(),
            bottom: rect.bottom(),
        };
        unsafe {
            dc.PushLayer(
                &windows::Win32::Graphics::Direct2D::D2D1_LAYER_PARAMETERS1 {
                    contentBounds: g_rect,
                    geometricMask: std::mem::ManuallyDrop::new(Some(
                        fill_geo
                            .cast()
                            .map_err(|e| GlassError::BackendUnavailable(format!("cast mask: {e}")))?,
                    )),
                    opacity: 1.0,
                    ..Default::default()
                },
                None,
            );
        }
        if want_optics {
            // 4a. Bottom internal ambient-occlusion vignette (24% height).
            let ao_h = (rect.h * 0.24).max(4.0);
            let ao_alpha = if is_light { 0.08 } else { 0.22 };
            let ao_brush = vertical_gradient_brush(
                dc,
                Rect::new(rect.x, rect.bottom() - ao_h, rect.w, ao_h),
                Rgba::new(0.0, 0.0, 0.0, 0.0),
                Rgba::new(0.0, 0.0, 0.0, ao_alpha),
            )?;
            let ao_rect = D2D_RECT_F {
                left: rect.x,
                top: rect.bottom() - ao_h,
                right: rect.right(),
                bottom: rect.bottom(),
            };
            unsafe {
                dc.FillRectangle(&ao_rect, &ao_brush);
            }

            // 4b. Left/right subtle internal edge AO (8px) for recessed crystal thickness.
            let side_w = 8.0_f32.min(rect.w * 0.25);
            let side_alpha = if is_light { 0.05 } else { 0.14 };
            if side_w >= 2.0 {
                let left_ao = gradient_brush_stops(
                    dc,
                    vec2(rect.x, rect.y),
                    vec2(rect.x + side_w, rect.y),
                    &[
                        D2D1_GRADIENT_STOP {
                            position: 0.0,
                            color: d2d_color(Rgba::new(0.0, 0.0, 0.0, side_alpha)),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 1.0,
                            color: d2d_color(Rgba::new(0.0, 0.0, 0.0, 0.0)),
                        },
                    ],
                )?;
                let right_ao = gradient_brush_stops(
                    dc,
                    vec2(rect.right() - side_w, rect.y),
                    vec2(rect.right(), rect.y),
                    &[
                        D2D1_GRADIENT_STOP {
                            position: 0.0,
                            color: d2d_color(Rgba::new(0.0, 0.0, 0.0, 0.0)),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 1.0,
                            color: d2d_color(Rgba::new(0.0, 0.0, 0.0, side_alpha)),
                        },
                    ],
                )?;
                unsafe {
                    dc.FillRectangle(
                        &D2D_RECT_F {
                            left: rect.x,
                            top: rect.y,
                            right: rect.x + side_w,
                            bottom: rect.bottom(),
                        },
                        &left_ao,
                    );
                    dc.FillRectangle(
                        &D2D_RECT_F {
                            left: rect.right() - side_w,
                            top: rect.y,
                            right: rect.right(),
                            bottom: rect.bottom(),
                        },
                        &right_ao,
                    );
                }
            }

            // 4c. Curved convex top specular caustic sheen (upper 36%).
            let sheen_h = (rect.h * 0.36).max(4.0);
            let sheen_alpha = if is_light { 0.44 } else { 0.26 };
            let sheen_brush = gradient_brush_stops(
                dc,
                vec2(rect.x, rect.y),
                vec2(rect.x, rect.y + sheen_h),
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: d2d_color(Rgba::new(1.0, 1.0, 1.0, sheen_alpha)),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.42,
                        color: d2d_color(Rgba::new(1.0, 1.0, 1.0, sheen_alpha * 0.27)),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: d2d_color(Rgba::new(1.0, 1.0, 1.0, 0.0)),
                    },
                ],
            )?;
            let sheen_rect = D2D_RECT_F {
                left: rect.x,
                top: rect.y,
                right: rect.right(),
                bottom: rect.y + sheen_h,
            };
            unsafe {
                dc.FillRectangle(&sheen_rect, &sheen_brush);
            }

            // 4d. Soft bottom internal bounce reflection (lowest 11%).
            let bounce_h = (rect.h * 0.11).max(3.0);
            let bounce_col = if is_light {
                Rgba::new(1.0, 1.0, 1.0, 0.22)
            } else {
                Rgba::new(0.70, 0.88, 1.0, 0.13)
            };
            let bounce_brush = vertical_gradient_brush(
                dc,
                Rect::new(rect.x, rect.bottom() - bounce_h, rect.w, bounce_h),
                Rgba::new(bounce_col.r, bounce_col.g, bounce_col.b, 0.0),
                bounce_col,
            )?;
            unsafe {
                dc.FillRectangle(
                    &D2D_RECT_F {
                        left: rect.x,
                        top: rect.bottom() - bounce_h,
                        right: rect.right(),
                        bottom: rect.bottom(),
                    },
                    &bounce_brush,
                );
            }

            // 4e. Subtle diagonal chromatic dispersion edge glint (top-left cyan -> bottom-right warm).
            let disp_spec = SquircleSpec::new(
                rect.inset(1.1, 1.1),
                (layer.spec.clamped_radius() - 1.1).max(0.0),
                layer.spec.clamped_smoothing(),
            );
            let disp_geo = build_squircle_geometry(factory, disp_spec)?;
            let disp_brush = gradient_brush_stops(
                dc,
                vec2(disp_spec.rect.x, disp_spec.rect.y),
                vec2(disp_spec.rect.right(), disp_spec.rect.bottom()),
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: d2d_color(Rgba::new(0.46, 0.86, 1.0, if is_light { 0.22 } else { 0.28 })),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.45,
                        color: d2d_color(Rgba::new(1.0, 1.0, 1.0, 0.0)),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.55,
                        color: d2d_color(Rgba::new(1.0, 1.0, 1.0, 0.0)),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: d2d_color(Rgba::new(1.0, 0.72, 0.56, if is_light { 0.14 } else { 0.16 })),
                    },
                ],
            )?;
            unsafe {
                dc.DrawGeometry(&disp_geo, &disp_brush, 1.1, None);
            }
        }
        if want_grain {
            let grain = build_grain_bitmap(dc, layer.noise_alpha)?;
            unsafe {
                dc.DrawBitmap(
                    &grain,
                    Some(&g_rect),
                    1.0,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    None,
                    None,
                );
            }
        }
        unsafe {
            dc.PopLayer();
        }
    }

    // 5. Outer dark anchor hairline so luminous glass stays defined over bright wallpapers.
    if !is_hc {
        let anchor_w = 0.75_f32;
        let anchor_inset = anchor_w * 0.5;
        let anchor_spec = SquircleSpec::new(
            rect.inset(anchor_inset, anchor_inset),
            (layer.spec.clamped_radius() - anchor_inset).max(0.0),
            layer.spec.clamped_smoothing(),
        );
        let anchor_geo = build_squircle_geometry(factory, anchor_spec)?;
        let anchor_color = if is_light {
            Rgba::new(0.08, 0.10, 0.16, 0.20)
        } else {
            Rgba::new(0.0, 0.0, 0.0, 0.38)
        };
        if let Ok(anchor_brush) = unsafe { dc.CreateSolidColorBrush(&d2d_color(anchor_color), None) } {
            unsafe {
                dc.DrawGeometry(&anchor_geo, &anchor_brush, anchor_w, None);
            }
        }
    }

    // 6. Machined triple-rim specular finish: primary Fresnel + inner bright bevel + AO crease ring.
    if layer.rim_width > 0.0 {
        let rim_w = layer.rim_width.max(1.25);
        let inset = 0.65_f32;
        let rim_spec = SquircleSpec::new(
            rect.inset(inset, inset),
            (layer.spec.clamped_radius() - inset).max(0.0),
            layer.spec.clamped_smoothing(),
        );
        let rim_geo = build_squircle_geometry(factory, rim_spec)?;
        let rt = layer.palette.rim_top;
        let rb = layer.palette.rim_bottom;
        let rim_mid = Rgba::new(
            rt.r * 0.5 + rb.r * 0.5,
            rt.g * 0.5 + rb.g * 0.5,
            rt.b * 0.5 + rb.b * 0.5,
            if is_hc { rt.a } else { rb.a * 0.55 },
        );
        let rim_brush = gradient_brush_stops(
            dc,
            vec2(rim_spec.rect.x, rim_spec.rect.y),
            vec2(rim_spec.rect.right(), rim_spec.rect.bottom()),
            &[
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: d2d_color(rt),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.46,
                    color: d2d_color(rim_mid),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: d2d_color(rb),
                },
            ],
        )?;
        unsafe {
            dc.DrawGeometry(&rim_geo, &rim_brush, rim_w, None);
        }

        if !is_hc {
            let bevel_w = 0.85_f32;
            let bevel_inset = 1.8_f32;
            let bevel_spec = SquircleSpec::new(
                rect.inset(bevel_inset, bevel_inset),
                (layer.spec.clamped_radius() - bevel_inset).max(0.0),
                layer.spec.clamped_smoothing(),
            );
            let bevel_geo = build_squircle_geometry(factory, bevel_spec)?;
            let bevel_top = if is_light { 0.48 } else { 0.24 };
            let bevel_bot = if is_light { 0.08 } else { 0.04 };
            let bevel_brush = vertical_gradient_brush(
                dc,
                bevel_spec.rect,
                Rgba::new(1.0, 1.0, 1.0, bevel_top),
                Rgba::new(1.0, 1.0, 1.0, bevel_bot),
            )?;
            unsafe {
                dc.DrawGeometry(&bevel_geo, &bevel_brush, bevel_w, None);
            }

            let crease_w = 0.70_f32;
            let crease_inset = 2.65_f32;
            let crease_spec = SquircleSpec::new(
                rect.inset(crease_inset, crease_inset),
                (layer.spec.clamped_radius() - crease_inset).max(0.0),
                layer.spec.clamped_smoothing(),
            );
            let crease_geo = build_squircle_geometry(factory, crease_spec)?;
            let crease_col = Rgba::new(0.0, 0.0, 0.0, if is_light { 0.08 } else { 0.22 });
            if let Ok(crease_brush) = unsafe { dc.CreateSolidColorBrush(&d2d_color(crease_col), None) } {
                unsafe {
                    dc.DrawGeometry(&crease_geo, &crease_brush, crease_w, None);
                }
            }
        }
    }

    Ok(())
}

fn cached_grain_luma() -> &'static [u8; 1024] {
    static GRAIN_LUMA: OnceLock<[u8; 1024]> = OnceLock::new();
    GRAIN_LUMA.get_or_init(|| {
        let mut out = [0u8; 1024];
        let mut state: u32 = 0x9E37_79B9;
        for slot in &mut out {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            *slot = (state & 0xFF) as u8;
        }
        out
    })
}

fn build_grain_bitmap(
    dc: &ID2D1DeviceContext,
    alpha: f32,
) -> Result<windows::Win32::Graphics::Direct2D::ID2D1Bitmap1, GlassError> {
    const N: u32 = 32;
    let a = (alpha.clamp(0.0, 0.25) * 255.0).round() as u8;
    let mut px = Vec::with_capacity((N * N * 4) as usize);
    for &sample in cached_grain_luma() {
        let luma = (sample as u16 * a as u16 / 255) as u8;
        px.extend_from_slice(&[luma, luma, luma, a]);
    }
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    };
    unsafe {
        dc.CreateBitmap(
            D2D_SIZE_U { width: N, height: N },
            Some(px.as_ptr().cast()),
            N * 4,
            &props,
        )
    }
    .map_err(|e| GlassError::BackendUnavailable(format!("CreateBitmap(grain): {e}")))
}
