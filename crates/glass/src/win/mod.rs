//! Windows DirectComposition + D3D11 + Direct2D liquid-glass squircle backend.

pub mod bar_host;
pub mod compositor;
pub mod d2d_path;
pub mod device;
pub mod effect;
pub mod text;

pub use bar_host::{probe_backdrop_mode, run_interactive_overlay};
pub use compositor::run_glass_preview;
pub use d2d_path::{build_squircle_geometry, create_composition_squircle_clip, paint_squircle_layer};
pub use device::GlassDevice;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GlassBoxLayer;
    use crate::scene::{
        GlassButtonView, GlassCardView, GlassChipView, GlassGlyph, GlassPanelView, GlassScene,
        GlassStatBarView, GlassTileKind, GlassTileView,
    };
    use velvet_core::color::GlassPalette;
    use velvet_core::squircle::{Rect, SquircleSpec};

    #[test]
    fn d2d_squircle_geometry_area_and_hit_test() {
        let device = GlassDevice::new(true).expect("create WARP GlassDevice");
        let spec = SquircleSpec::new(Rect::new(10.0, 10.0, 120.0, 60.0), 18.0, 0.65);
        let geo = build_squircle_geometry(device.factory(), spec).expect("build squircle geometry");

        let area = unsafe { geo.ComputeArea(None, 0.25) }.expect("compute area");
        assert!(
            area > 5_000.0 && area < 7_200.0,
            "unexpected squircle area: {area}"
        );

        let center_hit =
            unsafe { geo.FillContainsPoint(windows_numerics::Vector2 { X: 70.0, Y: 40.0 }, None, 0.25) }
                .expect("center fill test");
        assert!(center_hit.as_bool());

        let corner_hit =
            unsafe { geo.FillContainsPoint(windows_numerics::Vector2 { X: 10.2, Y: 10.2 }, None, 0.25) }
                .expect("corner fill test");
        assert!(!corner_hit.as_bool());
    }

    #[test]
    fn glass_device_renders_offscreen_squircle_bgra() {
        let device = GlassDevice::new(false).expect("create GlassDevice");
        let spec = SquircleSpec::new(Rect::new(20.0, 20.0, 120.0, 60.0), 18.0, 0.65);
        let layer = GlassBoxLayer::new(spec, GlassPalette::default());

        let bgra = device
            .render_offscreen_bgra(160, 100, 1.0, &[layer])
            .expect("render offscreen");
        assert_eq!(bgra.len(), 160 * 100 * 4);

        let alpha_at = |x: usize, y: usize| bgra[(y * 160 + x) * 4 + 3];
        assert!(
            alpha_at(80, 50) > 50,
            "center pixel should be tinted glass, got alpha={}",
            alpha_at(80, 50)
        );
        assert_eq!(alpha_at(0, 0), 0, "outer corner should remain fully transparent");

        device.trim_idle_resources();
    }

    #[test]
    fn glass_device_renders_interactive_bar_and_panel_with_directwrite() {
        let device = GlassDevice::new(false).expect("create GlassDevice");
        let palette = GlassPalette::default();
        let scene = GlassScene {
            visible: true,
            bar_shell: None,
            cards: vec![
                GlassCardView {
                    id: 1,
                    spec: SquircleSpec::new(Rect::new(24.0, 260.0, 180.0, 48.0), 18.0, 0.65),
                    glyph: GlassGlyph::None,
                    primary: String::new(),
                    secondary: String::new(),
                    hovered: true,
                    pressed: false,
                    active: false,
                    accent_dot: false,
                    docked: false,
                    divider_left: false,
                    reactive_focus: None,
                    chips: vec![GlassChipView {
                        rect: Rect::new(34.0, 267.0, 34.0, 34.0),
                        radius: 11.0,
                        label: String::new(),
                        app_id: "code".to_string(),
                        icon: None,
                        active: true,
                        hovered: false,
                    }],
                },
                GlassCardView {
                    id: 2,
                    spec: SquircleSpec::new(Rect::new(216.0, 260.0, 160.0, 48.0), 18.0, 0.65),
                    glyph: GlassGlyph::Pulse,
                    primary: "Focus 25:00".to_string(),
                    secondary: "Central Pill".to_string(),
                    hovered: false,
                    pressed: false,
                    active: true,
                    accent_dot: true,
                    docked: false,
                    divider_left: false,
                    reactive_focus: None,
                    chips: Vec::new(),
                },
            ],
            panel: Some(GlassPanelView {
                id: 1,
                spec: SquircleSpec::new(Rect::new(24.0, 24.0, 352.0, 220.0), 24.0, 0.7),
                title: "Central Pill".to_string(),
                subtitle: "Focus 25:00".to_string(),
                rtl: false,
                header_avatar: None,
                search_query: None,
                sparklines: Vec::new(),
                stats: vec![GlassStatBarView {
                    label: "CPU".to_string(),
                    value: "24%".to_string(),
                    fill_ratio: 0.24,
                }],
                rows: Vec::new(),
                tiles: Vec::new(),
                buttons: vec![GlassButtonView {
                    spec: SquircleSpec::new(Rect::new(40.0, 180.0, 152.0, 44.0), 14.0, 0.65),
                    label: "Pause".to_string(),
                    detail: "Timer".to_string(),
                    icon: crate::scene::GlassButtonIcon::Pause,
                    active: true,
                    hovered: false,
                    pressed: false,
                }],
                scrollbar: None,
            }),
        };

        let bgra = device
            .render_scene_offscreen_bgra(420, 330, 1.0, &scene, &palette)
            .expect("render interactive scene");
        assert_eq!(bgra.len(), 420 * 330 * 4);
        let alpha_at = |x: usize, y: usize| bgra[(y * 420 + x) * 4 + 3];
        assert!(alpha_at(200, 120) > 50, "panel interior should be painted");
        assert!(alpha_at(296, 284) > 50, "central pill interior should be painted");
        assert_eq!(alpha_at(0, 0), 0, "outside corners should stay transparent");
        device.trim_idle_resources();
    }

    #[test]
    fn start_logo_renders_fire_and_x_emblem() {
        let device = GlassDevice::new(false).expect("create GlassDevice");
        let palette = GlassPalette::default();
        let scene = GlassScene {
            visible: true,
            bar_shell: None,
            cards: vec![GlassCardView {
                id: 1,
                spec: SquircleSpec::new(Rect::new(20.0, 20.0, 46.0, 46.0), 20.0, 0.72),
                glyph: GlassGlyph::StartLogo,
                primary: String::new(),
                secondary: String::new(),
                hovered: false,
                pressed: false,
                active: false,
                accent_dot: false,
                docked: false,
                divider_left: false,
                reactive_focus: None,
                chips: Vec::new(),
            }],
            panel: None,
        };
        let bgra = device
            .render_scene_offscreen_bgra(86, 86, 1.0, &scene, &palette)
            .expect("render start logo scene");
        // Verify crisp azure-blue mini-door pixels exist inside the logo region (center 43, 43).
        let mut azure_pixels = 0usize;
        for y in 28..58 {
            for x in 28..58 {
                let i = (y * 86 + x) * 4;
                let (b, r, a) = (bgra[i], bgra[i + 2], bgra[i + 3]);
                if a > 180 && b > 160 && b > r.saturating_add(40) {
                    azure_pixels += 1;
                }
            }
        }
        assert!(
            azure_pixels > 15,
            "expected azure mini-door StartLogo pixels, found {azure_pixels}"
        );
        device.trim_idle_resources();
    }

    #[test]
    fn backdrop_pipeline_supports_host_backdrop() {
        let mode = probe_backdrop_mode(&GlassPalette::default()).expect("probe backdrop mode");
        assert!(
            mode.starts_with("HostBackdrop"),
            "expected HostBackdrop live blur pipeline, got: {mode}"
        );
    }

    #[test]
    fn explorer_drive_and_folder_tiles_render_cleanly() {
        let device = GlassDevice::new(false).expect("create GlassDevice");
        let palette = GlassPalette::default();
        let scene = GlassScene {
            visible: true,
            bar_shell: None,
            cards: Vec::new(),
            panel: Some(GlassPanelView {
                id: 2,
                spec: SquircleSpec::new(Rect::new(20.0, 20.0, 620.0, 320.0), 24.0, 0.72),
                title: "This PC".to_string(),
                subtitle: "1 drive".to_string(),
                rtl: false,
                header_avatar: None,
                search_query: None,
                sparklines: Vec::new(),
                stats: Vec::new(),
                rows: Vec::new(),
                tiles: vec![
                    GlassTileView {
                        spec: SquircleSpec::new(Rect::new(36.0, 88.0, 288.0, 84.0), 16.0, 0.70),
                        kind: GlassTileKind::DriveFixed,
                        title: "Windows (C:)".to_string(),
                        subtitle: "184.2 GB free of 476.9 GB".to_string(),
                        ext_badge: "C:".to_string(),
                        usage_ratio: Some(0.61),
                        icon: None,
                        hovered: true,
                        pressed: false,
                    },
                    GlassTileView {
                        spec: SquircleSpec::new(Rect::new(36.0, 188.0, 138.0, 96.0), 16.0, 0.70),
                        kind: GlassTileKind::Folder,
                        title: "Desktop".to_string(),
                        subtitle: "Folder".to_string(),
                        ext_badge: String::new(),
                        usage_ratio: None,
                        icon: None,
                        hovered: false,
                        pressed: false,
                    },
                    GlassTileView {
                        spec: SquircleSpec::new(Rect::new(186.0, 188.0, 138.0, 96.0), 16.0, 0.70),
                        kind: GlassTileKind::Image,
                        title: "photo.png".to_string(),
                        subtitle: "2.4 MB".to_string(),
                        ext_badge: "PNG".to_string(),
                        usage_ratio: None,
                        icon: None,
                        hovered: false,
                        pressed: false,
                    },
                ],
                buttons: Vec::new(),
                scrollbar: None,
            }),
        };
        let bgra = device
            .render_scene_offscreen_bgra(660, 360, 1.0, &scene, &palette)
            .expect("render explorer tiles");
        assert_eq!(bgra.len(), 660 * 360 * 4);
        let alpha_at = |x: usize, y: usize| bgra[(y * 660 + x) * 4 + 3];
        assert!(alpha_at(160, 130) > 80, "drive card should be visibly painted");
        assert!(alpha_at(105, 236) > 80, "folder tile should be visibly painted");
        device.trim_idle_resources();
    }

    #[test]
    fn all_apps_fire_a_emblem_renders_cleanly() {
        let device = GlassDevice::new(false).expect("create GlassDevice");
        let palette = GlassPalette::default();
        let scene = GlassScene {
            visible: true,
            bar_shell: None,
            cards: vec![GlassCardView {
                id: 3,
                spec: SquircleSpec::new(Rect::new(20.0, 20.0, 48.0, 48.0), 20.0, 0.72),
                glyph: GlassGlyph::AllAppsFire,
                primary: String::new(),
                secondary: String::new(),
                hovered: false,
                pressed: false,
                active: false,
                accent_dot: false,
                docked: false,
                divider_left: false,
                reactive_focus: None,
                chips: Vec::new(),
            }],
            panel: None,
        };
        let bgra = device
            .render_scene_offscreen_bgra(88, 88, 1.0, &scene, &palette)
            .expect("render Fire-with-A logo scene");
        let mut azure_pixels = 0usize;
        for y in 28..60 {
            for x in 28..60 {
                let i = (y * 88 + x) * 4;
                let (b, r, a) = (bgra[i], bgra[i + 2], bgra[i + 3]);
                if a > 160 && b > 140 && b > r.saturating_add(30) {
                    azure_pixels += 1;
                }
            }
        }
        assert!(
            azure_pixels > 6,
            "expected azure center dot on AllApps grid glyph, found {azure_pixels}"
        );
        device.trim_idle_resources();
    }
}
