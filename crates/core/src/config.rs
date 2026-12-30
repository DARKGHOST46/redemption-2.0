//! Configuration schema with safe, privacy-preserving defaults.

use crate::color::ThemeMode;
use crate::squircle::SquircleSpec;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BarLayout {
    #[default]
    Continuous,
    FloatingIslands,
    FullWidth,
    LeftAligned,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
    #[default]
    Bottom,
    Top,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionStyle {
    #[default]
    Fluid,
    Snappy,
    Calm,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarConfig {
    pub layout: BarLayout,
    pub edge: Edge,
    pub auto_hide: bool,
    pub per_monitor: bool,
    pub height: f32,
    pub margin: f32,
    pub squircle_radius: f32,
    pub squircle_smoothing: f32,
}

impl Default for BarConfig {
    fn default() -> Self {
        Self {
            layout: BarLayout::Continuous,
            edge: Edge::Bottom,
            auto_hide: false,
            per_monitor: true,
            height: 46.0,
            margin: 10.0,
            squircle_radius: 20.0,
            squircle_smoothing: SquircleSpec::DEFAULT_SMOOTHING,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionConfig {
    pub style: MotionStyle,
    pub reduced_motion: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SecurityConfig {
    /// Default to side-by-side preview mode without hiding Explorer's taskbar.
    pub safe_try_mode: bool,
    /// Encrypt sensitive local state (e.g., clipboard stash) via Windows DPAPI.
    pub encrypt_local_data: bool,
    /// Block outbound network calls (updates, online weather) until opted in.
    pub allow_network_checks: bool,
    /// Reject any future update lacking an offline Ed25519 signature.
    pub require_signed_updates: bool,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            safe_try_mode: true,
            encrypt_local_data: true,
            allow_network_checks: false,
            require_signed_updates: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherConfig {
    pub enabled: bool,
    pub city: String,
    pub latitude: f64,
    pub longitude: f64,
    pub use_fahrenheit: bool,
    pub cache_ttl_minutes: u32,
}

impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            city: String::new(),
            latitude: 0.0,
            longitude: 0.0,
            use_fahrenheit: false,
            cache_ttl_minutes: 30,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MoStateConfig {
    pub enabled: bool,
    pub sound: bool,
}

impl Default for MoStateConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            sound: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileConfig {
    pub name: String,
    pub avatar_path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionConfig {
    pub enabled: bool,
}

impl Default for CompanionConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: ThemeMode,
    pub locale: String,
    pub bar: BarConfig,
    pub mostate: MoStateConfig,
    pub profile: ProfileConfig,
    pub companion: CompanionConfig,
    pub motion: MotionConfig,
    pub security: SecurityConfig,
    pub weather: WeatherConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            locale: "en".to_string(),
            bar: BarConfig::default(),
            mostate: MoStateConfig::default(),
            profile: ProfileConfig::default(),
            companion: CompanionConfig::default(),
            motion: MotionConfig::default(),
            security: SecurityConfig::default(),
            weather: WeatherConfig::default(),
        }
    }
}

impl Config {
    pub fn from_toml(input: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(input)
    }

    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_default_config() {
        let cfg = Config::default();
        let encoded = cfg.to_toml().expect("serialize default config");
        let decoded = Config::from_toml(&encoded).expect("deserialize default config");
        assert_eq!(cfg, decoded);
        assert!(decoded.security.safe_try_mode);
        assert!(decoded.security.require_signed_updates);
        assert!(!decoded.security.allow_network_checks);
    }

    #[test]
    fn partial_toml_fills_safe_defaults() {
        let decoded = Config::from_toml(
            r#"
            locale = "fr"
            [bar]
            layout = "left_aligned"
            "#,
        )
        .expect("parse partial config");
        assert_eq!(decoded.locale, "fr");
        assert_eq!(decoded.bar.layout, BarLayout::LeftAligned);
        assert!((decoded.bar.squircle_smoothing - SquircleSpec::DEFAULT_SMOOTHING).abs() < 1e-6);
        assert!(decoded.security.encrypt_local_data);
    }
}
