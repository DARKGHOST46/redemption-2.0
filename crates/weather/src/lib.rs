#![forbid(unsafe_code)]
//! Local-first Weather module: offline atomic cache, condition/forecast models, Open-Meteo HTTPS
//! parser, and provider trait.
//!
//! Security & privacy contract:
//! - Works fully offline from cached JSON (`weather.json`).
//! - Never scrapes browser cookies/history or sends silent location pings.
//! - Online refreshes happen strictly when the user opts in (`config.security.allow_network_checks`
//!   or explicit Refresh click).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::Path;
use thiserror::Error;
use velvet_core::store::{StoreError, write_atomic};

#[derive(Debug, Error)]
pub enum WeatherError {
    #[error("network access disabled by security policy")]
    NetworkDisabled,
    #[error("provider error: {0}")]
    Provider(String),
    #[error("storage error: {0}")]
    Store(#[from] StoreError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeatherCondition {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Thunderstorm,
}

impl WeatherCondition {
    pub fn label(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::PartlyCloudy => "Partly Cloudy",
            Self::Cloudy => "Cloudy",
            Self::Fog => "Fog",
            Self::Rain => "Rain",
            Self::Snow => "Snow",
            Self::Thunderstorm => "Thunderstorm",
        }
    }

    pub fn from_wmo_code(code: u64) -> Self {
        match code {
            0 => Self::Clear,
            1 | 2 => Self::PartlyCloudy,
            3 => Self::Cloudy,
            45 | 48 => Self::Fog,
            51..=67 | 80..=82 => Self::Rain,
            71..=77 | 85 | 86 => Self::Snow,
            95..=99 => Self::Thunderstorm,
            _ => Self::Cloudy,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HourlyPoint {
    pub hour_label: String,
    pub temp_c: f32,
    pub precip_percent: u8,
    pub condition: WeatherCondition,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DailyForecast {
    pub day_label: String,
    pub low_c: f32,
    pub high_c: f32,
    pub condition: WeatherCondition,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeatherReport {
    pub city: String,
    pub fetched_at_unix: i64,
    pub temp_c: f32,
    pub feels_like_c: f32,
    pub humidity_percent: u8,
    pub wind_kph: f32,
    pub condition: WeatherCondition,
    pub hourly: Vec<HourlyPoint>,
    pub daily: Vec<DailyForecast>,
    /// Optional safe HTTPS link for "Open full forecast in browser".
    pub source_url: Option<String>,
}

impl WeatherReport {
    pub fn display_temp(&self, use_fahrenheit: bool) -> f32 {
        if use_fahrenheit {
            self.temp_c * 9.0 / 5.0 + 32.0
        } else {
            self.temp_c
        }
    }

    pub fn is_fresh(&self, now_unix: i64, ttl_minutes: u32) -> bool {
        let ttl_secs = i64::from(ttl_minutes) * 60;
        now_unix.saturating_sub(self.fetched_at_unix) <= ttl_secs
    }

    /// Returns `source_url` only when it uses `https://` to avoid unsafe scheme launches.
    pub fn safe_browser_url(&self) -> Option<&str> {
        self.source_url
            .as_deref()
            .filter(|url| url.starts_with("https://"))
    }
}

/// Builds a documented, key-free Open-Meteo HTTPS forecast URL for explicit coordinates.
pub fn open_meteo_url(lat: f64, lon: f64) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto"
    )
}

/// Parses an Open-Meteo JSON forecast response into a normalized `WeatherReport`.
pub fn parse_open_meteo_json(city: &str, json: &[u8], now_unix: i64) -> Result<WeatherReport, WeatherError> {
    let root: Value = serde_json::from_slice(json)?;
    let cur = root
        .get("current")
        .ok_or_else(|| WeatherError::Provider("missing 'current' object".to_string()))?;

    let temp_c = cur
        .get("temperature_2m")
        .and_then(Value::as_f64)
        .ok_or_else(|| WeatherError::Provider("missing temperature_2m".to_string()))? as f32;
    let feels_like_c = cur
        .get("apparent_temperature")
        .and_then(Value::as_f64)
        .map_or(temp_c, |v| v as f32);
    let humidity_percent = cur
        .get("relative_humidity_2m")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(100) as u8;
    let wind_kph = cur.get("wind_speed_10m").and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let condition = cur
        .get("weather_code")
        .and_then(Value::as_u64)
        .map_or(WeatherCondition::Cloudy, WeatherCondition::from_wmo_code);

    let mut daily = Vec::new();
    if let Some(d) = root.get("daily")
        && let (Some(times), Some(mins), Some(maxs), Some(codes)) = (
            d.get("time").and_then(Value::as_array),
            d.get("temperature_2m_min").and_then(Value::as_array),
            d.get("temperature_2m_max").and_then(Value::as_array),
            d.get("weather_code").and_then(Value::as_array),
        )
    {
        for (i, time_val) in times.iter().enumerate().take(5) {
            let label = time_val.as_str().unwrap_or("Day").to_string();
            let low_c = mins.get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let high_c = maxs.get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let code = codes.get(i).and_then(Value::as_u64).unwrap_or(3);
            daily.push(DailyForecast {
                day_label: label,
                low_c,
                high_c,
                condition: WeatherCondition::from_wmo_code(code),
            });
        }
    }

    Ok(WeatherReport {
        city: if city.trim().is_empty() {
            "Local".to_string()
        } else {
            city.trim().to_string()
        },
        fetched_at_unix: now_unix,
        temp_c,
        feels_like_c,
        humidity_percent,
        wind_kph,
        condition,
        hourly: Vec::new(),
        daily,
        source_url: Some("https://open-meteo.com/".to_string()),
    })
}

/// Trait implemented by an opt-in HTTPS provider (e.g., Open-Meteo) or offline mock.
pub trait WeatherProvider {
    fn id(&self) -> &str;
    fn fetch_current(
        &self,
        city: &str,
        lat: f64,
        lon: f64,
        now_unix: i64,
    ) -> Result<WeatherReport, WeatherError>;
}

/// Offline provider supplying deterministic sample data for UI development and self-checks.
#[derive(Clone, Copy, Debug, Default)]
pub struct OfflineMockWeatherProvider;

impl WeatherProvider for OfflineMockWeatherProvider {
    fn id(&self) -> &str {
        "offline-mock"
    }

    fn fetch_current(
        &self,
        city: &str,
        _lat: f64,
        _lon: f64,
        now_unix: i64,
    ) -> Result<WeatherReport, WeatherError> {
        Ok(WeatherReport {
            city: if city.trim().is_empty() {
                "Local Preview".to_string()
            } else {
                city.trim().to_string()
            },
            fetched_at_unix: now_unix,
            temp_c: 21.0,
            feels_like_c: 20.5,
            humidity_percent: 48,
            wind_kph: 11.0,
            condition: WeatherCondition::PartlyCloudy,
            hourly: vec![
                HourlyPoint {
                    hour_label: "Now".to_string(),
                    temp_c: 21.0,
                    precip_percent: 5,
                    condition: WeatherCondition::PartlyCloudy,
                },
                HourlyPoint {
                    hour_label: "+1h".to_string(),
                    temp_c: 22.0,
                    precip_percent: 10,
                    condition: WeatherCondition::Clear,
                },
            ],
            daily: vec![DailyForecast {
                day_label: "Today".to_string(),
                low_c: 14.0,
                high_c: 23.0,
                condition: WeatherCondition::PartlyCloudy,
            }],
            source_url: Some("https://open-meteo.com/".to_string()),
        })
    }
}

/// Atomic local JSON cache for instant startup with zero mandatory network calls.
pub struct WeatherCache;

impl WeatherCache {
    pub fn save(path: &Path, report: &WeatherReport) -> Result<(), WeatherError> {
        let json = serde_json::to_vec_pretty(report)?;
        write_atomic(path, &json)?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Option<WeatherReport>, WeatherError> {
        match fs::read_to_string(path) {
            Ok(text) => Ok(Some(serde_json::from_str(&text)?)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(WeatherError::Io(err)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_cache_roundtrip_freshness_and_safe_url() {
        let provider = OfflineMockWeatherProvider;
        let report = provider
            .fetch_current("Seattle", 47.6, -122.3, 1_700_000_000)
            .unwrap();
        assert!(report.is_fresh(1_700_000_600, 30));
        assert!(!report.is_fresh(1_700_003_600, 30));
        assert!((report.display_temp(true) - 69.8).abs() < 0.1);
        assert_eq!(report.safe_browser_url(), Some("https://open-meteo.com/"));

        let mut unsafe_report = report.clone();
        unsafe_report.source_url = Some("javascript:alert(1)".to_string());
        assert_eq!(unsafe_report.safe_browser_url(), None);

        let dir = std::env::temp_dir().join(format!("velvet-weather-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("weather.json");
        WeatherCache::save(&path, &report).unwrap();
        assert_eq!(WeatherCache::load(&path).unwrap(), Some(report));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_open_meteo_payload() {
        let sample = br#"{
            "current": {
                "temperature_2m": 18.4,
                "apparent_temperature": 17.9,
                "relative_humidity_2m": 62,
                "wind_speed_10m": 14.2,
                "weather_code": 61
            },
            "daily": {
                "time": ["2026-12-27"],
                "temperature_2m_min": [12.0],
                "temperature_2m_max": [19.5],
                "weather_code": [2]
            }
        }"#;
        let report = parse_open_meteo_json("London", sample, 1_700_000_000).unwrap();
        assert_eq!(report.city, "London");
        assert_eq!(report.condition, WeatherCondition::Rain);
        assert_eq!(report.humidity_percent, 62);
        assert_eq!(report.daily.len(), 1);
        assert_eq!(report.daily[0].condition, WeatherCondition::PartlyCloudy);
        assert!(open_meteo_url(51.5, -0.12).starts_with("https://api.open-meteo.com/"));
    }
}
