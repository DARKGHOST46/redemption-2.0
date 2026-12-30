#![forbid(unsafe_code)]
//! Squircle UI Bar layout engine and interactive controller for FloatingIslands, FullWidth, and
//! LeftAligned modes.

pub mod controller;

pub use controller::{
    BarAction, BarChip, BarController, BarScene, BarSnapshot, ButtonIcon, FloatingPanel, HiddenTrayEntry,
    IslandCard, OpenPanel, PanelButton, PanelListRow, PanelScrollbar, PanelSparkline, PanelStatRow,
    PanelTile, TileKind, TraySubview,
};

use velvet_core::config::{BarLayout, Config, Edge};
use velvet_core::models::{BarIslandKind, MonitorInfo};
use velvet_core::squircle::{Rect, SquircleSpec};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PillState {
    pub expanded: bool,
    pub active_title: Option<String>,
    pub privacy_indicator: bool,
}

#[derive(Clone, Debug, Default)]
pub struct BarState {
    pub pill: PillState,
    pub hovered_island: Option<BarIslandKind>,
    pub hidden_for_fullscreen: bool,
}

pub struct BarLayoutEngine;

impl BarLayoutEngine {
    /// Computes the ordered list of `(island_kind, SquircleSpec)` positioned inside `monitor.work_area`.
    pub fn compute_islands(
        config: &Config,
        monitor: &MonitorInfo,
        pill: &PillState,
    ) -> Vec<(BarIslandKind, SquircleSpec)> {
        Self::compute_islands_with_apps_width(config, monitor, pill, 220.0)
    }

    /// Computes ordered `(island_kind, SquircleSpec)` allowing the Apps island to expand for live chips.
    pub fn compute_islands_with_apps_width(
        config: &Config,
        monitor: &MonitorInfo,
        pill: &PillState,
        apps_width: f32,
    ) -> Vec<(BarIslandKind, SquircleSpec)> {
        let bar = &config.bar;
        let area = monitor.work_area;
        let h = bar.height.clamp(32.0, 96.0);
        let margin = bar.margin.max(0.0);
        let gap = 8.0_f32;
        let y = match bar.edge {
            Edge::Bottom => (area.bottom() - h - margin).max(area.y),
            Edge::Top => (area.y + margin).min((area.bottom() - h).max(area.y)),
        };

        let pill_w = if pill.expanded { 244.0 } else { 176.0 };
        let entries: [(BarIslandKind, f32); 12] = [
            (BarIslandKind::Start, 48.0),
            (BarIslandKind::AiChat, 48.0),
            (BarIslandKind::AllApps, 48.0),
            (BarIslandKind::Apps, apps_width.clamp(52.0, 460.0)),
            (BarIslandKind::Pill, pill_w),
            (BarIslandKind::Weather, 94.0),
            (BarIslandKind::SystemStats, 156.0),
            (BarIslandKind::HiddenTray, 38.0),
            (BarIslandKind::Sound, 38.0),
            (BarIslandKind::QuickSettings, 72.0),
            (BarIslandKind::Lang, 42.0),
            (BarIslandKind::Clock, 114.0),
        ];

        let smoothing = bar.squircle_smoothing.clamp(0.0, 1.0);
        let radius = bar.squircle_radius.clamp(0.0, h * 0.5);

        match bar.layout {
            BarLayout::Continuous => {
                let pad_x = 6.0_f32;
                let inner_sum: f32 = entries.iter().map(|(_, w)| *w).sum();
                let max_inner = (area.w - margin * 2.0 - pad_x * 2.0).max(0.0);
                let scale = if inner_sum > max_inner && inner_sum > 0.0 {
                    max_inner / inner_sum
                } else {
                    1.0
                };
                let scaled_inner = inner_sum * scale;
                let mut x = area.x + (area.w - scaled_inner) * 0.5;
                entries
                    .into_iter()
                    .map(|(kind, w)| {
                        let iw = w * scale;
                        let spec = SquircleSpec::new(Rect::new(x, y, iw, h), radius, smoothing);
                        x += iw;
                        (kind, spec)
                    })
                    .collect()
            }
            BarLayout::FloatingIslands => {
                let total_w: f32 =
                    entries.iter().map(|(_, w)| *w).sum::<f32>() + gap * (entries.len() - 1) as f32;
                let max_w = (area.w - margin * 2.0).max(0.0);
                let scale = if total_w > max_w && total_w > 0.0 {
                    max_w / total_w
                } else {
                    1.0
                };
                let scaled_total = total_w * scale;
                let mut x = area.x + (area.w - scaled_total) * 0.5;
                entries
                    .into_iter()
                    .map(|(kind, w)| {
                        let iw = w * scale;
                        let spec = SquircleSpec::new(Rect::new(x, y, iw, h), radius, smoothing);
                        x += iw + gap * scale;
                        (kind, spec)
                    })
                    .collect()
            }
            BarLayout::LeftAligned => {
                let mut x = area.x + margin;
                let max_x = area.right() - margin;
                entries
                    .into_iter()
                    .map(|(kind, w)| {
                        let iw = w.min((max_x - x).max(0.0));
                        let spec = SquircleSpec::new(Rect::new(x, y, iw, h), radius, smoothing);
                        x = (x + iw + gap).min(max_x);
                        (kind, spec)
                    })
                    .collect()
            }
            BarLayout::FullWidth => {
                let usable = (area.w - margin * 2.0).max(0.0);
                let base_total: f32 =
                    entries.iter().map(|(_, w)| *w).sum::<f32>() + gap * (entries.len() - 1) as f32;
                let extra = (usable - base_total).max(0.0);
                let mut x = area.x + margin;
                entries
                    .into_iter()
                    .map(|(kind, w)| {
                        let bonus = if kind == BarIslandKind::Apps { extra } else { 0.0 };
                        let iw = (w + bonus).min((area.right() - margin - x).max(0.0));
                        let spec = SquircleSpec::new(Rect::new(x, y, iw, h), radius * 0.75, smoothing);
                        x += iw + gap;
                        (kind, spec)
                    })
                    .collect()
            }
        }
    }

    /// Returns the single unified capsule bounding rect when `config.bar.layout == BarLayout::Continuous`.
    pub fn compute_bar_shell(
        config: &Config,
        islands: &[(BarIslandKind, SquircleSpec)],
    ) -> Option<SquircleSpec> {
        if config.bar.layout != BarLayout::Continuous || islands.is_empty() {
            return None;
        }
        let min_x = islands
            .iter()
            .map(|(_, s)| s.rect.x)
            .fold(f32::INFINITY, f32::min);
        let max_r = islands
            .iter()
            .map(|(_, s)| s.rect.right())
            .fold(f32::NEG_INFINITY, f32::max);
        let y = islands[0].spec_y();
        let h = islands[0].1.rect.h;
        let pad_x = 6.0_f32;
        let radius = config.bar.squircle_radius.clamp(0.0, h * 0.5);
        let smoothing = config.bar.squircle_smoothing.clamp(0.0, 1.0);
        Some(SquircleSpec::new(
            Rect::new(min_x - pad_x, y, (max_r - min_x) + pad_x * 2.0, h),
            radius,
            smoothing,
        ))
    }
}

trait SpecY {
    fn spec_y(&self) -> f32;
}
impl SpecY for (BarIslandKind, SquircleSpec) {
    fn spec_y(&self) -> f32 {
        self.1.rect.y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor() -> MonitorInfo {
        MonitorInfo {
            id: "DISPLAY1".to_string(),
            bounds: Rect::new(0.0, 0.0, 1920.0, 1080.0),
            work_area: Rect::new(0.0, 0.0, 1920.0, 1032.0),
            scale_factor: 1.0,
            primary: true,
        }
    }

    #[test]
    fn all_layouts_stay_inside_work_area_with_squircle_smoothing() {
        let m = monitor();
        for layout in [
            BarLayout::Continuous,
            BarLayout::FloatingIslands,
            BarLayout::FullWidth,
            BarLayout::LeftAligned,
        ] {
            let mut cfg = Config::default();
            cfg.bar.layout = layout;
            let islands = BarLayoutEngine::compute_islands(&cfg, &m, &PillState::default());
            assert_eq!(islands.len(), 12);
            for (_, spec) in &islands {
                assert!(
                    m.work_area.contains_rect(&spec.rect),
                    "layout={layout:?} rect={:?}",
                    spec.rect
                );
                assert!((spec.smoothing - cfg.bar.squircle_smoothing).abs() < 1e-6);
            }
            if layout == BarLayout::Continuous {
                let shell = BarLayoutEngine::compute_bar_shell(&cfg, &islands).expect("continuous shell");
                assert!(m.work_area.contains_rect(&shell.rect));
                for pair in islands.windows(2) {
                    assert!(
                        (pair[0].1.rect.right() - pair[1].1.rect.x).abs() < 0.01,
                        "segments must sit flush with zero gap in continuous bar"
                    );
                }
            }
        }
    }

    #[test]
    fn expanded_pill_grows_wider_than_compact_pill() {
        let cfg = Config::default();
        let m = monitor();
        let compact = BarLayoutEngine::compute_islands(&cfg, &m, &PillState::default());
        let expanded = BarLayoutEngine::compute_islands(
            &cfg,
            &m,
            &PillState {
                expanded: true,
                ..PillState::default()
            },
        );
        let cw = compact
            .iter()
            .find(|(k, _)| *k == BarIslandKind::Pill)
            .unwrap()
            .1
            .rect
            .w;
        let ew = expanded
            .iter()
            .find(|(k, _)| *k == BarIslandKind::Pill)
            .unwrap()
            .1
            .rect
            .w;
        assert!(ew > cw);
    }
}
