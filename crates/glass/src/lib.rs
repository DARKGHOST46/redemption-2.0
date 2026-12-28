//! Liquid-glass squircle renderer contract and pure-Rust SDF shadow generator.
//!
//! Phase 2 (Windows FFI) will add DirectComposition + D3D11/Direct2D/WARP backends inside this
//! crate while keeping all upper UI crates strictly free of `unsafe` code.

use thiserror::Error;
use velvet_core::color::GlassPalette;
use velvet_core::squircle::{Point, Rect, SquircleSpec};

pub mod scene;

#[cfg(windows)]
pub mod win;

pub use scene::{
    GlassButtonIcon, GlassButtonView, GlassCardView, GlassChipView, GlassGlyph, GlassListRowView,
    GlassPanelView, GlassScene, GlassScrollbarView, GlassSparklineView, GlassStatBarView, GlassTileKind,
    GlassTileView, OverlayCommand, OverlayEvent,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassBackendKind {
    DirectCompositionHardware,
    DirectCompositionWarp,
    SoftwareOffscreen,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlassBoxLayer {
    pub spec: SquircleSpec,
    pub palette: GlassPalette,
    pub elevation: f32,
    pub rim_width: f32,
    pub noise_alpha: f32,
}

impl GlassBoxLayer {
    pub fn new(spec: SquircleSpec, palette: GlassPalette) -> Self {
        Self {
            spec,
            palette,
            elevation: 10.0,
            rim_width: 1.0,
            noise_alpha: palette.micro_grain_alpha,
        }
    }
}

#[derive(Debug, Error)]
pub enum GlassError {
    #[error("graphics device lost; rebuild required")]
    DeviceLost,
    #[error("backend unavailable: {0}")]
    BackendUnavailable(String),
}

/// Safe trait implemented by Windows DirectComposition/Direct2D backends (Phase 2) and tests.
pub trait GlassRenderer {
    fn backend_kind(&self) -> GlassBackendKind;
    fn begin_frame(&mut self) -> Result<(), GlassError>;
    fn draw_glass_box(&mut self, layer: &GlassBoxLayer) -> Result<(), GlassError>;
    fn commit_frame(&mut self) -> Result<(), GlassError>;
    fn trim_idle_resources(&mut self);
}

/// Precomputed RGBA8 shadow buffer generated directly from a squircle's signed distance field.
#[derive(Clone, Debug, PartialEq)]
pub struct ShadowBuffer {
    pub width: u32,
    pub height: u32,
    pub pixels_rgba: Vec<u8>,
}

/// Generates a premultiplied black ambient + tight contact shadow around `spec`.
///
/// The returned image has dimensions `(spec.rect.w + 2 * reach, spec.rect.h + 2 * reach)` rounded up.
pub fn render_squircle_shadow_rgba(spec: SquircleSpec, reach: f32, strength: f32) -> ShadowBuffer {
    let reach = reach.max(1.0);
    let strength = strength.clamp(0.0, 1.0);
    let w = (spec.rect.w.max(0.0) + reach * 2.0).ceil().max(1.0) as u32;
    let h = (spec.rect.h.max(0.0) + reach * 2.0).ceil().max(1.0) as u32;
    let local = SquircleSpec::new(
        Rect::new(reach, reach, spec.rect.w.max(0.0), spec.rect.h.max(0.0)),
        spec.clamped_radius(),
        spec.clamped_smoothing(),
    );

    let mut pixels_rgba = Vec::with_capacity((w * h * 4) as usize);
    let contact_reach = (reach * 0.25).max(1.0);

    for y in 0..h {
        for x in 0..w {
            let d = local.sdf(Point::new(x as f32 + 0.5, y as f32 + 0.5));
            let ambient = (1.0 - (d / reach + 0.08).clamp(0.0, 1.0)).powi(3) * 0.65;
            let contact = (1.0 - (d / contact_reach).clamp(0.0, 1.0)).powi(2) * 0.35;
            let alpha = ((ambient + contact) * strength).clamp(0.0, 1.0);
            pixels_rgba.extend_from_slice(&[0, 0, 0, (alpha * 255.0).round() as u8]);
        }
    }

    ShadowBuffer {
        width: w,
        height: h,
        pixels_rgba,
    }
}

impl ShadowBuffer {
    pub fn alpha_at(&self, x: u32, y: u32) -> u8 {
        if x >= self.width || y >= self.height {
            return 0;
        }
        let idx = ((y * self.width + x) * 4 + 3) as usize;
        self.pixels_rgba[idx]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squircle_shadow_falls_off_to_zero_at_outer_corners() {
        let spec = SquircleSpec::new(Rect::new(0.0, 0.0, 48.0, 32.0), 12.0, 0.65);
        let reach = 16.0;
        let buf = render_squircle_shadow_rgba(spec, reach, 0.6);

        assert_eq!(buf.width, 80);
        assert_eq!(buf.height, 64);
        assert!(buf.alpha_at(buf.width / 2, buf.height / 2) > 100);
        assert_eq!(buf.alpha_at(0, 0), 0);
        assert_eq!(buf.alpha_at(buf.width - 1, buf.height - 1), 0);
    }
}
