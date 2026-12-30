//! Color primitives and liquid-glass theme palettes.

use serde::{Deserialize, Serialize};

/// Linear-range sRGBA color in `[0.0, 1.0]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub fn clamped(self) -> Self {
        Self {
            r: self.r.clamp(0.0, 1.0),
            g: self.g.clamp(0.0, 1.0),
            b: self.b.clamp(0.0, 1.0),
            a: self.a.clamp(0.0, 1.0),
        }
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self {
            a: a.clamp(0.0, 1.0),
            ..self
        }
    }

    /// Converts to premultiplied 8-bit `[R, G, B, A]`.
    pub fn to_premultiplied_rgba8(self) -> [u8; 4] {
        let c = self.clamped();
        let to_u8 = |v: f32| (v * 255.0).round() as u8;
        [to_u8(c.r * c.a), to_u8(c.g * c.a), to_u8(c.b * c.a), to_u8(c.a)]
    }

    /// Relative luminance (WCAG 2.1 approximation on sRGB channels).
    pub fn luminance(self) -> f32 {
        let c = self.clamped();
        0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
    }
}

/// Visual theme mode honoring OS accessibility preferences.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    HighContrast,
}

/// Full color and surface finish palette for liquid-glass squircle boxes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GlassPalette {
    pub mode: ThemeMode,
    pub tint_top: Rgba,
    pub tint_bottom: Rgba,
    pub rim_top: Rgba,
    pub rim_bottom: Rgba,
    pub accent: Rgba,
    pub fg_primary: Rgba,
    pub fg_secondary: Rgba,
    pub shadow_strength: f32,
    pub micro_grain_alpha: f32,
    pub saturation_boost: f32,
}

impl GlassPalette {
    pub fn from_theme(mode: ThemeMode, accent: Rgba) -> Self {
        let accent = accent.clamped();
        match mode {
            ThemeMode::Dark => Self {
                mode,
                tint_top: Rgba::new(0.16, 0.19, 0.27, 0.20),
                tint_bottom: Rgba::new(0.05, 0.07, 0.12, 0.34),
                rim_top: Rgba::new(1.0, 1.0, 1.0, 0.68),
                rim_bottom: Rgba::new(0.74, 0.88, 1.0, 0.24),
                accent,
                fg_primary: Rgba::new(0.961, 0.969, 0.980, 1.0), // #F5F7FA
                fg_secondary: Rgba::new(0.604, 0.655, 0.741, 1.0), // #9AA7BD (>5.5:1 on #161B26, >7:1 on #0F1117)
                shadow_strength: 0.44,
                micro_grain_alpha: 0.018,
                saturation_boost: 1.85,
            },
            ThemeMode::Light => Self {
                mode,
                tint_top: Rgba::new(1.0, 1.0, 1.0, 0.44),
                tint_bottom: Rgba::new(0.92, 0.95, 1.0, 0.54),
                rim_top: Rgba::new(1.0, 1.0, 1.0, 0.92),
                rim_bottom: Rgba::new(0.20, 0.26, 0.36, 0.16),
                accent,
                fg_primary: Rgba::new(0.08, 0.10, 0.14, 0.94),
                fg_secondary: Rgba::new(0.28, 0.32, 0.38, 0.80),
                shadow_strength: 0.20,
                micro_grain_alpha: 0.014,
                saturation_boost: 1.60,
            },
            ThemeMode::HighContrast => Self {
                mode,
                tint_top: Rgba::new(0.0, 0.0, 0.0, 1.0),
                tint_bottom: Rgba::new(0.0, 0.0, 0.0, 1.0),
                rim_top: Rgba::new(1.0, 1.0, 1.0, 1.0),
                rim_bottom: Rgba::new(1.0, 1.0, 1.0, 1.0),
                accent: Rgba::new(1.0, 0.92, 0.0, 1.0),
                fg_primary: Rgba::new(1.0, 1.0, 1.0, 1.0),
                fg_secondary: Rgba::new(0.9, 0.9, 0.9, 1.0),
                shadow_strength: 0.0,
                micro_grain_alpha: 0.0,
                saturation_boost: 1.0,
            },
        }
    }

    pub fn default_accent() -> Rgba {
        Rgba::new(0.32, 0.64, 1.0, 1.0)
    }
}

impl Default for GlassPalette {
    fn default() -> Self {
        Self::from_theme(ThemeMode::Dark, Self::default_accent())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn premultiply_and_clamping() {
        let c = Rgba::new(1.5, 0.5, -0.2, 0.5);
        assert_eq!(c.to_premultiplied_rgba8(), [128, 64, 0, 128]);
    }

    #[test]
    fn themes_have_distinct_luminance_and_contrast() {
        let dark = GlassPalette::from_theme(ThemeMode::Dark, GlassPalette::default_accent());
        let light = GlassPalette::from_theme(ThemeMode::Light, GlassPalette::default_accent());
        assert!(dark.fg_primary.luminance() > dark.tint_bottom.luminance());
        assert!(light.fg_primary.luminance() < light.tint_top.luminance());
    }
}
