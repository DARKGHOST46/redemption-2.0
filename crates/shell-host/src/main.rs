#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Thin portable host for Redemption 2.0.
//!
//! Launches directly with zero installer required:
//! - Default / `--replace`: replaces Explorer's taskbar with the Redemption 2.0 squircle bar (auto-restores on exit/panic).
//! - `--try`: safe side-by-side preview beside Explorer's taskbar.
//! - `--search` / `--taskmgr` / `--explorer` / `--weather`: opens the bar directly to that squircle panel.
//! - Quick Settings includes live checkmarks for **Run with Windows** (HKCU Run key) and **Replace Taskbar**.

mod assistant;
mod bot;
mod docx;

use assistant::{AssistantPaths, LocalAssistant};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use velvet_core::bus::{IsolatedState, MessageBus, ModuleId};
use velvet_core::color::{GlassPalette, ThemeMode};
use velvet_core::config::Config;
use velvet_core::models::{BarIslandKind, MediaSessionInfo, MediaSourceKind, SearchCategory};
use velvet_core::squircle::{Rect, SquircleSpec};
use velvet_explorer::ExplorerWorkspace;
use velvet_glass::{
    GlassBoxLayer, GlassButtonIcon, GlassButtonView, GlassCardView, GlassChipView, GlassGlyph,
    GlassListRowView, GlassPanelView, GlassScene, GlassScrollbarView, GlassSparklineView, GlassStatBarView,
    GlassTileKind, GlassTileView, render_squircle_shadow_rgba,
};
use velvet_motion::{MotionProfile, SquircleMorph};
#[cfg(not(windows))]
use velvet_platform::ShellCoexistence;
use velvet_platform::{MockPlatform, MonitorProvider, init_process_dpi};
use velvet_search::{SearchEntry, eval_math, fuzzy_score, rank_entries};
use velvet_taskmgr::{
    AlertJournal, DEFAULT_DEDUPE_COOLDOWN_SECS, ProcessIntelligenceTracker, ProcessSort, RingSeries,
    SafetyTier, analyze_startup_apps, build_process_groups, classify_process,
};
use velvet_ui_bar::{
    BarAction, BarController, BarLayoutEngine, BarScene, BarSnapshot, ButtonIcon, OpenPanel, PillState,
    TileKind, TraySubview,
};
use velvet_weather::{
    OfflineMockWeatherProvider, WeatherCache, WeatherProvider, WeatherReport, open_meteo_url,
    parse_open_meteo_json,
};

const HELP: &str = "\
Redemption [option] [arg]
  (no args) / --replace    Replace Windows taskbar with Redemption 3.0 squircle bar (auto-restores on exit/panic)
  --try [--duration secs]  Safe side-by-side mode beside Windows taskbar
  --search                 Launch with Search & Start panel open
  --apps                   Launch with All Apps (A-Z) drawer open
  --chat                   Launch with Qwen3 Live Chat window open
  --taskmgr                Launch with live Task Manager panel open (with RAM/CPU & path anomaly alerts)
  --explorer               Launch with File Explorer panel open
  --weather                Launch with Weather panel open
  --probe                  Inspect live Windows monitors, telemetry, DPAPI, and Direct2D/D3D11 backend
  --preview-glass [secs]   Show non-destructive DirectComposition squircle preview (Esc/click closes)
  --restore                Restore native Windows taskbar visibility & state
  --self-check             Verify all pure domain modules offline
  --ai-status              Check verified local Qwen3-1.7B GGUF & llama.cpp runtime status
  --export-previews <dir>  Render real Direct2D/DirectWrite UI preview RGBA dumps
  --version                Print version
  --help                   Show this help";

fn main() {
    init_process_dpi();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = args.first().map_or("--replace", String::as_str);

    match flag {
        "--version" => println!("Redemption {}", env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "/?" => println!("{HELP}"),
        "--restore" => {
            #[cfg(windows)]
            velvet_platform::restore_explorer_taskbar();
            #[cfg(not(windows))]
            {
                let mut platform = MockPlatform::single_1080p();
                let _ = platform.restore_native_shell();
            }
            println!("Redemption 3.0: Windows taskbar restore requested.");
        }
        "--self-check" => {
            if let Err(err) = self_check() {
                eprintln!("Redemption self-check FAILED: {err}");
                std::process::exit(1);
            }
        }
        "--ai-status" => {
            let paths = data_dir().map(|d| AssistantPaths::from_data_dir(&d));
            match paths {
                Some(p) => {
                    println!("Redemption AI: {}", p.summary());
                    println!("  model   : {}", p.model_path.display());
                    println!("  sha256  : {}", assistant::MODEL_EXPECTED_SHA256);
                    println!("  runtime : {}", p.runtime_exe.display());
                    println!("  manifest: {}", p.manifest_path.display());
                }
                None => println!("Redemption AI: LOCALAPPDATA unavailable (watcher still active)"),
            }
        }
        "--export-previews" => {
            let out_dir = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("docs/assets"));
            let w = args
                .get(2)
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(1280)
                .clamp(640, 3840);
            let h = args
                .get(3)
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(640)
                .clamp(480, 2160);
            if let Err(err) = export_previews(&out_dir, w, h) {
                eprintln!("Redemption export-previews FAILED: {err}");
                std::process::exit(1);
            }
        }
        "--probe" => {
            if let Err(err) = probe_live() {
                eprintln!("Redemption probe FAILED: {err}");
                std::process::exit(1);
            }
        }
        "--preview-glass" => {
            let secs = args
                .get(1)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(5)
                .clamp(1, 60);
            if let Err(err) = preview_glass(secs) {
                eprintln!("Redemption preview-glass FAILED: {err}");
                std::process::exit(1);
            }
        }
        "--try" | "--replace" | "--search" | "--apps" | "--chat" | "--taskmgr" | "--explorer"
        | "--weather" => {
            let replace_on_start = flag == "--replace";
            let initial_panel = match flag {
                "--search" => Some(OpenPanel::StartHub),
                "--apps" => Some(OpenPanel::AllApps),
                "--chat" => Some(OpenPanel::AiChat),
                "--taskmgr" => Some(OpenPanel::SystemMonitor),
                "--explorer" => Some(OpenPanel::ExplorerPanel),
                "--weather" => Some(OpenPanel::WeatherCard),
                _ => None,
            };
            let duration_secs = if args.get(1).map(String::as_str) == Some("--duration") {
                args.get(2)
                    .and_then(|s| s.parse::<u64>().ok())
                    .map(|s| s.clamp(1, 3600))
            } else {
                None
            };
            if let Err(err) = run_shell_mode(duration_secs, replace_on_start, initial_panel) {
                eprintln!("Redemption FAILED: {err}");
                std::process::exit(1);
            }
        }
        other => {
            eprintln!("unknown option: {other}\n{HELP}");
            std::process::exit(2);
        }
    }
}

fn data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Redemption"))
}

fn load_user_config() -> Config {
    let mut cfg = data_dir()
        .and_then(|dir| velvet_core::store::load_config(&dir.join("config.toml")).ok())
        .unwrap_or_default();
    if cfg.theme == ThemeMode::Light {
        cfg.theme = ThemeMode::Dark;
    }
    cfg
}

fn save_user_config(cfg: &Config) {
    if let Some(dir) = data_dir() {
        let _ = velvet_core::store::save_config(&dir.join("config.toml"), cfg);
    }
}

fn glyph_for_island(kind: BarIslandKind) -> GlassGlyph {
    match kind {
        BarIslandKind::Start => GlassGlyph::StartLogo,
        BarIslandKind::AiChat => GlassGlyph::QwenFire,
        BarIslandKind::AllApps => GlassGlyph::AllAppsFire,
        BarIslandKind::Apps => GlassGlyph::None,
        BarIslandKind::Pill => GlassGlyph::Pulse,
        BarIslandKind::Weather => GlassGlyph::Weather,
        BarIslandKind::SystemStats => GlassGlyph::None,
        BarIslandKind::HiddenTray => GlassGlyph::TrayChevron,
        BarIslandKind::Sound => GlassGlyph::Sound,
        BarIslandKind::QuickSettings => GlassGlyph::Sliders,
        BarIslandKind::Lang => GlassGlyph::None,
        BarIslandKind::Clock => GlassGlyph::Clock,
        BarIslandKind::MoState => GlassGlyph::MoStateActivity,
    }
}

fn glyph_for_media(media: Option<&MediaSessionInfo>) -> GlassGlyph {
    match media.map(|m| m.source_kind) {
        Some(MediaSourceKind::YouTube) => GlassGlyph::MoStateYouTube,
        Some(MediaSourceKind::Spotify) => GlassGlyph::MoStateSpotify,
        Some(MediaSourceKind::Music) => GlassGlyph::MoStateMusic,
        _ => GlassGlyph::MoStateActivity,
    }
}

fn to_glass_scene(scene: &BarScene, media: Option<&MediaSessionInfo>) -> GlassScene {
    let mut cards: Vec<GlassCardView> = scene
        .islands
        .iter()
        .enumerate()
        .map(|(idx, island)| {
            let is_orb_card = island.action == BarAction::ExpandFromOrb;
            let is_mostate = island.kind == BarIslandKind::MoState;
            let id = if is_orb_card {
                99
            } else if is_mostate {
                98
            } else {
                idx as u32 + 1
            };
            let glyph = if is_mostate {
                glyph_for_media(media)
            } else {
                glyph_for_island(island.kind)
            };
            GlassCardView {
                id,
                spec: island.spec,
                glyph,
                primary: island.primary_text.clone(),
                secondary: island.secondary_text.clone(),
                hovered: island.hovered,
                pressed: island.pressed,
                active: island.active,
                accent_dot: island.accent_dot,
                docked: island.docked,
                divider_left: island.divider_left,
                reactive_focus: None,
                chips: island
                    .chips
                    .iter()
                    .map(|c| GlassChipView {
                        rect: c.rect,
                        radius: c.radius,
                        label: c.label.clone(),
                        app_id: c.app_id.clone(),
                        icon: c.icon.clone(),
                        active: c.active,
                        hovered: c.hovered,
                    })
                    .collect(),
            }
        })
        .collect();

    if let Some((spec, mood)) = scene.companion {
        let glyph = match mood {
            velvet_core::models::CompanionMood::Happy => GlassGlyph::CompanionHappy,
            velvet_core::models::CompanionMood::Thinking => GlassGlyph::CompanionThinking,
            velvet_core::models::CompanionMood::Alert => GlassGlyph::CompanionAlert,
            velvet_core::models::CompanionMood::Blink => GlassGlyph::CompanionBlink,
            velvet_core::models::CompanionMood::Sleepy => GlassGlyph::CompanionSleepy,
            velvet_core::models::CompanionMood::Calm => GlassGlyph::CompanionCalm,
        };
        cards.push(GlassCardView {
            id: 97,
            spec,
            glyph,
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
        });
    }

    let panel = scene.panel.as_ref().map(|p| GlassPanelView {
        id: p.kind as u32 + 100,
        spec: p.spec,
        title: p.title.clone(),
        subtitle: p.subtitle.clone(),
        rtl: p.rtl,
        header_avatar: p.header_avatar.clone(),
        search_query: p.search_query.clone(),
        sparklines: p
            .sparklines
            .iter()
            .map(|s| GlassSparklineView {
                label: s.label.clone(),
                value: s.value.clone(),
                points: s.points.clone(),
            })
            .collect(),
        stats: p
            .stats
            .iter()
            .map(|s| GlassStatBarView {
                label: s.label.clone(),
                value: s.value.clone(),
                fill_ratio: s.fill_ratio,
            })
            .collect(),
        rows: p
            .rows
            .iter()
            .map(|r| GlassListRowView {
                spec: r.spec,
                title: r.title.clone(),
                badge: r.badge.clone(),
                selected: r.selected,
                hovered: r.hovered,
                danger: r.danger,
                alert_tier: r.alert_tier,
            })
            .collect(),
        tiles: p
            .tiles
            .iter()
            .map(|t| GlassTileView {
                spec: t.spec,
                kind: match t.kind {
                    TileKind::Folder => GlassTileKind::Folder,
                    TileKind::DriveFixed => GlassTileKind::DriveFixed,
                    TileKind::DriveRemovable => GlassTileKind::DriveRemovable,
                    TileKind::DriveNetwork => GlassTileKind::DriveNetwork,
                    TileKind::Image => GlassTileKind::Image,
                    TileKind::Video => GlassTileKind::Video,
                    TileKind::Audio => GlassTileKind::Audio,
                    TileKind::Archive => GlassTileKind::Archive,
                    TileKind::App => GlassTileKind::App,
                    TileKind::Document => GlassTileKind::Document,
                },
                title: t.title.clone(),
                subtitle: t.subtitle.clone(),
                ext_badge: t.ext_badge.clone(),
                usage_ratio: t.usage_ratio,
                icon: t.icon.clone(),
                hovered: t.hovered,
                pressed: t.pressed,
            })
            .collect(),
        buttons: p
            .buttons
            .iter()
            .map(|b| GlassButtonView {
                spec: b.spec,
                label: b.label.clone(),
                detail: b.detail.clone(),
                icon: match b.icon {
                    ButtonIcon::None => GlassButtonIcon::None,
                    ButtonIcon::Prev => GlassButtonIcon::Prev,
                    ButtonIcon::Play => GlassButtonIcon::Play,
                    ButtonIcon::Pause => GlassButtonIcon::Pause,
                    ButtonIcon::Next => GlassButtonIcon::Next,
                    ButtonIcon::SoundOn => GlassButtonIcon::SoundOn,
                    ButtonIcon::SoundOff => GlassButtonIcon::SoundOff,
                    ButtonIcon::Back => GlassButtonIcon::Back,
                    ButtonIcon::Up => GlassButtonIcon::Up,
                    ButtonIcon::Close => GlassButtonIcon::Close,
                    ButtonIcon::PagePrev => GlassButtonIcon::PagePrev,
                    ButtonIcon::PageNext => GlassButtonIcon::PageNext,
                    ButtonIcon::Drives => GlassButtonIcon::Drives,
                    ButtonIcon::Wifi => GlassButtonIcon::Wifi,
                    ButtonIcon::Bluetooth => GlassButtonIcon::Bluetooth,
                    ButtonIcon::Send => GlassButtonIcon::Send,
                    ButtonIcon::Spark => GlassButtonIcon::Spark,
                    ButtonIcon::Power => GlassButtonIcon::Power,
                    ButtonIcon::Restart => GlassButtonIcon::Restart,
                    ButtonIcon::Hibernate => GlassButtonIcon::Hibernate,
                },
                active: b.active,
                hovered: b.hovered,
                pressed: b.pressed,
            })
            .collect(),
        scrollbar: p.scrollbar.map(|s| GlassScrollbarView {
            track: s.track,
            thumb_ratio: s.thumb_ratio,
            offset_ratio: s.offset_ratio,
        }),
    });

    GlassScene {
        visible: scene.visible,
        bar_shell: scene.bar_shell,
        cards,
        panel,
    }
}

fn self_check() -> Result<(), String> {
    let cfg = Config::default();
    if !cfg.security.safe_try_mode || !cfg.security.require_signed_updates {
        return Err("insecure default configuration detected".to_string());
    }

    let platform = MockPlatform::single_1080p();
    let monitors = platform.monitors().map_err(|e| e.to_string())?;
    let monitor = monitors.first().ok_or("no monitor returned by platform")?;

    let islands = BarLayoutEngine::compute_islands(&cfg, monitor, &PillState::default());
    if islands.len() != 12 {
        return Err(format!("expected 12 bar islands, got {}", islands.len()));
    }

    let pill_spec = islands[4].1;
    let path_cmds = pill_spec.to_path();
    let shadow = render_squircle_shadow_rgba(
        SquircleSpec::new(Rect::new(0.0, 0.0, 48.0, 32.0), 14.0, 0.65),
        12.0,
        0.5,
    );

    let now = Instant::now();
    let mut morph = SquircleMorph::new(pill_spec, 8.0, now);
    let expanded = SquircleSpec::new(Rect::new(790.0, 620.0, 340.0, 360.0), 26.0, 0.72);
    let motion = MotionProfile::new(cfg.motion.style, cfg.motion.reduced_motion);
    morph.morph_to(now, expanded, 1.0, 20.0, motion.squircle_expand());
    let mid_frame = morph.frame_at(now + Duration::from_millis(80));
    if !mid_frame.spec.rect.w.is_finite() || mid_frame.spec.rect.w <= 0.0 {
        return Err("invalid squircle morph frame".to_string());
    }

    if classify_process("csrss.exe", 600, std::process::id()) != SafetyTier::ProtectedCritical {
        return Err("taskmgr critical process protection failed".to_string());
    }
    let mut cpu_ring = RingSeries::<8>::new();
    cpu_ring.push(24.5);
    cpu_ring.push(31.0);

    let score = fuzzy_score("task", "Task Manager").ok_or("fuzzy scorer missed expected match")?;
    let math = eval_math("(12 + 8) * 3").ok_or("inline math evaluator failed")?;

    let mut explorer = ExplorerWorkspace::new(r"C:\");
    let tab_id = explorer.open_tab(r"C:\Users");
    if explorer.tabs().len() != 2 || explorer.active_tab().map(|t| t.id) != Some(tab_id) {
        return Err("explorer workspace tab tracking failed".to_string());
    }

    let weather = OfflineMockWeatherProvider
        .fetch_current(
            &cfg.weather.city,
            cfg.weather.latitude,
            cfg.weather.longitude,
            1_700_000_000,
        )
        .map_err(|e| e.to_string())?;

    println!("Redemption {} self-check OK", env!("CARGO_PKG_VERSION"));
    println!(
        "  security : safe_try={}, signed_updates={}, net_opt_in={}",
        cfg.security.safe_try_mode, cfg.security.require_signed_updates, cfg.security.allow_network_checks
    );
    println!(
        "  squircle : {} path cmds, shadow {}x{}, morph mid w={:.1}",
        path_cmds.len(),
        shadow.width,
        shadow.height,
        mid_frame.spec.rect.w
    );
    println!(
        "  ui-bar   : {} islands inside {}x{}",
        islands.len(),
        monitor.work_area.w,
        monitor.work_area.h
    );
    println!("  search   : fuzzy('task')={score}, eval('(12+8)*3')={math}");
    println!("  taskmgr  : csrss protected, cpu_avg={:.1}%", cpu_ring.average());
    println!("  explorer : {} tabs active", explorer.tabs().len());
    println!(
        "  weather  : {} {:.1}C (offline-mock)",
        weather.city, weather.temp_c
    );
    Ok(())
}

#[cfg(windows)]
fn probe_live() -> Result<(), String> {
    use velvet_glass::win::{GlassDevice, probe_backdrop_mode};
    use velvet_platform::{
        FileOperationBridge, ProcessTelemetry, SecretStore, WindowController, WindowsPlatform,
        autostart_enabled, discover_all_installed_apps,
    };

    let platform = WindowsPlatform::new();
    let monitors = platform.monitors().map_err(|e| e.to_string())?;
    let windows = platform.list_windows().map_err(|e| e.to_string())?;
    let snap = platform.snapshot().map_err(|e| e.to_string())?;
    let procs = platform.processes().map_err(|e| e.to_string())?;
    let drives = platform.list_drives().map_err(|e| e.to_string())?;
    let apps = discover_all_installed_apps();
    let backdrop_mode = probe_backdrop_mode(&GlassPalette::default()).map_err(|e| e.to_string())?;

    let self_pid = std::process::id();
    let protected_count = procs
        .iter()
        .filter(|p| classify_process(&p.name, p.pid, self_pid) == SafetyTier::ProtectedCritical)
        .count();

    let payload = b"redemption-dpapi-probe";
    let sealed = platform.protect(payload).map_err(|e| e.to_string())?;
    let unsealed = platform.unprotect(&sealed).map_err(|e| e.to_string())?;
    let dpapi_ok = unsealed.as_slice() == payload;

    let device = GlassDevice::new(false).map_err(|e| e.to_string())?;
    let spec = SquircleSpec::new(Rect::new(20.0, 20.0, 180.0, 56.0), 18.0, 0.65);
    let layer = GlassBoxLayer::new(spec, GlassPalette::default());
    let t0 = Instant::now();
    let bgra = device
        .render_offscreen_bgra(220, 96, 1.0, &[layer])
        .map_err(|e| e.to_string())?;
    let render_ms = t0.elapsed().as_secs_f64() * 1000.0;
    device.trim_idle_resources();

    let used_gb = snap.memory_used_bytes as f64 / 1_073_741_824.0;
    let total_gb = snap.memory_total_bytes as f64 / 1_073_741_824.0;

    println!("Redemption {} live probe OK", env!("CARGO_PKG_VERSION"));
    println!("  monitors : {} detected", monitors.len());
    for m in &monitors {
        let fs = platform.is_fullscreen_active(&m.id).unwrap_or(false);
        println!(
            "    - {} {}x{} (work {}x{}, scale={:.2}x, primary={}, fullscreen={})",
            m.id, m.bounds.w, m.bounds.h, m.work_area.w, m.work_area.h, m.scale_factor, m.primary, fs
        );
    }
    println!("  windows  : {} visible taskbar-eligible windows", windows.len());
    println!("  apps     : {} installed apps discovered (A-Z)", apps.len());
    println!(
        "  drives   : {} detected ({})",
        drives.len(),
        drives
            .iter()
            .map(|d| format!("{}:", d.letter))
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!("  backdrop : {backdrop_mode}");
    println!("  autostart: {}", autostart_enabled());
    println!(
        "  memory   : {:.2} / {:.2} GiB ({:.1}%)",
        used_gb,
        total_gb,
        if total_gb > 0.0 {
            used_gb / total_gb * 100.0
        } else {
            0.0
        }
    );
    println!(
        "  procs    : {} running ({} critical protected)",
        procs.len(),
        protected_count
    );
    println!(
        "  dpapi    : {}",
        if dpapi_ok {
            "OK (roundtrip verified)"
        } else {
            "FAILED"
        }
    );
    println!(
        "  glass    : {:?}, offscreen squircle 220x96 rendered in {:.2} ms ({} bytes)",
        device.backend_kind(),
        render_ms,
        bgra.len()
    );
    if !dpapi_ok {
        return Err("DPAPI roundtrip mismatch".to_string());
    }
    Ok(())
}

#[cfg(not(windows))]
fn probe_live() -> Result<(), String> {
    Err("--probe requires Windows 11".to_string())
}

#[cfg(windows)]
fn preview_glass(seconds: u64) -> Result<(), String> {
    use velvet_glass::win::run_glass_preview;
    use velvet_platform::WindowsPlatform;

    let cfg = load_user_config();
    let platform = WindowsPlatform::new();
    let monitors = platform.monitors().map_err(|e| e.to_string())?;
    let monitor = monitors
        .iter()
        .find(|m| m.primary)
        .or_else(|| monitors.first())
        .ok_or("no active display found")?;
    let islands = BarLayoutEngine::compute_islands(&cfg, monitor, &PillState::default());
    println!(
        "Redemption 3.0: showing DirectComposition squircle preview on {} for {seconds}s (press Esc or click to close)...",
        monitor.id
    );
    run_glass_preview(&cfg, monitor, &islands, seconds * 1000).map_err(|e| e.to_string())
}

#[cfg(not(windows))]
fn preview_glass(_seconds: u64) -> Result<(), String> {
    Err("--preview-glass requires Windows 11".to_string())
}

#[cfg(windows)]
struct TaskWatcher {
    intel: ProcessIntelligenceTracker,
    journal: AlertJournal,
}

#[cfg(windows)]
struct ShellRuntime {
    platform: velvet_platform::WindowsPlatform,
    media: velvet_platform::MediaMonitor,
    bus: MessageBus<BarAction>,
    watcher: IsolatedState<TaskWatcher>,
    assistant: IsolatedState<LocalAssistant>,
    cpu_ring: RingSeries<30>,
    ram_ring: RingSeries<30>,
    search_entries: IsolatedState<Vec<SearchEntry>>,
    installed_apps: Vec<velvet_core::models::InstalledApp>,
    pending_apps_rx: Option<mpsc::Receiver<Vec<velvet_core::models::InstalledApp>>>,
    watcher_tick: u32,
    last_process_count: usize,
    last_top_processes: Vec<(velvet_core::models::ProcessSample, bool)>,
    last_top_process_alerts: Vec<(u8, String)>,
    last_startup_items: Vec<(String, String, u8, bool)>,
    last_startup_optional_count: usize,
    last_task_health_summary: String,
    last_wifi_networks: Vec<(String, String, bool)>,
    last_wifi_location_blocked: bool,
    last_bt_devices: Vec<(String, String, bool)>,
    last_hidden_tray_apps: Vec<velvet_ui_bar::HiddenTrayEntry>,
    pending_bt_scan_rx: Option<mpsc::Receiver<Vec<(String, String, bool)>>>,
    icon_cache: std::collections::HashMap<String, Option<std::sync::Arc<velvet_core::models::IconBitmap>>>,
    app_icon_cache:
        std::collections::HashMap<String, Option<std::sync::Arc<velvet_core::models::IconBitmap>>>,
    avatar_cache: Option<(String, std::sync::Arc<velvet_core::models::IconBitmap>)>,
    companion_tick: u32,
    last_explorer_dir: PathBuf,
    last_explorer_entries: Vec<velvet_core::models::FileEntry>,
    last_drives: Vec<velvet_core::models::DriveInfo>,
    quick_folders: Vec<velvet_core::models::FileEntry>,
    last_panel: Option<OpenPanel>,
    explorer: IsolatedState<ExplorerWorkspace>,
    weather_report: IsolatedState<WeatherReport>,
    status_message: Option<String>,
}

#[cfg(windows)]
impl ShellRuntime {
    fn new(cfg: &Config) -> Self {
        use velvet_platform::discover_all_installed_apps;

        let search_entries = vec![
            SearchEntry {
                id: "redemption:ai".to_string(),
                title: "Redemption Qwen3 AI".to_string(),
                subtitle: "Built-in · Local offline alert explainer".to_string(),
                category: SearchCategory::Action,
            },
            SearchEntry {
                id: "redemption:taskmgr".to_string(),
                title: "Redemption Task Manager".to_string(),
                subtitle: "Built-in · Alerts, hogs & live graphs".to_string(),
                category: SearchCategory::Action,
            },
            SearchEntry {
                id: "redemption:explorer".to_string(),
                title: "Redemption File Explorer".to_string(),
                subtitle: "Built-in · Safe IFileOperation browser".to_string(),
                category: SearchCategory::Action,
            },
            SearchEntry {
                id: "redemption:weather".to_string(),
                title: "Redemption Weather".to_string(),
                subtitle: "Built-in · Local cache & Open-Meteo".to_string(),
                category: SearchCategory::Action,
            },
            SearchEntry {
                id: "redemption:power:shutdown".to_string(),
                title: "Turn Off PC".to_string(),
                subtitle: "Power · Shut down Windows (with confirmation)".to_string(),
                category: SearchCategory::Action,
            },
            SearchEntry {
                id: "redemption:power:restart".to_string(),
                title: "Restart PC".to_string(),
                subtitle: "Power · Reboot Windows (with confirmation)".to_string(),
                category: SearchCategory::Action,
            },
            SearchEntry {
                id: "redemption:power:hibernate".to_string(),
                title: "Hibernate PC".to_string(),
                subtitle: "Power · Save RAM & power off (with confirmation)".to_string(),
                category: SearchCategory::Action,
            },
        ];

        // Index all installed Windows, Store & Desktop apps off the UI thread so launch is instant.
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("redemption-apps".to_string())
            .spawn(move || {
                let discovered = discover_all_installed_apps();
                let _ = tx.send(discovered);
            });

        let home = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\"));
        let quick_folders = ["Desktop", "Documents", "Downloads", "Pictures"]
            .into_iter()
            .filter_map(|name| {
                let path = home.join(name);
                path.is_dir().then(|| velvet_core::models::FileEntry {
                    path,
                    name: name.to_string(),
                    is_dir: true,
                    size_bytes: 0,
                    modified_unix: 0,
                    hidden: false,
                })
            })
            .collect();

        let cache_path = data_dir().map(|d| d.join("weather.json"));
        let weather_report = cache_path
            .as_deref()
            .and_then(|p| WeatherCache::load(p).ok().flatten())
            .unwrap_or_else(|| {
                OfflineMockWeatherProvider
                    .fetch_current(&cfg.weather.city, cfg.weather.latitude, cfg.weather.longitude, 0)
                    .expect("offline mock weather never fails")
            });

        let journal = match data_dir() {
            Some(dir) => AlertJournal::persistent(dir.join("alert-journal.jsonl")),
            None => AlertJournal::in_memory(velvet_taskmgr::DEFAULT_MAX_PENDING),
        };

        let assistant_paths = data_dir()
            .map(|d| AssistantPaths::from_data_dir(&d))
            .unwrap_or_else(|| AssistantPaths::from_data_dir(std::path::Path::new(".")));

        Self {
            platform: velvet_platform::WindowsPlatform::new(),
            media: velvet_platform::MediaMonitor::new(),
            bus: MessageBus::new(32),
            watcher: IsolatedState::new(
                ModuleId::TaskManager,
                TaskWatcher {
                    intel: ProcessIntelligenceTracker::new(),
                    journal,
                },
            ),
            assistant: IsolatedState::new(ModuleId::Assistant, LocalAssistant::new(assistant_paths)),
            cpu_ring: RingSeries::new(),
            ram_ring: RingSeries::new(),
            search_entries: IsolatedState::new(ModuleId::Launcher, search_entries),
            installed_apps: Vec::new(),
            pending_apps_rx: Some(rx),
            watcher_tick: 0,
            last_process_count: 0,
            last_top_processes: Vec::new(),
            last_top_process_alerts: Vec::new(),
            last_startup_items: Vec::new(),
            last_startup_optional_count: 0,
            last_task_health_summary: String::new(),
            last_wifi_networks: Vec::new(),
            last_wifi_location_blocked: false,
            last_bt_devices: Vec::new(),
            last_hidden_tray_apps: velvet_platform::list_hidden_tray_apps()
                .into_iter()
                .map(|a| (a.name, a.exe_key, a.target, a.detail, a.icon))
                .collect(),
            pending_bt_scan_rx: None,
            icon_cache: std::collections::HashMap::new(),
            app_icon_cache: std::collections::HashMap::new(),
            avatar_cache: None,
            companion_tick: 0,
            last_explorer_dir: PathBuf::from(velvet_explorer::THIS_PC_PATH),
            last_explorer_entries: Vec::new(),
            last_drives: Vec::new(),
            quick_folders,
            last_panel: None,
            explorer: IsolatedState::new(
                ModuleId::Explorer,
                ExplorerWorkspace::new(velvet_explorer::THIS_PC_PATH),
            ),
            weather_report: IsolatedState::new(ModuleId::Weather, weather_report),
            status_message: None,
        }
    }

    fn drain_discovered_apps(&mut self) -> bool {
        let Some(rx) = &self.pending_apps_rx else {
            return false;
        };
        match rx.try_recv() {
            Ok(apps) => {
                if let Some(entries) = self.search_entries.get_mut() {
                    entries.extend(apps.iter().map(|app| SearchEntry {
                        id: format!("app:{}", app.launch_target),
                        title: app.name.clone(),
                        subtitle: format!("{} App", app.source),
                        category: SearchCategory::App,
                    }));
                }
                self.installed_apps = apps;
                self.pending_apps_rx = None;
                true
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending_apps_rx = None;
                false
            }
            Err(mpsc::TryRecvError::Empty) => false,
        }
    }

    fn refresh_startup_apps(&mut self) {
        let raw = velvet_platform::list_user_startup_apps();
        let analyzed = analyze_startup_apps(&raw);
        let optional = analyzed
            .iter()
            .filter(|s| s.action_risk == velvet_taskmgr::ActionRisk::Safe)
            .count();
        self.last_startup_optional_count = optional;
        self.last_startup_items = analyzed
            .into_iter()
            .map(|s| {
                let protected = s.action_risk == velvet_taskmgr::ActionRisk::Protected;
                let alert_tier = match s.action_risk {
                    velvet_taskmgr::ActionRisk::Safe => 2,
                    velvet_taskmgr::ActionRisk::Protected => 1,
                    velvet_taskmgr::ActionRisk::Caution => 0,
                };
                (s.app.name, s.recommendation, alert_tier, protected)
            })
            .collect();
    }

    fn refresh_weather_online(&mut self, cfg: &Config) {
        let (lat, lon, city) = if cfg.weather.city.trim().is_empty()
            && cfg.weather.latitude == 0.0
            && cfg.weather.longitude == 0.0
        {
            (51.5074, -0.1278, "London (default)")
        } else {
            (
                cfg.weather.latitude,
                cfg.weather.longitude,
                cfg.weather.city.as_str(),
            )
        };
        let url = open_meteo_url(lat, lon);
        let now_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        match velvet_platform::https_get(&url, 128 * 1024)
            .map_err(|e| e.to_string())
            .and_then(|bytes| parse_open_meteo_json(city, &bytes, now_unix).map_err(|e| e.to_string()))
        {
            Ok(report) => {
                if let Some(dir) = data_dir() {
                    let _ = WeatherCache::save(&dir.join("weather.json"), &report);
                }
                if let Some(slot) = self.weather_report.get_mut() {
                    *slot = report;
                }
                self.status_message = Some("Weather refreshed".to_string());
            }
            Err(err) => {
                self.status_message = Some(format!("Offline: {}", err.chars().take(16).collect::<String>()));
            }
        }
    }

    fn snapshot(
        &mut self,
        controller: &BarController,
        cfg: &Config,
        monitor_id: &str,
        force_processes: bool,
        force_explorer: bool,
    ) -> BarSnapshot {
        use velvet_platform::{
            FileOperationBridge, ProcessTelemetry, WindowController, autostart_enabled,
            explorer_taskbar_hidden, local_clock_strings,
        };

        self.drain_discovered_apps();
        if let Some(rx) = &self.pending_bt_scan_rx {
            match rx.try_recv() {
                Ok(devs) => {
                    self.last_bt_devices = devs;
                    self.pending_bt_scan_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending_bt_scan_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut pending_auto_exec = None;
        if let Some(ai) = self.assistant.get_mut() {
            if let Some(msg) = ai.poll_reply() {
                self.status_message = Some(msg);
            }
            pending_auto_exec = ai.auto_execute_action.take();
        }
        if let Some(prop) = pending_auto_exec {
            // Re-queue onto main loop via pending_auto_exec or handle directly when controller/cfg available.
            if let Some(ai) = self.assistant.get_mut() {
                ai.auto_execute_action = Some(prop);
            }
        }
        let active_panel = controller.active_panel;
        let panel_opened = active_panel != self.last_panel;
        let taskmgr_open = active_panel == Some(OpenPanel::SystemMonitor);
        let explorer_open = active_panel == Some(OpenPanel::ExplorerPanel);
        let search_open = active_panel == Some(OpenPanel::StartHub);

        let (clock_time, clock_date) = local_clock_strings();
        let mut system = self.platform.snapshot().unwrap_or_default();
        let ram_pct = if system.memory_total_bytes > 0 {
            (system.memory_used_bytes as f64 / system.memory_total_bytes as f64 * 100.0).clamp(0.0, 100.0)
                as f32
        } else {
            0.0
        };
        self.cpu_ring.push(system.cpu_total_percent);
        self.ram_ring.push(ram_pct);
        system.cpu_total_percent = if taskmgr_open {
            (system.cpu_total_percent * 10.0).round() / 10.0
        } else {
            system.cpu_total_percent.round()
        };

        if taskmgr_open && (panel_opened || force_processes) {
            self.refresh_startup_apps();
        }
        // Continuous autonomous Rust watcher: polls every 1s when Intelligence Center is open,
        // and every 10s in the background so anomalies still hit the bounded persistent alert journal.
        let bg_watch_due = self.watcher_tick == 0 || self.watcher_tick.is_multiple_of(10);
        self.watcher_tick = self.watcher_tick.wrapping_add(1);
        if taskmgr_open || force_processes || bg_watch_due {
            let procs = self.platform.processes().unwrap_or_default();
            let sort = match controller.task_sort_mode {
                1 => ProcessSort::MemoryDesc,
                _ => ProcessSort::CpuDesc,
            };
            let self_pid = std::process::id();
            let groups = build_process_groups(&procs, "", sort, self_pid);
            let now_unix = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64);
            if let Some(watcher) = self.watcher.get_mut() {
                let (insights, mut summary) =
                    watcher
                        .intel
                        .analyze(&groups, system.memory_total_bytes, system.cpu_total_percent);
                let mut scored = Vec::with_capacity(groups.len());
                for (g, insight) in groups.into_iter().zip(insights) {
                    if insight.alert_tier >= 2 {
                        let _ = watcher.journal.record_deduped(
                            now_unix,
                            insight.alert_tier,
                            g.name.clone(),
                            insight.badge_tag.clone(),
                            insight.reason.clone(),
                            DEFAULT_DEDUPE_COOLDOWN_SECS,
                        );
                    }
                    if let Some(mut first) = g.instances.into_iter().next() {
                        first.cpu_percent = g.total_cpu_percent;
                        first.memory_bytes = g.total_memory_bytes;
                        let protected = g.safety == SafetyTier::ProtectedCritical;
                        scored.push((first, protected, insight));
                    }
                }
                match controller.task_sort_mode {
                    1 => scored.sort_by_key(|a| std::cmp::Reverse(a.0.memory_bytes)),
                    2 => scored.sort_by(|a, b| {
                        b.2.alert_tier
                            .cmp(&a.2.alert_tier)
                            .then_with(|| b.2.impact_score.cmp(&a.2.impact_score))
                            .then_with(|| b.0.memory_bytes.cmp(&a.0.memory_bytes))
                    }),
                    _ => scored.sort_by(|a, b| {
                        b.2.impact_score
                            .cmp(&a.2.impact_score)
                            .then_with(|| b.0.memory_bytes.cmp(&a.0.memory_bytes))
                            .then_with(|| b.0.cpu_percent.total_cmp(&a.0.cpu_percent))
                    }),
                }
                let mut top_processes = Vec::new();
                let mut top_alerts = Vec::new();
                for (proc_sample, protected, insight) in scored.into_iter().take(40) {
                    top_processes.push((proc_sample, protected));
                    top_alerts.push((insight.alert_tier, insight.badge_tag));
                }
                let pending_count = watcher.journal.pending_len();
                if pending_count > 0 && summary.starts_with("Healthy") {
                    summary = format!("{summary} · {pending_count} logged");
                }
                self.last_task_health_summary = summary;
                self.last_process_count = procs.len();
                self.last_top_processes = top_processes;
                self.last_top_process_alerts = top_alerts;
            }
        }

        let current_dir = self
            .explorer
            .get()
            .and_then(|e| e.active_tab())
            .map(|t| t.history.current().to_path_buf())
            .unwrap_or_else(|| PathBuf::from(velvet_explorer::THIS_PC_PATH));
        if explorer_open && (force_explorer || panel_opened || current_dir != self.last_explorer_dir) {
            if velvet_explorer::is_this_pc(&current_dir) {
                self.last_drives = self.platform.list_drives().unwrap_or_default();
                self.last_explorer_entries.clear();
            } else {
                self.last_explorer_entries = self.platform.list_dir(&current_dir).unwrap_or_default();
            }
            self.last_explorer_dir = current_dir.clone();
        }
        let explorer_can_back = self
            .explorer
            .get()
            .and_then(|e| e.active_tab())
            .is_some_and(|t| t.history.can_back());

        let (cpu_history, ram_history) = if taskmgr_open {
            (self.cpu_ring.normalized(100.0), self.ram_ring.normalized(100.0))
        } else {
            (Vec::new(), Vec::new())
        };
        let search_results = if search_open {
            self.search_entries
                .get()
                .map(|entries| rank_entries(&controller.search_query, entries, 20))
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        let unit = if cfg.weather.use_fahrenheit { "F" } else { "C" };
        let (weather_badge, weather_city, weather_detail, weather_source_url) =
            if let Some(report) = self.weather_report.get() {
                (
                    format!("{:.0}°{unit}", report.display_temp(cfg.weather.use_fahrenheit)),
                    report.city.clone(),
                    format!(
                        "{} · Humidity {}% · Wind {:.0} km/h",
                        report.condition.label(),
                        report.humidity_percent,
                        report.wind_kph
                    ),
                    report.safe_browser_url().map(str::to_string),
                )
            } else {
                (
                    "--".to_string(),
                    "Weather".to_string(),
                    "Unavailable".to_string(),
                    None,
                )
            };

        self.last_panel = active_panel;

        let windows = self.platform.list_windows().unwrap_or_default();
        let mut window_icons = Vec::new();
        for w in windows.iter().take(8) {
            let key = w.exe_path.clone().unwrap_or_else(|| w.app_id.clone());
            let icon_opt = self
                .icon_cache
                .entry(key)
                .or_insert_with(|| {
                    velvet_platform::extract_window_icon(w.id, w.exe_path.as_deref()).map(std::sync::Arc::new)
                })
                .clone();
            if let Some(bmp) = icon_opt {
                window_icons.push((w.id, bmp));
            }
        }
        let has_open_app = windows.iter().any(|w| !w.minimized && w.monitor_id == monitor_id);
        let foreground_window_id = velvet_platform::foreground_window_id();
        let mut media = self.media.current();
        if let Some(ref mut m) = media {
            let titles: Vec<String> = windows.iter().map(|w| w.title.clone()).collect();
            velvet_platform::upgrade_browser_youtube(m, &titles);
        }

        let mut app_icons = Vec::new();
        if active_panel == Some(OpenPanel::AllApps) {
            let q = controller.apps_filter.trim().to_ascii_lowercase();
            let mut filtered: Vec<&velvet_core::models::InstalledApp> = self
                .installed_apps
                .iter()
                .filter(|a| q.is_empty() || a.name.to_ascii_lowercase().contains(&q))
                .collect();
            filtered.sort_by(|a, b| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
                    .then_with(|| a.name.cmp(&b.name))
            });
            let max_scroll = filtered.len().div_ceil(4).saturating_sub(3);
            let scroll_row = controller.apps_scroll_row.min(max_scroll);
            for app in filtered.into_iter().skip(scroll_row * 4).take(12) {
                let icon_opt = self
                    .app_icon_cache
                    .entry(app.launch_target.clone())
                    .or_insert_with(|| {
                        velvet_platform::extract_shell_app_icon(&app.launch_target).map(std::sync::Arc::new)
                    })
                    .clone();
                if let Some(bmp) = icon_opt {
                    app_icons.push((app.launch_target.clone(), bmp));
                }
            }
        }

        let user_avatar = cfg.profile.avatar_path.as_deref().and_then(|p| {
            if let Some((cached_path, bmp)) = &self.avatar_cache
                && cached_path == p
            {
                return Some(bmp.clone());
            }
            let bmp = std::sync::Arc::new(velvet_platform::load_avatar_bitmap(std::path::Path::new(p))?);
            self.avatar_cache = Some((p.to_string(), bmp.clone()));
            Some(bmp)
        });
        let user_name = if !cfg.profile.name.trim().is_empty() {
            cfg.profile.name.trim().to_string()
        } else {
            velvet_platform::default_user_name()
        };
        let companion_blink = self.companion_tick.is_multiple_of(7);
        self.companion_tick = self.companion_tick.wrapping_add(1);

        BarSnapshot {
            windows,
            window_icons,
            installed_apps: self.installed_apps.clone(),
            app_icons,
            system,
            process_count: self.last_process_count,
            top_processes: self.last_top_processes.clone(),
            top_process_alerts: self.last_top_process_alerts.clone(),
            startup_items: self.last_startup_items.clone(),
            startup_optional_count: self.last_startup_optional_count,
            ai_ready: self.assistant.get().is_some_and(LocalAssistant::is_ready),
            ai_busy: self.assistant.get().is_some_and(|ai| ai.busy),
            ai_status: self
                .assistant
                .get()
                .and_then(|ai| ai.last_explanation.clone())
                .unwrap_or_default(),
            ai_chat_messages: self
                .assistant
                .get()
                .map(|ai| {
                    ai.chat_history
                        .iter()
                        .map(|t| (t.is_user, t.text.clone()))
                        .collect()
                })
                .unwrap_or_default(),
            ai_pending_action: self
                .assistant
                .get()
                .and_then(|ai| ai.pending_action.as_ref().map(|p| p.summary.clone())),
            wifi_networks: self.last_wifi_networks.clone(),
            wifi_location_blocked: self.last_wifi_location_blocked,
            bt_devices: self.last_bt_devices.clone(),
            hidden_tray_apps: self.last_hidden_tray_apps.clone(),
            task_health_summary: self.last_task_health_summary.clone(),
            cpu_history,
            ram_history,
            search_results,
            explorer_path: current_dir.display().to_string(),
            explorer_entries: self.last_explorer_entries.clone(),
            explorer_can_back,
            drives: self.last_drives.clone(),
            quick_folders: self.quick_folders.clone(),
            weather_badge,
            weather_city,
            weather_detail,
            weather_source_url,
            autostart_enabled: autostart_enabled(),
            taskbar_replaced: explorer_taskbar_hidden(),
            hibernate_supported: velvet_platform::is_hibernate_supported(),
            user_name,
            user_avatar,
            companion_blink,
            has_open_app,
            foreground_window_id,
            media,
            clock_time,
            clock_date,
            fullscreen: self.platform.is_fullscreen_active(monitor_id).unwrap_or(false),
            status_message: self.status_message.clone(),
        }
    }
}

#[cfg(windows)]
fn route_target(action: &BarAction) -> ModuleId {
    match action {
        BarAction::LaunchSearchItem(_)
        | BarAction::LaunchInstalledApp(_)
        | BarAction::AppsPrevPage
        | BarAction::AppsNextPage
        | BarAction::ClearAppsFilter => ModuleId::Launcher,
        BarAction::TerminateProcess(_)
        | BarAction::CycleTaskSort
        | BarAction::ToggleTaskMgrView
        | BarAction::DisableStartupApp(_)
        | BarAction::OptimizeSystemSafe => ModuleId::TaskManager,
        BarAction::ExplainLatestAlert
        | BarAction::SendAiChat
        | BarAction::ClearAiChat
        | BarAction::UnloadAi
        | BarAction::ApproveBotAction
        | BarAction::CancelBotAction => ModuleId::Assistant,
        BarAction::OpenExplorerEntry(_)
        | BarAction::ExplorerBack
        | BarAction::ExplorerUp
        | BarAction::ExplorerHome
        | BarAction::ExplorerThisPc
        | BarAction::ExplorerPrevPage
        | BarAction::ExplorerNextPage => ModuleId::Explorer,
        BarAction::RefreshWeatherOnline | BarAction::OpenWeatherBrowser => ModuleId::Weather,
        BarAction::ActivateWindow(_)
        | BarAction::MinimizeWindow(_)
        | BarAction::ToggleAutostart
        | BarAction::ToggleReplaceTaskbar
        | BarAction::OpenTraySubview(_)
        | BarAction::ConnectWifi(_)
        | BarAction::MediaPlayPause
        | BarAction::MediaNext
        | BarAction::MediaPrev
        | BarAction::ConfirmPowerAction(_)
        | BarAction::OpenSystemSetting(_) => ModuleId::Platform,
        BarAction::TogglePanel(_)
        | BarAction::CycleBarLayout
        | BarAction::ToggleTheme
        | BarAction::CycleLocale
        | BarAction::ToggleAutoHide
        | BarAction::ToggleMoState
        | BarAction::ToggleMoStateSound
        | BarAction::ToggleSystemMute
        | BarAction::VolumeDown
        | BarAction::VolumeUp
        | BarAction::ExpandFromOrb
        | BarAction::CollapseToOrb
        | BarAction::RequestPowerAction(_)
        | BarAction::CancelPowerAction
        | BarAction::SetShutdownTimer(_)
        | BarAction::AdjustCustomShutdown(_)
        | BarAction::StartCustomShutdownTimer
        | BarAction::CancelShutdownTimer
        | BarAction::ToggleCompanion
        | BarAction::PickProfileAvatar
        | BarAction::ClearProfileAvatar
        | BarAction::SaveProfileName
        | BarAction::StartFocusTimer(_)
        | BarAction::TogglePauseTimer
        | BarAction::ClearFocusTimer
        | BarAction::ScrollPanelTo(_)
        | BarAction::DismissPanels
        | BarAction::Noop
        | BarAction::ExitTryMode => ModuleId::Host,
    }
}

#[cfg(windows)]
fn run_shell_mode(
    duration_secs: Option<u64>,
    replace_on_start: bool,
    initial_panel: Option<OpenPanel>,
) -> Result<(), String> {
    use velvet_glass::win::run_interactive_overlay;
    use velvet_glass::{OverlayCommand, OverlayEvent};
    use velvet_platform::{
        ProcessTelemetry, WindowController, explorer_taskbar_hidden, hide_explorer_taskbar, open_https_url,
        open_path, restore_explorer_taskbar, set_autostart,
    };

    let Some(_single_instance) = velvet_platform::acquire_single_instance() else {
        return Ok(());
    };

    // Always restore Explorer's taskbar if a panic occurs while hidden.
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_explorer_taskbar();
        prev_hook(info);
    }));

    struct TaskbarGuard;
    impl Drop for TaskbarGuard {
        fn drop(&mut self) {
            restore_explorer_taskbar();
        }
    }
    let _guard = TaskbarGuard;

    let mut taskbar_replaced = replace_on_start;
    if taskbar_replaced {
        hide_explorer_taskbar();
    }

    let mut cfg = load_user_config();
    let mut rt = ShellRuntime::new(&cfg);
    let monitors = rt.platform.monitors().map_err(|e| e.to_string())?;
    let monitor = monitors
        .iter()
        .find(|m| m.primary)
        .or_else(|| monitors.first())
        .ok_or("no active display found")?
        .clone();

    let effective_monitor = |replaced: bool| {
        let mut m = monitor.clone();
        if replaced {
            m.work_area = m.bounds;
        }
        m
    };

    let mut controller = BarController::new();
    if let Some(p) = initial_panel {
        controller.active_panel = Some(p);
    }
    let mut snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
    controller.sync_window_activity(&snapshot);
    if let Some(first) = snapshot.windows.first() {
        controller.active_window_id = Some(first.id);
    }
    let mut bar_scene = controller.build_scene(&cfg, &effective_monitor(taskbar_replaced), &snapshot);

    let palette = GlassPalette::from_theme(cfg.theme, GlassPalette::default_accent());
    let motion = MotionProfile::new(cfg.motion.style, cfg.motion.reduced_motion);
    let initial_scene = to_glass_scene(&bar_scene, snapshot.media.as_ref());

    println!(
        "Redemption {}: live portable squircle shell active on {} (Quick Settings -> Exit Redemption closes & restores taskbar).",
        env!("CARGO_PKG_VERSION"),
        monitor.id
    );

    let auto_close_ms = duration_secs.map(|s| s * 1000);
    let res = run_interactive_overlay(&monitor, initial_scene, palette, motion, auto_close_ms, |event| {
        let mut changed = false;
        let mut pending_action = None;
        match event {
            OverlayEvent::PointerMove(pt) => {
                changed = controller.on_pointer_move(&bar_scene, pt);
            }
            OverlayEvent::PointerLeave => {
                changed = controller.on_pointer_leave();
            }
            OverlayEvent::LeftDown(pt) => {
                changed = controller.on_press(&bar_scene, pt);
            }
            OverlayEvent::LeftUp(pt) | OverlayEvent::RightUp(pt) => {
                let right_click = matches!(event, OverlayEvent::RightUp(_));
                pending_action = controller.on_release(&bar_scene, pt, right_click);
                if pending_action.is_none() {
                    changed = true;
                }
            }
            OverlayEvent::Char(ch) => {
                if controller.on_char(ch) {
                    if controller.active_panel == Some(OpenPanel::StartHub) {
                        rt.drain_discovered_apps();
                        snapshot.search_results = rt
                            .search_entries
                            .get()
                            .map(|entries| rank_entries(&controller.search_query, entries, 20))
                            .unwrap_or_default();
                    } else if controller.active_panel == Some(OpenPanel::AllApps) {
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                    }
                    changed = true;
                }
            }
            OverlayEvent::Backspace => {
                if controller.on_backspace() {
                    if controller.active_panel == Some(OpenPanel::StartHub) {
                        rt.drain_discovered_apps();
                        snapshot.search_results = rt
                            .search_entries
                            .get()
                            .map(|entries| rank_entries(&controller.search_query, entries, 20))
                            .unwrap_or_default();
                    } else if controller.active_panel == Some(OpenPanel::AllApps) {
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                    }
                    changed = true;
                }
            }
            OverlayEvent::ArrowUp | OverlayEvent::ArrowDown => {
                let down = matches!(event, OverlayEvent::ArrowDown);
                if controller.active_panel == Some(OpenPanel::StartHub) {
                    changed = controller.on_arrow(down, snapshot.search_results.len());
                } else if controller.on_scroll(if down { -1 } else { 1 }, &snapshot) {
                    if controller.active_panel == Some(OpenPanel::AllApps) {
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                    }
                    changed = true;
                }
            }
            OverlayEvent::MouseWheel(steps) => {
                if controller.on_scroll(steps, &snapshot) {
                    if controller.active_panel == Some(OpenPanel::AllApps) {
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                    }
                    changed = true;
                }
            }
            OverlayEvent::Enter => {
                if controller.active_panel == Some(OpenPanel::AiChat) {
                    if !controller.chat_input.trim().is_empty() {
                        pending_action = Some(BarAction::SendAiChat);
                    }
                } else if controller.active_panel == Some(OpenPanel::QuickSettings)
                    && controller.tray_subview == TraySubview::Profile
                {
                    if !controller.profile_name_input.trim().is_empty() {
                        pending_action = Some(BarAction::SaveProfileName);
                    }
                } else if controller.active_panel == Some(OpenPanel::AllApps) {
                    let q = controller.apps_filter.trim().to_ascii_lowercase();
                    if let Some(app) = snapshot
                        .installed_apps
                        .iter()
                        .find(|a| q.is_empty() || a.name.to_ascii_lowercase().contains(&q))
                    {
                        pending_action = Some(BarAction::LaunchInstalledApp(app.launch_target.clone()));
                    }
                } else if controller.wants_keyboard()
                    && let Some(item) = snapshot.search_results.get(controller.search_selected)
                {
                    pending_action = Some(BarAction::LaunchSearchItem(item.id.clone()));
                }
            }
            OverlayEvent::KeyEscape => {
                changed = controller.on_escape();
            }
            OverlayEvent::Tick1s => {
                if taskbar_replaced {
                    velvet_platform::ensure_explorer_taskbar_hidden();
                }
                let was_collapsed = controller.is_collapsed_to_orb(&cfg, &snapshot);
                let timer_changed = controller.on_tick_1s();
                let shutdown_fired = controller.tick_shutdown_timer();
                if shutdown_fired {
                    if velvet_platform::execute_power_action(velvet_core::models::PowerAction::Shutdown)
                        .is_ok()
                    {
                        return Some(OverlayCommand::Quit);
                    }
                    rt.status_message = Some("Shutdown timer failed".to_string());
                }
                let next_snap = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                let auto_prop = rt
                    .assistant
                    .get_mut()
                    .and_then(|ai| ai.auto_execute_action.take());
                let auto_ran = if let Some(prop) = auto_prop {
                    let result_msg =
                        execute_approved_bot_action(prop.action, &mut rt, &mut controller, &mut cfg);
                    if let Some(ai) = rt.assistant.get_mut() {
                        ai.chat_history.push(assistant::ChatTurn {
                            is_user: false,
                            text: result_msg.clone(),
                        });
                    }
                    if cfg.mostate.sound && !cfg.motion.reduced_motion {
                        velvet_platform::play_ping_sound();
                    }
                    rt.status_message = Some(result_msg);
                    true
                } else {
                    false
                };
                controller.sync_window_activity(&next_snap);
                let now_collapsed = controller.is_collapsed_to_orb(&cfg, &next_snap);
                if next_snap != snapshot || timer_changed || now_collapsed != was_collapsed || auto_ran {
                    snapshot = if auto_ran {
                        rt.snapshot(&controller, &cfg, &monitor.id, false, true)
                    } else {
                        next_snap
                    };
                    changed = true;
                }
            }
        }

        if let Some(raw_act) = pending_action {
            let target_module = route_target(&raw_act);
            if rt.bus.send(ModuleId::Taskbar, target_module, raw_act).is_err() {
                rt.status_message = Some("Subsystem busy or isolated".to_string());
                changed = true;
            }
            for envelope in rt.bus.drain(target_module) {
                let act = envelope.payload;
                match act {
                    BarAction::ExitTryMode => return Some(OverlayCommand::Quit),
                    BarAction::ActivateWindow(id) => {
                        let _ = rt.platform.activate(id);
                        controller.active_window_id = Some(id);
                        controller.active_panel = None;
                        controller.orb_expanded = false;
                        changed = true;
                    }
                    BarAction::MinimizeWindow(id) => {
                        let _ = rt.platform.minimize(id);
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::LaunchSearchItem(id) => {
                        if id == "redemption:ai" {
                            controller.active_panel = Some(OpenPanel::AiChat);
                        } else if id == "redemption:taskmgr" {
                            controller.active_panel = Some(OpenPanel::SystemMonitor);
                        } else if id == "redemption:explorer" {
                            controller.active_panel = Some(OpenPanel::ExplorerPanel);
                        } else if id == "redemption:weather" {
                            controller.active_panel = Some(OpenPanel::WeatherCard);
                        } else if id == "redemption:power:shutdown" {
                            let _ = controller.apply_local_action(
                                &mut cfg,
                                &BarAction::RequestPowerAction(velvet_core::models::PowerAction::Shutdown),
                            );
                        } else if id == "redemption:power:restart" {
                            let _ = controller.apply_local_action(
                                &mut cfg,
                                &BarAction::RequestPowerAction(velvet_core::models::PowerAction::Restart),
                            );
                        } else if id == "redemption:power:hibernate" {
                            let _ = controller.apply_local_action(
                                &mut cfg,
                                &BarAction::RequestPowerAction(velvet_core::models::PowerAction::Hibernate),
                            );
                        } else if let Some(target) = id.strip_prefix("app:") {
                            match velvet_platform::launch_installed_app(target) {
                                Ok(()) => {
                                    if cfg.mostate.sound && !cfg.motion.reduced_motion {
                                        velvet_platform::play_zing_sound();
                                    }
                                    controller.active_panel = None;
                                    controller.orb_expanded = false;
                                    controller.search_query.clear();
                                }
                                Err(err) => rt.status_message = Some(format!("Launch failed: {err}")),
                            }
                        } else if let Some(path_str) = id.strip_prefix("path:") {
                            let _ = open_path(std::path::Path::new(path_str));
                            controller.active_panel = None;
                            controller.orb_expanded = false;
                            controller.search_query.clear();
                        } else if let Some(val) = id.strip_prefix("calc:") {
                            rt.status_message = Some(format!("= {val}"));
                            controller.active_panel = None;
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::LaunchInstalledApp(target) => {
                        match velvet_platform::launch_installed_app(&target) {
                            Ok(()) => {
                                if cfg.mostate.sound && !cfg.motion.reduced_motion {
                                    velvet_platform::play_zing_sound();
                                }
                                rt.status_message = Some("Launched app".to_string());
                                controller.active_panel = None;
                                controller.orb_expanded = false;
                            }
                            Err(err) => rt.status_message = Some(format!("Launch failed: {err}")),
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::AppsPrevPage => {
                        controller.apps_scroll_row = controller.apps_scroll_row.saturating_sub(3);
                        if cfg.mostate.sound && !cfg.motion.reduced_motion {
                            velvet_platform::play_zing_sound();
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::AppsNextPage => {
                        let q = controller.apps_filter.trim().to_ascii_lowercase();
                        let count = rt
                            .installed_apps
                            .iter()
                            .filter(|a| q.is_empty() || a.name.to_ascii_lowercase().contains(&q))
                            .count();
                        let max_scroll = count.div_ceil(4).saturating_sub(3);
                        controller.apps_scroll_row = (controller.apps_scroll_row + 3).min(max_scroll);
                        if cfg.mostate.sound && !cfg.motion.reduced_motion {
                            velvet_platform::play_zing_sound();
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::ClearAppsFilter => {
                        let _ = controller.apply_local_action(&mut cfg, &BarAction::ClearAppsFilter);
                        if cfg.mostate.sound && !cfg.motion.reduced_motion {
                            velvet_platform::play_zing_sound();
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::TerminateProcess(pid) => {
                        if let Err(err) = rt.platform.terminate(pid) {
                            rt.status_message = Some(format!("Blocked: {err}"));
                        } else {
                            rt.status_message = Some(format!("Ended PID {pid}"));
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, true, false);
                        changed = true;
                    }
                    BarAction::DisableStartupApp(name) => {
                        match velvet_platform::disable_user_startup_app(&name) {
                            Ok(()) => {
                                rt.status_message = Some(format!("Disabled startup: {name}"));
                                rt.last_task_health_summary = format!("Startup disabled: {name} (backed up)");
                            }
                            Err(err) => {
                                rt.status_message = Some(format!("Blocked: {err}"));
                            }
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, true, false);
                        changed = true;
                    }
                    BarAction::OptimizeSystemSafe => {
                        let (removed, freed_bytes) = velvet_platform::optimize_safe_temp();
                        let freed_mb = freed_bytes as f64 / 1_048_576.0;
                        let summary = if removed > 0 {
                            format!("Optimized: {removed} temp file(s), {freed_mb:.1} MB freed")
                        } else {
                            "Optimized: system already clean".to_string()
                        };
                        rt.status_message = Some(summary.clone());
                        rt.last_task_health_summary = summary;
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, true, false);
                        changed = true;
                    }
                    BarAction::ExplainLatestAlert => {
                        trigger_ai_explain(&mut rt);
                        if cfg.mostate.sound && !cfg.motion.reduced_motion {
                            velvet_platform::play_ping_sound();
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::SendAiChat => {
                        let prompt = std::mem::take(&mut controller.chat_input);
                        controller.chat_scroll = 0;
                        if !prompt.trim().is_empty() {
                            if let Some(direct) = bot::detect_direct_intent(&prompt) {
                                let result_msg = match direct {
                                    Ok(action) => execute_approved_bot_action(
                                        action,
                                        &mut rt,
                                        &mut controller,
                                        &mut cfg,
                                    ),
                                    Err(reason) => format!("Blocked by guardrails: {reason}"),
                                };
                                if let Some(ai) = rt.assistant.get_mut() {
                                    ai.chat_history.push(assistant::ChatTurn {
                                        is_user: true,
                                        text: prompt,
                                    });
                                    ai.chat_history.push(assistant::ChatTurn {
                                        is_user: false,
                                        text: result_msg.clone(),
                                    });
                                    if ai.chat_history.len() > assistant::MAX_CHAT_TURNS {
                                        let overflow = ai.chat_history.len() - assistant::MAX_CHAT_TURNS;
                                        ai.chat_history.drain(..overflow);
                                    }
                                    ai.last_explanation = Some(result_msg.clone());
                                }
                                if cfg.mostate.sound && !cfg.motion.reduced_motion {
                                    velvet_platform::play_ping_sound();
                                }
                                rt.status_message = Some(result_msg.chars().take(120).collect());
                                snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, true);
                                changed = true;
                            } else {
                                let used_gb = snapshot.system.memory_used_bytes as f64 / 1_073_741_824.0;
                                let total_gb = snapshot.system.memory_total_bytes as f64 / 1_073_741_824.0;
                                let safe_files = bot::collect_safe_user_context();
                                let ctx = format!(
                                    "CPU {:.0}%, RAM {:.1}/{:.1} GiB, {} processes, watcher: {} | {safe_files}",
                                    snapshot.system.cpu_total_percent,
                                    used_gb,
                                    total_gb,
                                    snapshot.process_count,
                                    snapshot.task_health_summary
                                );
                                if let Some(ai) = rt.assistant.get_mut() {
                                    if let Err(err) = ai.request_chat(prompt, ctx) {
                                        rt.status_message = Some(format!("AI off: {err}"));
                                    } else {
                                        rt.status_message = Some("Qwen3 replying...".to_string());
                                    }
                                } else {
                                    rt.status_message = Some("AI isolated (watcher active)".to_string());
                                }
                                snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                                changed = true;
                            }
                        }
                    }
                    BarAction::ClearAiChat => {
                        if let Some(ai) = rt.assistant.get_mut() {
                            ai.clear_chat();
                        }
                        controller.chat_scroll = 0;
                        rt.status_message = Some("Chat cleared".to_string());
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::UnloadAi => {
                        if let Some(ai) = rt.assistant.get_mut() {
                            ai.unload();
                        }
                        rt.status_message = Some("AI unloaded (watcher active)".to_string());
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::ApproveBotAction => {
                        let pending = rt.assistant.get_mut().and_then(|ai| ai.pending_action.take());
                        if let Some(prop) = pending {
                            let result_msg =
                                execute_approved_bot_action(prop.action, &mut rt, &mut controller, &mut cfg);
                            if let Some(ai) = rt.assistant.get_mut() {
                                ai.chat_history.push(assistant::ChatTurn {
                                    is_user: false,
                                    text: result_msg.clone(),
                                });
                            }
                            rt.status_message = Some(result_msg);
                            snapshot = rt.snapshot(&controller, &cfg, &monitor.id, true, true);
                            changed = true;
                        }
                    }
                    BarAction::CancelBotAction => {
                        if let Some(ai) = rt.assistant.get_mut() {
                            ai.pending_action = None;
                            ai.chat_history.push(assistant::ChatTurn {
                                is_user: false,
                                text: "Action cancelled.".to_string(),
                            });
                        }
                        rt.status_message = Some("Action cancelled".to_string());
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::OpenTraySubview(view) => {
                        match view {
                            TraySubview::Wifi => {
                                let (nets, blocked) = velvet_platform::list_wifi_networks();
                                rt.last_wifi_networks = nets
                                    .into_iter()
                                    .map(|n| (n.ssid, n.detail, n.connected))
                                    .collect();
                                rt.last_wifi_location_blocked = blocked;
                            }
                            TraySubview::Bluetooth => {
                                rt.last_bt_devices = velvet_platform::list_bluetooth_devices()
                                    .into_iter()
                                    .map(|d| (d.name, d.detail, d.connected))
                                    .collect();
                                // Kick off active nearby inquiry off the UI thread (~2.5s).
                                let (tx, rx) = mpsc::channel();
                                rt.pending_bt_scan_rx = Some(rx);
                                let _ = std::thread::Builder::new()
                                    .name("redemption-bt-scan".to_string())
                                    .spawn(move || {
                                        let found = velvet_platform::list_bluetooth_devices_ex(true)
                                            .into_iter()
                                            .map(|d| (d.name, d.detail, d.connected))
                                            .collect();
                                        let _ = tx.send(found);
                                    });
                            }
                            TraySubview::Overview | TraySubview::Power | TraySubview::Profile => {}
                        }
                        changed = controller.apply_local_action(&mut cfg, &BarAction::OpenTraySubview(view));
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                    }
                    BarAction::ConnectWifi(ssid) => {
                        let known = rt.last_wifi_networks.iter().any(|(s, _, _)| s == &ssid);
                        if !known {
                            rt.status_message = Some("Blocked unknown SSID".to_string());
                        } else {
                            match velvet_platform::connect_wifi_ssid(&ssid) {
                                Ok(()) => {
                                    if cfg.mostate.sound && !cfg.motion.reduced_motion {
                                        velvet_platform::play_ping_sound();
                                    }
                                    rt.status_message = Some(format!("Connecting to {ssid}..."));
                                }
                                Err(err) => rt.status_message = Some(format!("Wi-Fi: {err}")),
                            }
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::MediaPlayPause => {
                        rt.media.send(velvet_platform::MediaCommand::TogglePlayPause);
                        if cfg.mostate.sound && !cfg.motion.reduced_motion {
                            velvet_platform::play_whoosh_sound();
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::MediaNext => {
                        rt.media.send(velvet_platform::MediaCommand::Next);
                        if cfg.mostate.sound && !cfg.motion.reduced_motion {
                            velvet_platform::play_whoosh_sound();
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::MediaPrev => {
                        rt.media.send(velvet_platform::MediaCommand::Previous);
                        if cfg.mostate.sound && !cfg.motion.reduced_motion {
                            velvet_platform::play_whoosh_sound();
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::Noop => {}
                    BarAction::OpenExplorerEntry(path_str) => {
                        let path = PathBuf::from(&path_str);
                        if velvet_explorer::is_this_pc(&path) || path.is_dir() {
                            if let Some(tab) = rt.explorer.get_mut().and_then(|e| e.active_tab_mut()) {
                                tab.history.navigate(path);
                            }
                            controller.explorer_scroll_row = 0;
                        } else {
                            let _ = open_path(&path);
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, true);
                        changed = true;
                    }
                    BarAction::ExplorerBack => {
                        if let Some(tab) = rt.explorer.get_mut().and_then(|e| e.active_tab_mut()) {
                            let _ = tab.history.back();
                        }
                        controller.explorer_scroll_row = 0;
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, true);
                        changed = true;
                    }
                    BarAction::ExplorerUp => {
                        if let Some(tab) = rt.explorer.get_mut().and_then(|e| e.active_tab_mut()) {
                            let _ = tab.history.up();
                        }
                        controller.explorer_scroll_row = 0;
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, true);
                        changed = true;
                    }
                    BarAction::ExplorerHome | BarAction::ExplorerThisPc => {
                        if let Some(tab) = rt.explorer.get_mut().and_then(|e| e.active_tab_mut()) {
                            tab.history.navigate(PathBuf::from(velvet_explorer::THIS_PC_PATH));
                        }
                        controller.explorer_scroll_row = 0;
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, true);
                        changed = true;
                    }
                    BarAction::ExplorerPrevPage => {
                        controller.explorer_scroll_row = controller.explorer_scroll_row.saturating_sub(3);
                        changed = true;
                    }
                    BarAction::ExplorerNextPage => {
                        let max_scroll = if snapshot.explorer_path == "::ThisPC" {
                            snapshot.drives.len().div_ceil(2).saturating_sub(3)
                        } else {
                            snapshot.explorer_entries.len().div_ceil(4).saturating_sub(3)
                        };
                        controller.explorer_scroll_row = (controller.explorer_scroll_row + 3).min(max_scroll);
                        changed = true;
                    }
                    BarAction::ScrollPanelTo(permille) => {
                        if controller.on_scroll_to(permille, &snapshot) {
                            if controller.active_panel == Some(OpenPanel::AllApps) {
                                snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                            }
                            changed = true;
                        }
                    }
                    BarAction::RefreshWeatherOnline => {
                        rt.refresh_weather_online(&cfg);
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::OpenWeatherBrowser => {
                        if let Some(url) = rt.weather_report.get().and_then(|w| w.safe_browser_url()) {
                            let _ = open_https_url(url);
                        }
                    }
                    BarAction::ToggleAutostart => {
                        let target = !velvet_platform::autostart_enabled();
                        if set_autostart(target).is_ok() {
                            rt.status_message = Some(if target {
                                "Autostart ON".to_string()
                            } else {
                                "Autostart OFF".to_string()
                            });
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::ToggleReplaceTaskbar => {
                        if explorer_taskbar_hidden() {
                            restore_explorer_taskbar();
                            taskbar_replaced = false;
                            rt.status_message = Some("Taskbar restored".to_string());
                        } else {
                            hide_explorer_taskbar();
                            taskbar_replaced = true;
                            rt.status_message = Some("Taskbar replaced".to_string());
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::OpenSystemSetting(uri) => {
                        let _ = velvet_platform::open_settings_uri(&uri);
                        controller.active_panel = None;
                        changed = true;
                    }
                    BarAction::ToggleSystemMute => {
                        velvet_platform::toggle_system_mute();
                        rt.status_message = Some("Audio mute toggled".to_string());
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::VolumeDown => {
                        velvet_platform::volume_step(false);
                        rt.status_message = Some("Volume −10%".to_string());
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::VolumeUp => {
                        velvet_platform::volume_step(true);
                        rt.status_message = Some("Volume +10%".to_string());
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::ConfirmPowerAction(action) => {
                        if cfg.mostate.sound && !cfg.motion.reduced_motion {
                            velvet_platform::play_ping_sound();
                        }
                        match velvet_platform::execute_power_action(action) {
                            Ok(()) => {
                                if matches!(
                                    action,
                                    velvet_core::models::PowerAction::Shutdown
                                        | velvet_core::models::PowerAction::Restart
                                ) {
                                    return Some(OverlayCommand::Quit);
                                }
                                controller.pending_power_action = None;
                                controller.active_panel = None;
                                rt.status_message = Some("Hibernating…".to_string());
                            }
                            Err(err) => {
                                controller.pending_power_action = None;
                                rt.status_message = Some(format!("Power: {err}"));
                            }
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::PickProfileAvatar => {
                        if let Some(chosen) = velvet_platform::pick_image_file() {
                            cfg.profile.avatar_path = Some(chosen.display().to_string());
                            rt.avatar_cache = None;
                            save_user_config(&cfg);
                            rt.status_message = Some("Profile picture updated".to_string());
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::ClearProfileAvatar => {
                        cfg.profile.avatar_path = None;
                        rt.avatar_cache = None;
                        save_user_config(&cfg);
                        rt.status_message = Some("Profile picture cleared".to_string());
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    BarAction::SaveProfileName => {
                        let new_name = controller.profile_name_input.trim().to_string();
                        if !new_name.is_empty() {
                            cfg.profile.name = new_name.clone();
                            controller.profile_name_input.clear();
                            save_user_config(&cfg);
                            rt.status_message = Some(format!("Profile name: {new_name}"));
                        }
                        snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
                        changed = true;
                    }
                    other => {
                        if matches!(other, BarAction::TogglePanel(OpenPanel::HiddenTray)) {
                            rt.last_hidden_tray_apps = velvet_platform::list_hidden_tray_apps()
                                .into_iter()
                                .map(|a| (a.name, a.exe_key, a.target, a.detail, a.icon))
                                .collect();
                        }
                        let prev_panel = controller.active_panel;
                        let prev_sound = cfg.mostate.sound;
                        changed = controller.apply_local_action(&mut cfg, &other);
                        if matches!(
                            other,
                            BarAction::CycleBarLayout
                                | BarAction::ToggleTheme
                                | BarAction::CycleLocale
                                | BarAction::ToggleAutoHide
                                | BarAction::ToggleMoState
                                | BarAction::ToggleMoStateSound
                                | BarAction::ToggleCompanion
                        ) {
                            save_user_config(&cfg);
                        }
                        if cfg.mostate.sound && !cfg.motion.reduced_motion {
                            let toggled_mostate = prev_panel != controller.active_panel
                                && controller.active_panel == Some(OpenPanel::MoState);
                            let closed_mostate =
                                prev_panel == Some(OpenPanel::MoState) && controller.active_panel.is_none();
                            let opened_other_panel = prev_panel != controller.active_panel
                                && controller.active_panel.is_some()
                                && controller.active_panel != Some(OpenPanel::MoState);
                            let enabled_sound = !prev_sound && cfg.mostate.sound;
                            if toggled_mostate
                                || closed_mostate
                                || enabled_sound
                                || matches!(other, BarAction::ExpandFromOrb | BarAction::CollapseToOrb)
                            {
                                velvet_platform::play_whoosh_sound();
                            } else if prev_panel != controller.active_panel
                                && controller.active_panel == Some(OpenPanel::AllApps)
                            {
                                velvet_platform::play_zing_sound();
                            } else if opened_other_panel {
                                velvet_platform::play_ping_sound();
                            }
                        }
                        if matches!(other, BarAction::CycleTaskSort | BarAction::ToggleTaskMgrView) {
                            snapshot = rt.snapshot(&controller, &cfg, &monitor.id, true, false);
                        }
                    }
                }
            }
        }

        if changed && controller.active_panel != rt.last_panel {
            snapshot = rt.snapshot(&controller, &cfg, &monitor.id, false, false);
        }

        if changed {
            bar_scene = controller.build_scene(&cfg, &effective_monitor(taskbar_replaced), &snapshot);
            let next_palette = GlassPalette::from_theme(cfg.theme, GlassPalette::default_accent());
            let next_motion = MotionProfile::new(cfg.motion.style, cfg.motion.reduced_motion);
            Some(OverlayCommand::Update {
                scene: Box::new(to_glass_scene(&bar_scene, snapshot.media.as_ref())),
                palette: next_palette,
                motion: next_motion,
                keyboard_focus: controller.wants_keyboard(),
            })
        } else {
            None
        }
    });

    res.map_err(|e| e.to_string())
}

#[cfg(windows)]
fn execute_approved_bot_action(
    action: bot::BotAction,
    rt: &mut ShellRuntime,
    controller: &mut BarController,
    cfg: &mut Config,
) -> String {
    use velvet_core::models::FileOpKind;
    use velvet_platform::{FileOperationBridge, open_path, open_settings_uri};

    match action {
        bot::BotAction::OpenSetting { uri, label } => match open_settings_uri(&uri) {
            Ok(()) => format!("Opened {label}."),
            Err(e) => format!("Failed to open {label}: {e}"),
        },
        bot::BotAction::LaunchApp { query } => {
            let low = query.to_ascii_lowercase();
            let builtin = match low.as_str() {
                "notepad" => Some("notepad.exe"),
                "calc" | "calculator" => Some("calc.exe"),
                "mspaint" | "paint" => Some("mspaint.exe"),
                "snippingtool" | "snip" => Some("SnippingTool.exe"),
                _ => None,
            };
            if let Some(exe) = builtin {
                return match open_path(std::path::Path::new(exe)) {
                    Ok(()) => format!("Launched {query}."),
                    Err(e) => format!("Launch failed: {e}"),
                };
            }
            let matched = rt.search_entries.get().and_then(|entries| {
                entries
                    .iter()
                    .find(|e| e.title.to_ascii_lowercase().contains(&low) && e.id.starts_with("path:"))
                    .map(|e| e.id.trim_start_matches("path:").to_string())
            });
            match matched {
                Some(path_str) => match open_path(std::path::Path::new(&path_str)) {
                    Ok(()) => format!("Launched {query}."),
                    Err(e) => format!("Launch failed: {e}"),
                },
                None => format!("App '{query}' not found in Start Menu."),
            }
        }
        bot::BotAction::LocateApp { query } => {
            let matches = bot::locate_app_dirs(&query);
            if let Some(first) = matches.first() {
                let _ = open_path(first);
                let list = matches
                    .iter()
                    .take(3)
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(" · ");
                format!("Opened {}. Found: {list}", first.display())
            } else {
                format!("No safe matches found for '{query}'.")
            }
        }
        bot::BotAction::OpenFolder { path } => {
            if let Err(e) = bot::validate_safe_user_path(&path.display().to_string(), false) {
                return format!("Blocked: {e}");
            }
            match open_path(&path) {
                Ok(()) => format!("Opened {}.", path.display()),
                Err(e) => format!("Open failed: {e}"),
            }
        }
        bot::BotAction::OpenFile { path } => {
            if let Err(e) = bot::validate_safe_user_path(&path.display().to_string(), false) {
                return format!("Blocked: {e}");
            }
            if !path.exists() {
                return format!("Not found: {}", path.display());
            }
            match open_path(&path) {
                Ok(()) if bot::is_image_path(&path) => format!(
                    "Opened {} in viewer (note: Qwen3-1.7B is text-only and cannot inspect pixels).",
                    path.display()
                ),
                Ok(()) => format!("Opened {}.", path.display()),
                Err(e) => format!("Open failed: {e}"),
            }
        }
        bot::BotAction::ReadFile { path } => match bot::read_text_or_docx(&path) {
            Ok(text) => {
                let preview: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let snippet: String = preview.chars().take(260).collect();
                if preview.chars().count() > 260 {
                    format!("{}: {snippet}…", path.display())
                } else if snippet.is_empty() {
                    format!("{}: (empty file)", path.display())
                } else {
                    format!("{}: {snippet}", path.display())
                }
            }
            Err(e) => format!("Read failed: {e}"),
        },
        bot::BotAction::CreateFolder { path } => {
            if let Err(e) = bot::validate_safe_user_path(&path.display().to_string(), true) {
                return format!("Blocked: {e}");
            }
            match std::fs::create_dir_all(&path) {
                Ok(()) => format!("Created folder {}.", path.display()),
                Err(e) => format!("Create folder failed: {e}"),
            }
        }
        bot::BotAction::CreateTextFile {
            path,
            content,
            append,
        } => {
            if let Err(e) = bot::validate_safe_user_path(&path.display().to_string(), true) {
                return format!("Blocked: {e}");
            }
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let write_res = if append && path.is_file() {
                use std::io::Write;
                std::fs::OpenOptions::new()
                    .append(true)
                    .open(&path)
                    .and_then(|mut f| writeln!(f, "{content}"))
            } else {
                std::fs::write(&path, content.as_bytes())
            };
            match write_res {
                Ok(()) => format!(
                    "{} text file {}.",
                    if append { "Appended to" } else { "Saved" },
                    path.display()
                ),
                Err(e) => format!("Save failed: {e}"),
            }
        }
        bot::BotAction::WriteDocx {
            path,
            content,
            append,
        } => {
            if let Err(e) = bot::validate_safe_user_path(&path.display().to_string(), true) {
                return format!("Blocked: {e}");
            }
            match docx::write_docx_text(&path, &content, append) {
                Ok(saved) => format!(
                    "{} Word doc {}.",
                    if append { "Updated" } else { "Created" },
                    saved.display()
                ),
                Err(e) => format!("Word doc failed: {e}"),
            }
        }
        bot::BotAction::MoveFile { src, dst } => {
            if let Err(e) = bot::validate_safe_user_path(&src.display().to_string(), true)
                .and_then(|_| bot::validate_safe_user_path(&dst.display().to_string(), true))
            {
                return format!("Blocked: {e}");
            }
            match rt
                .platform
                .execute(FileOpKind::Move, std::slice::from_ref(&src), Some(dst.as_path()))
            {
                Ok(()) => format!("Moved {} -> {}.", src.display(), dst.display()),
                Err(e) => format!("Move failed: {e}"),
            }
        }
        bot::BotAction::CopyFile { src, dst } => {
            if let Err(e) = bot::validate_safe_user_path(&src.display().to_string(), false)
                .and_then(|_| bot::validate_safe_user_path(&dst.display().to_string(), true))
            {
                return format!("Blocked: {e}");
            }
            match rt
                .platform
                .execute(FileOpKind::Copy, std::slice::from_ref(&src), Some(dst.as_path()))
            {
                Ok(()) => format!("Copied {} -> {}.", src.display(), dst.display()),
                Err(e) => format!("Copy failed: {e}"),
            }
        }
        bot::BotAction::RecycleFile { path } => {
            if let Err(e) = bot::validate_safe_user_path(&path.display().to_string(), true) {
                return format!("Blocked: {e}");
            }
            match rt
                .platform
                .execute(FileOpKind::Trash, std::slice::from_ref(&path), None)
            {
                Ok(()) => format!("Moved {} to Recycle Bin.", path.display()),
                Err(e) => format!("Recycle failed: {e}"),
            }
        }
        bot::BotAction::OptimizeTemp => {
            let (removed, freed) = velvet_platform::optimize_safe_temp();
            format!(
                "Optimized temp: {removed} file(s), {:.1} MB freed.",
                freed as f64 / 1_048_576.0
            )
        }
        bot::BotAction::DisableStartup { name } => match velvet_platform::disable_user_startup_app(&name) {
            Ok(()) => format!("Disabled startup item '{name}' (backed up)."),
            Err(e) => format!("Blocked: {e}"),
        },
        bot::BotAction::ToggleTheme => {
            cfg.theme = ThemeMode::Dark;
            save_user_config(cfg);
            "Dark mode is enforced in Redemption 3.0 (light mode is disabled).".to_string()
        }
        bot::BotAction::OpenPanel { panel } => {
            let target = match panel.as_str() {
                "taskmgr" => OpenPanel::SystemMonitor,
                "explorer" => OpenPanel::ExplorerPanel,
                "weather" => OpenPanel::WeatherCard,
                _ => OpenPanel::QuickSettings,
            };
            controller.active_panel = Some(target);
            format!("Opened {panel} panel.")
        }
    }
}

#[cfg(windows)]
fn trigger_ai_explain(rt: &mut ShellRuntime) {
    let alert = rt
        .watcher
        .get_mut()
        .and_then(|w| w.journal.recent_persisted(1).into_iter().last())
        .or_else(|| {
            let now_unix = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64);
            rt.last_top_processes
                .first()
                .map(|(proc_s, _)| velvet_taskmgr::AlertEntry {
                    seq: 0,
                    timestamp_unix: now_unix,
                    severity: 1,
                    process_name: proc_s.name.clone(),
                    badge: "SUMMARY".to_string(),
                    reason: format!(
                        "CPU {:.1}%, RAM {} MB",
                        proc_s.cpu_percent,
                        proc_s.memory_bytes / 1_048_576
                    ),
                })
        });
    match (alert, rt.assistant.get_mut()) {
        (Some(entry), Some(ai)) => {
            if let Err(err) = ai.request_explain(entry) {
                ai.last_explanation = Some(format!("AI off: {err}"));
                rt.status_message = Some(format!("AI off: {err}"));
            } else {
                rt.status_message = Some("AI analyzing alert...".to_string());
            }
        }
        (None, Some(ai)) => {
            ai.last_explanation = Some("AI: no alerts logged yet — watcher healthy".to_string());
        }
        _ => {
            rt.status_message = Some("AI isolated (watcher unaffected)".to_string());
        }
    }
}

#[cfg(windows)]
fn export_previews(out_dir: &std::path::Path, w: u32, h: u32) -> Result<(), String> {
    use velvet_core::models::{
        DriveInfo, DriveKind, FileEntry, MonitorInfo, ProcessSample, SystemSnapshot, WindowSummary,
    };
    use velvet_glass::win::GlassDevice;

    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let device = GlassDevice::new(false).map_err(|e| e.to_string())?;
    let mut cfg = Config::default();
    cfg.bar.auto_hide = false;
    let palette = GlassPalette::from_theme(cfg.theme, GlassPalette::default_accent());
    let monitor = MonitorInfo {
        id: "PREVIEW".to_string(),
        bounds: Rect::new(0.0, 0.0, w as f32, h as f32),
        work_area: Rect::new(0.0, 0.0, w as f32, h as f32),
        scale_factor: 1.0,
        primary: true,
    };

    let base_snap = BarSnapshot {
        windows: vec![
            WindowSummary {
                id: 1,
                pid: 3102,
                title: "Chrome — YouTube".to_string(),
                app_id: "chrome".to_string(),
                monitor_id: "PREVIEW".to_string(),
                minimized: false,
                elevated: false,
                exe_path: None,
            },
            WindowSummary {
                id: 2,
                pid: 4120,
                title: "Code — Redemption 3.0".to_string(),
                app_id: "code".to_string(),
                monitor_id: "PREVIEW".to_string(),
                minimized: false,
                elevated: false,
                exe_path: None,
            },
            WindowSummary {
                id: 3,
                pid: 8824,
                title: "Terminal — PowerShell".to_string(),
                app_id: "terminal".to_string(),
                monitor_id: "PREVIEW".to_string(),
                minimized: false,
                elevated: false,
                exe_path: None,
            },
            WindowSummary {
                id: 4,
                pid: 9240,
                title: "Steam".to_string(),
                app_id: "steam".to_string(),
                monitor_id: "PREVIEW".to_string(),
                minimized: false,
                elevated: false,
                exe_path: None,
            },
        ],
        system: SystemSnapshot {
            timestamp_unix: 1_798_412_520,
            cpu_total_percent: 24.6,
            memory_used_bytes: 12_800_000_000,
            memory_total_bytes: 34_200_000_000,
            disk_bps: 0,
            network_bps: 0,
            gpu_percent: 0.0,
        },
        process_count: 248,
        top_processes: vec![
            (
                ProcessSample {
                    pid: 9412,
                    parent_pid: 1,
                    name: "browser.exe".to_string(),
                    cpu_percent: 18.4,
                    memory_bytes: 2_680_000_000,
                    disk_bps: 0,
                    gpu_percent: 0.0,
                    network_bps: 0,
                    elevated: false,
                    exe_path: None,
                },
                false,
            ),
            (
                ProcessSample {
                    pid: 4120,
                    parent_pid: 1,
                    name: "Code.exe".to_string(),
                    cpu_percent: 8.2,
                    memory_bytes: 1_420_000_000,
                    disk_bps: 0,
                    gpu_percent: 0.0,
                    network_bps: 0,
                    elevated: false,
                    exe_path: None,
                },
                false,
            ),
            (
                ProcessSample {
                    pid: 1384,
                    parent_pid: 1,
                    name: "dwm.exe".to_string(),
                    cpu_percent: 2.4,
                    memory_bytes: 410_000_000,
                    disk_bps: 0,
                    gpu_percent: 0.0,
                    network_bps: 0,
                    elevated: true,
                    exe_path: None,
                },
                false,
            ),
            (
                ProcessSample {
                    pid: 612,
                    parent_pid: 4,
                    name: "csrss.exe".to_string(),
                    cpu_percent: 0.4,
                    memory_bytes: 18_000_000,
                    disk_bps: 0,
                    gpu_percent: 0.0,
                    network_bps: 0,
                    elevated: true,
                    exe_path: None,
                },
                true,
            ),
            (
                ProcessSample {
                    pid: 5110,
                    parent_pid: 1,
                    name: "Redemption.exe".to_string(),
                    cpu_percent: 0.3,
                    memory_bytes: 26_000_000,
                    disk_bps: 0,
                    gpu_percent: 0.0,
                    network_bps: 0,
                    elevated: false,
                    exe_path: None,
                },
                true,
            ),
        ],
        top_process_alerts: vec![
            (3, "S78 LEAK? +96M".to_string()),
            (2, "S44 SPIKE".to_string()),
            (0, "S18".to_string()),
            (1, "S4 LOCK".to_string()),
            (1, "S3 LOCK".to_string()),
        ],
        startup_optional_count: 3,
        ai_ready: true,
        ai_status: "AI: browser.exe shows sustained RAM growth (+96 MB). Safe action: restart browser."
            .to_string(),
        task_health_summary: "Leak watch: browser.exe (+96 MB)".to_string(),
        cpu_history: vec![
            0.16, 0.18, 0.21, 0.20, 0.24, 0.31, 0.28, 0.22, 0.25, 0.35, 0.41, 0.33, 0.27, 0.24, 0.25,
        ],
        ram_history: vec![
            0.31, 0.32, 0.32, 0.33, 0.34, 0.35, 0.35, 0.36, 0.37, 0.37, 0.38, 0.38, 0.39, 0.39, 0.40,
        ],
        explorer_path: velvet_explorer::THIS_PC_PATH.to_string(),
        drives: vec![
            DriveInfo {
                root: PathBuf::from(r"C:\"),
                letter: "C".to_string(),
                label: "Windows NVMe".to_string(),
                kind: DriveKind::Fixed,
                total_bytes: 500 * 1_073_741_824,
                free_bytes: 99 * 1_073_741_824,
            },
            DriveInfo {
                root: PathBuf::from(r"D:\"),
                letter: "D".to_string(),
                label: "Projects SSD".to_string(),
                kind: DriveKind::Fixed,
                total_bytes: 500 * 1_073_741_824,
                free_bytes: 153 * 1_073_741_824,
            },
            DriveInfo {
                root: PathBuf::from(r"E:\"),
                letter: "E".to_string(),
                label: "Media Vault".to_string(),
                kind: DriveKind::Fixed,
                total_bytes: 500 * 1_073_741_824,
                free_bytes: 107 * 1_073_741_824,
            },
            DriveInfo {
                root: PathBuf::from(r"F:\"),
                letter: "F".to_string(),
                label: "USB Backup".to_string(),
                kind: DriveKind::Removable,
                total_bytes: 128 * 1_073_741_824,
                free_bytes: 12 * 1_073_741_824,
            },
        ],
        quick_folders: vec![
            FileEntry {
                path: PathBuf::from(r"C:\Users\User\Desktop"),
                name: "Desktop".to_string(),
                is_dir: true,
                size_bytes: 0,
                modified_unix: 0,
                hidden: false,
            },
            FileEntry {
                path: PathBuf::from(r"C:\Users\User\Documents"),
                name: "Documents".to_string(),
                is_dir: true,
                size_bytes: 0,
                modified_unix: 0,
                hidden: false,
            },
            FileEntry {
                path: PathBuf::from(r"C:\Users\User\Downloads"),
                name: "Downloads".to_string(),
                is_dir: true,
                size_bytes: 0,
                modified_unix: 0,
                hidden: false,
            },
            FileEntry {
                path: PathBuf::from(r"C:\Users\User\Pictures"),
                name: "Pictures".to_string(),
                is_dir: true,
                size_bytes: 0,
                modified_unix: 0,
                hidden: false,
            },
        ],
        weather_badge: "18°C".to_string(),
        weather_city: "Local Cache".to_string(),
        weather_detail: "Clear · Humidity 48% · Wind 9 km/h".to_string(),
        autostart_enabled: true,
        taskbar_replaced: true,
        has_open_app: true,
        clock_time: "00:02".to_string(),
        clock_date: "Mon, Dec 28".to_string(),
        hidden_tray_apps: vec![
            (
                "Windows Security".to_string(),
                "defender".to_string(),
                "windowsdefender:".to_string(),
                "Protected".to_string(),
                None,
            ),
            (
                "Steam".to_string(),
                "steam".to_string(),
                "steam://open/main".to_string(),
                "Gaming".to_string(),
                None,
            ),
            (
                "Epic Games".to_string(),
                "epic".to_string(),
                "com.epicgames.launcher://".to_string(),
                "Launcher".to_string(),
                None,
            ),
            (
                "Discord".to_string(),
                "discord".to_string(),
                "discord://".to_string(),
                "Voice & chat".to_string(),
                None,
            ),
            (
                "Spotify".to_string(),
                "spotify".to_string(),
                "spotify:".to_string(),
                "Music".to_string(),
                None,
            ),
            (
                "OneDrive".to_string(),
                "onedrive".to_string(),
                "odopen://".to_string(),
                "Synced".to_string(),
                None,
            ),
        ],
        ..BarSnapshot::default()
    };

    let render_one = |name: &str, ctrl: &BarController, c: &Config, s: &BarSnapshot| -> Result<(), String> {
        let bar_scene = ctrl.build_scene(c, &monitor, s);
        let glass_scene = to_glass_scene(&bar_scene, s.media.as_ref());
        let bgra = device
            .render_scene_offscreen_bgra(w, h, 1.0, &glass_scene, &palette)
            .map_err(|e| e.to_string())?;
        std::fs::write(out_dir.join(name), &bgra).map_err(|e| e.to_string())
    };

    let mut ctrl1 = BarController::new();
    ctrl1.active_window_id = Some(1);
    ctrl1.active_panel = Some(OpenPanel::SystemMonitor);
    render_one("preview-intelligence.bgra", &ctrl1, &cfg, &base_snap)?;

    let mut ctrl2 = BarController::new();
    ctrl2.active_window_id = Some(1);
    ctrl2.active_panel = Some(OpenPanel::ExplorerPanel);
    render_one("preview-explorer.bgra", &ctrl2, &cfg, &base_snap)?;

    let mut ctrl3 = BarController::new();
    ctrl3.active_window_id = Some(1);
    ctrl3.active_panel = Some(OpenPanel::QuickSettings);
    render_one("preview-tray.bgra", &ctrl3, &cfg, &base_snap)?;

    let mut orb_cfg = cfg.clone();
    orb_cfg.bar.auto_hide = true;
    let ctrl4 = BarController::new();
    render_one("preview-orb.bgra", &ctrl4, &orb_cfg, &base_snap)?;

    let mut chat_snap = base_snap.clone();
    chat_snap.ai_chat_messages = vec![
        (true, "locate my steam files".to_string()),
        (
            false,
            "Opened C:\\Program Files (x86)\\Steam. Direct read/write/Word .docx & viewer open enabled."
                .to_string(),
        ),
    ];
    chat_snap.ai_pending_action = Some("Create folder Desktop\\StudyNotes".to_string());
    let mut ctrl5 = BarController::new();
    ctrl5.active_window_id = Some(1);
    ctrl5.active_panel = Some(OpenPanel::AiChat);
    render_one("preview-qwen-chat.bgra", &ctrl5, &cfg, &chat_snap)?;

    let mut wifi_snap = base_snap.clone();
    wifi_snap.wifi_location_blocked = false;
    wifi_snap.wifi_networks = vec![
        ("HomeFiber".to_string(), "Connected · 92%".to_string(), true),
        ("Office-5G".to_string(), "Signal 78%".to_string(), false),
        ("Cafe-Guest".to_string(), "Signal 54%".to_string(), false),
    ];
    let mut ctrl6 = BarController::new();
    ctrl6.active_window_id = Some(1);
    ctrl6.active_panel = Some(OpenPanel::QuickSettings);
    ctrl6.tray_subview = TraySubview::Wifi;
    render_one("preview-wifi.bgra", &ctrl6, &cfg, &wifi_snap)?;

    let mut mostate_snap = base_snap.clone();
    mostate_snap.media = Some(MediaSessionInfo {
        title: "Late Night Rust Lo-Fi Mix".to_string(),
        artist: "ChillLab · Chrome".to_string(),
        source_app: "YouTube".to_string(),
        source_kind: MediaSourceKind::YouTube,
        is_playing: true,
    });
    let mut ctrl7 = BarController::new();
    ctrl7.active_window_id = Some(1);
    ctrl7.active_panel = Some(OpenPanel::MoState);
    render_one("preview-mostate.bgra", &ctrl7, &cfg, &mostate_snap)?;

    let mut apps_snap = base_snap.clone();
    apps_snap.installed_apps = [
        ("Calculator", "Windows"),
        ("Chrome", "Desktop"),
        ("Clock", "Windows"),
        ("Discord", "Desktop"),
        ("Edge", "Windows"),
        ("Excel", "Desktop"),
        ("File Explorer", "Windows"),
        ("Microsoft Store", "Store"),
        ("Notepad", "Windows"),
        ("Paint", "Windows"),
        ("Photos", "Windows"),
        ("Settings", "Windows"),
        ("Spotify", "Store"),
        ("Steam", "Desktop"),
        ("Terminal", "Windows"),
        ("Visual Studio Code", "Desktop"),
    ]
    .into_iter()
    .map(|(name, source)| velvet_core::models::InstalledApp {
        name: name.to_string(),
        launch_target: format!(r"shell:AppsFolder\{name}!App"),
        source: source.to_string(),
    })
    .collect();
    let mut ctrl8 = BarController::new();
    ctrl8.active_window_id = Some(1);
    ctrl8.active_panel = Some(OpenPanel::AllApps);
    render_one("preview-all-apps.bgra", &ctrl8, &cfg, &apps_snap)?;

    let mut power_snap = base_snap.clone();
    power_snap.hibernate_supported = true;
    power_snap.user_name = "DARKGHOST".to_string();
    let mut ctrl9 = BarController::new();
    ctrl9.active_window_id = Some(1);
    ctrl9.active_panel = Some(OpenPanel::QuickSettings);
    ctrl9.tray_subview = TraySubview::Power;
    ctrl9.custom_shutdown_mins = 30;
    render_one("preview-power.bgra", &ctrl9, &cfg, &power_snap)?;

    let mut fr_cfg = cfg.clone();
    fr_cfg.locale = "fr".to_string();
    let mut ctrl10 = BarController::new();
    ctrl10.active_window_id = Some(1);
    ctrl10.active_panel = Some(OpenPanel::QuickSettings);
    render_one("preview-fr.bgra", &ctrl10, &fr_cfg, &base_snap)?;

    let mut ar_cfg = cfg.clone();
    ar_cfg.locale = "ar".to_string();
    let mut ctrl11 = BarController::new();
    ctrl11.active_window_id = Some(1);
    ctrl11.active_panel = Some(OpenPanel::QuickSettings);
    render_one("preview-ar.bgra", &ctrl11, &ar_cfg, &base_snap)?;

    let mut ctrl12 = BarController::new();
    ctrl12.active_window_id = Some(1);
    ctrl12.active_panel = Some(OpenPanel::HiddenTray);
    render_one("preview-hidden-tray.bgra", &ctrl12, &cfg, &base_snap)?;

    let mut ctrl13 = BarController::new();
    ctrl13.active_window_id = Some(1);
    ctrl13.active_panel = Some(OpenPanel::SoundPanel);
    render_one("preview-sound.bgra", &ctrl13, &cfg, &base_snap)?;

    println!(
        "Exported 13 real Direct2D previews ({w}x{h} BGRA) to {}",
        out_dir.display()
    );
    Ok(())
}

#[cfg(not(windows))]
fn export_previews(_out_dir: &std::path::Path, _w: u32, _h: u32) -> Result<(), String> {
    Err("--export-previews requires Windows 11".to_string())
}

#[cfg(not(windows))]
fn run_shell_mode(
    _duration_secs: Option<u64>,
    _replace_on_start: bool,
    _initial_panel: Option<OpenPanel>,
) -> Result<(), String> {
    Err("live shell requires Windows 11".to_string())
}
