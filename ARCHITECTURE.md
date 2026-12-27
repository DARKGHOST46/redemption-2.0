# Redemption 2.0 — Architecture Blueprint (Windows 11 Liquid Glass Suite)

> **Status:** Phases 0–8 complete, rebranded to **Redemption 2.0** (`v2.0.0`) with the Fire-with-X logo (Direct2D Start glyph, SVG asset, and embedded multi-resolution Windows `.ico` + `VERSIONINFO`), iOS-style frosted liquid glass, and lightweight Defender-safe Task Manager anomaly/hog highlighting.  
> **Product / Binary:** **Redemption 2.0** (`Redemption.exe` / Desktop `Redemption 2.0.exe`; internal workspace crates keep `velvet-*` prefix).  
> **Language & License:** Clean-room Rust (Edition 2024 / `rustc 1.90+`), `MIT OR Apache-2.0`. Zero code copied from Smooth.  
> **Target OS:** Windows 11 (x64 & ARM64-ready; tested target baseline: Windows 11 Build 26200+).  
> **Design Goal:** A lightweight, ultra-smooth, liquid-glass **Squircle** Windows 11 shell replacing the **UI Bar**, **Search Bar**, **File Explorer**, **Task Manager**, and **Weather Widget/App**—strictly Windows-compliant, security-hardened, and ready for modular handoff.

---

## 1. Non-Negotiable Security & Windows Compliance Rules

These guardrails directly eliminate the security, stability, and antivirus risks found in existing community shell replacements:

| Risk Area | What We Explicitly Forbid | Our Compliant Architecture |
|---|---|---|
| **Antivirus / SmartScreen** | Unsigned stripped binaries with hidden detached process chains, `Shell_TrayWnd` spoofing, and raw DB scraping | Clean single-purpose processes, documented APIs only, Authenticode + optional **MSIX / Sparse Package** manifest for clean OS identity and trust |
| **Updater Supply-Chain** | Verifying a downloaded `.exe` against a SHA-256 fetched from the same API endpoint | No silent self-replacing binary. Updates (when added) require **offline Ed25519 cryptographic signature verification** against a pinned public key + Authenticode check |
| **Explorer / System Integrity** | Patching system files, DLL injection into `explorer.exe`, 2-second `HWND_TOPMOST` z-order fighting, or killing Explorer without fallback | Safe side-by-side `--try` mode by default; documented AppBar reservation (`SHAppBarMessage`) for taskbar layout; File Explorer replaced cleanly as a native app using `IFileOperation` / `IShellItem` |
| **Notifications & Disk I/O** | Polling `WpnUserService` every 1.5s and directly opening `wpndatabase.db` via raw SQLite | Event-driven WinRT `UserNotificationListener` backed by optional MSIX sparse package identity (zero polling, zero DB scraping) |
| **Privilege & UIPI Safety** | Running the entire shell elevated as Administrator | Strictly **Standard User** integrity. Privileged operations (e.g., ending elevated processes in Task Manager or moving protected files in Explorer) invoke standard Windows UAC elevation on demand |
| **Sensitive Local Data & Privacy** | Storing clipboard history or secrets in plaintext JSON; silent startup telemetry | Zero telemetry, zero startup network calls by default; sensitive local state encrypted via **Windows DPAPI** (`CryptProtectData` / `CryptUnprotectData`); weather network refresh is **opt-in** |
| **Memory & FFI Safety** | Scattered `unsafe` Win32 calls across UI and business logic | `#![forbid(unsafe_code)]` on `core`, `motion`, `ui-bar`, `search`, `taskmgr`, `explorer`, `weather`, and `shell-host`; all Win32/DirectX FFI isolated in `platform` and `glass` behind safe traits |

---

## 2. Squircle Design System (`velvet-core::squircle` + `velvet-motion`)

Every container, island, pill, panel, card, search box, tooltip, and preview window uses **G2-continuous squircle geometry** (superellipse corner transitions instead of harsh circular `border-radius` arcs):

- **`SquircleSpec { rect, radius, smoothing }`**:
  - `smoothing` in `[0.0, 1.0]` maps continuously to superellipse exponent `n = 2.0 + smoothing * 2.5` (`0.0` = circular rounded rect, `0.65` = Velvet default fluid squircle, `1.0` = hyper-squircle).
  - Exact signed distance field (`sdf`) for hit-testing, contact/ambient shadow generation, and future shader/D2D rim rendering.
  - Closed G2-continuous cubic Bezier path emitter (`to_path() -> Vec<PathCmd>`) with extended lead-in `p = (r * (1.0 + s * 0.52)).min(half_min_side)` ready for Direct2D `ID2D1PathGeometry` and DirectComposition clipping.
- **`SquircleMorph` Elastic Animations**:
  - Synchronized analytical spring tracks for `x, y, w, h, radius, smoothing, scale, elevation`.
  - Velocity-preserving mid-flight interrupts: reversing a pill expansion into a collapse keeps exact position and momentum with zero snap or jump.
  - Clamps dimensions (`>= 0.0`) and smoothing (`[0.0, 1.0]`) so under-damped bounces never emit NaNs or negative sizes.
  - Automatically honors reduced-motion mode by snapping immediately.
- **Liquid-Glass Squircle Layer Stack**:
  1. Host backdrop blur + saturation boost (solid/acrylic fallback when transparency is disabled).
  2. Dual-stop vertical tint gradient + micro-grain anti-banding overlay.
  3. Specular Fresnel-like top/bottom rim following the exact squircle perimeter.
  4. Precomputed SDF ambient + tight contact shadow (`render_squircle_shadow_rgba`).

---

## 3. Workspace & Crate Topology (`10` Crates)

Clean unidirectional dependency graph so Claude Opus can implement each heavy backend independently:

```text
new win 11 ui/
├── Cargo.toml                  # Workspace manifest (resolver 3, edition 2024, warnings = "deny")
├── rustfmt.toml                # Formatting rules (max_width = 110)
├── .github/workflows/ci.yml    # Windows CI: fmt, clippy -D warnings, test, --self-check
├── ARCHITECTURE.md             # This blueprint
└── crates/
    ├── core/                   # [SAFE RUST] squircle, color, config, store, i18n, shared models
    ├── motion/                 # [SAFE RUST] analytical springs, SpringTrack, SquircleMorph, profiles
    ├── glass/                  # [FFI BOUNDARY] GlassRenderer trait, SDF squircle shadow generator
    ├── platform/               # [FFI BOUNDARY] Safe OS traits + MockPlatform for tests
    ├── ui-bar/                 # [SAFE RUST] FloatingIslands / FullWidth / LeftAligned squircle bar
    ├── search/                 # [SAFE RUST] SearchProvider trait, fuzzy scorer, inline math calc
    ├── taskmgr/                # [SAFE RUST] Critical process guards, RingSeries graphs, tree sort/filter
    ├── explorer/               # [SAFE RUST] Multi-tab/split workspace, nav history, SafeFileOpRequest
    ├── weather/                # [SAFE RUST] Local-first weather cache, WeatherProvider trait, forecasts
    └── shell-host/             # [SAFE RUST] `velvet` CLI entry (--try default, --self-check, --restore)
```

### Dependency Rules & Strict Architectural Isolation
> Enforce strict module isolation. Each subsystem owns its state, data models, UI, and lifecycle. No direct cross-module state access. All communication goes through a versioned, typed message bus with explicit routing. Define interfaces and contracts. Avoid shared mutable state, hidden dependencies, and direct function calls. Failures must not cascade. Each subsystem must be independently restartable, testable, and replaceable.

1. `core` and `motion` have **zero Windows dependencies** and full unit-test coverage (`cargo test` runs anywhere).
2. `glass` depends only on `core` and `motion` (and `windows` DirectX/DirectComposition crates).
3. `platform` depends only on `core` (and `windows` Win32/WinRT crates).
4. Feature crates (`ui-bar`, `search`, `taskmgr`, `explorer`, `weather`) enforce `#![forbid(unsafe_code)]`, share **zero direct dependencies on each other**, and communicate exclusively through message/DTO contracts routed by `shell-host` and `platform` traits.
5. `shell-host` wires everything in one thin event loop; slow I/O (directory scans, thumbnails, process polling, search indexing, weather refresh) runs on bounded worker threads.
6. Extensibility & Accessibility first: pluggable themes (`Dark`, `Light`, `HighContrast`), `reduced_motion`, keyboard-first navigation (`Esc`, arrows, `Enter`, typing inside Search), and portable zero-install modularity.

---

## 4. Module Blueprints & Handoff Specs

### A. Windows UI Bar (`crates/ui-bar`)
- **Layouts (scaffolded & tested):** `FloatingIslands` (centered squircle islands), `FullWidth` (docked strip), `LeftAligned`. Top or bottom edge, per-monitor, smart auto-hide.
- **Claude Opus Next:** Bind to live `WindowController` + `MonitorProvider`, DWM thumbnail hover previews, drag-to-reorder islands, central dynamic pill (media, audio/HDR brightness, mic/cam privacy dot, notifications), and fullscreen-game suspension without stranding Start.

### B. Search Bar (`crates/search`)
- **Foundations (scaffolded & tested):** `SearchProvider` trait, fuzzy subsequence scorer with prefix/word-boundary bonuses, safe inline arithmetic evaluator.
- **Claude Opus Next:** Async indexers for Start Menu shortcuts, MSIX/Store apps, Steam/Epic games, Windows Search Index files, system settings shortcuts, frecency ranking, and keyboard-first overlay window.

### C. Task Manager (`crates/taskmgr`)
- **Foundations (scaffolded & tested):** `SafetyTier` guardrails (`ProtectedCritical` locks PID 0/4, `csrss.exe`, `wininit.exe`, `winlogon.exe`, `services.exe`, `lsass.exe`, `lsaiso.exe`, `system`, `registry`, and `self_pid`; `SystemWarning` flags `dwm.exe`, `explorer.exe`, `svchost.exe`), fixed-capacity `RingSeries<N>` sparkline buffers for CPU/RAM/Disk/GPU/Net, `ProcessSort` + filtering + group aggregation.
- **Claude Opus Next:** Real Windows `ProcessTelemetry` collector (PDH/DXGI/ToolHelp/ETW), GPU engine usage, HKCU/HKLM Startup manager, read-only services view, UAC-elevated termination prompt on demand, and 60/120Hz glass sparkline rendering.

### D. File Explorer (`crates/explorer`)
- **Foundations (scaffolded & tested):** `NavigationHistory` (back/forward/up stack), multi-tab + split-pane `ExplorerWorkspace`, validated `SafeFileOpRequest`.
- **Claude Opus Next:** Virtualized 100k+ item list/grid, `ReadDirectoryChangesW` live watcher, async icon/thumbnail LRU cache, documented `IFileOperation` COM execution (Recycle Bin, conflict UI, undo, UAC), and instant spacebar quick preview.

### E. Local-First Weather App (`crates/weather`)
- **Foundations (scaffolded & tested):** `WeatherReport`, `HourlyPoint`, `DailyForecast`, `WeatherCondition`, `WeatherCache` (atomic local JSON persistence with TTL freshness checks), `WeatherProvider` trait, and `OfflineMockWeatherProvider`.
- **Security & Privacy Rule:** Works completely offline from local cache (`%LOCALAPPDATA%\VelvetShell\weather.json`). Online updates are **opt-in** via documented HTTPS APIs (e.g., Open-Meteo or user-selected endpoint) using manual city/coordinates—no silent location tracking, no hidden scraping of browser cookies/history, and optional "Open full forecast in browser" handoff.
- **Claude Opus Next:** Wire a minimal TLS-verified HTTPS `OpenMeteoProvider` (only when `config.security.allow_network_checks == true` and weather refresh is enabled), city search with local cache, and squircle weather island + expanded forecast card.

---

## 5. Phased Roadmap

- **Phase 0 + Phase 1 Foundations (DONE):** Workspace manifest, CI workflow, `#![forbid(unsafe_code)]` guardrails, `core` (including G2 squircle math/SDF/Bezier path), `motion` (analytical springs + `SquircleMorph`), `glass` (backend traits + SDF shadow generator), `platform` (audited trait boundaries + `MockPlatform`), foundational logic for `ui-bar`, `search`, `taskmgr`, `explorer`, `weather`, and `shell-host` (`velvet --self-check`).
- **Phase 2 Windows & Glass Backends (DONE):** Pinned `windows = "=0.62.2"` strictly inside `crates/platform` and `crates/glass`. Implemented `WindowsPlatform` (PerMonitorV2 DPI, monitors, windows + fullscreen check, live CPU/RAM/process telemetry + critical-PID termination guard, DPAPI `SecretStore`, `IFileOperation` COM file bridge, safe `SHAppBarMessage` helpers) and `velvet-glass::win` (Direct2D G2 squircle `ID2D1PathGeometry`, `CompositionGeometricClip`, saturation backdrop effect, D3D11/WARP `GlassDevice` with device-loss recovery + memory trimming, and DirectComposition spring-animated preview window). Added `--probe` and `--preview-glass [secs]` to `velvet`.
- **Phase 3 Live UI Bar & Central Pill (DONE):** Implemented `BarController` + floating squircle panels (`PillHome` with focus timer, `QuickSettings` with live Dark/Light + layout switcher, `SystemMonitor`, `WeatherCard`, `StartHub`, `ClockCalendar`) in `velvet-ui-bar`, `TextEngine` (DirectWrite + geometric vector glyphs) and two-window interactive DirectComposition overlay host (`VelvetBarDisplay` + region-clipped `VelvetBarInput`) in `velvet-glass::win`, `local_clock_strings()` in `velvet-platform`, and wired live `--try [--duration secs]`.
- **Phase 4 Search & Start Launcher (DONE):** Start Menu `.lnk` discovery (`discover_start_menu_apps`), `rank_entries` fuzzy + inline math evaluator, zero-hook keyboard typing inside the floating Search squircle panel (`WM_CHAR`/`WM_KEYDOWN`, Enter/arrows/Esc), and `ShellExecuteW` app launch (`--search`).
- **Phase 5 Task Manager (DONE):** Live CPU & RAM Direct2D sparkline graphs fed by `RingSeries<30>`, grouped/sortable process table with `ProtectedCritical` safety locks, guarded terminate, and live 1s updates (`--taskmgr`).
- **Phase 6 File Explorer (DONE):** Live directory browser backed by `FileOperationBridge::list_dir`, Back/Up/Home navigation history, clickable folders and safe `ShellExecuteW` file opening (`--explorer`).
- **Phase 7 Local-First Weather App (DONE):** Atomic `weather.json` cache, WMO code mapping, `parse_open_meteo_json`, TLS-verified native Windows `WinHTTP` client (`https://` only), opt-in **Refresh Online** button, and safe `https://` browser handoff (`--weather`).
- **Branding & Logo (`packaging/assets/redemption-logo.svg`, `crates/shell-host/build.rs`):** Stylized glowing fire flame with a centered bold white X over a dark glass squircle emblem.
- **Phase 8 Portable Replace, Autostart & Packaging (DONE):** Direct zero-install portable `Redemption.exe` (`2.0.0`) with live Quick Settings **Run with Windows** checkmark (`HKCU\...\Run\RedemptionShell`), opt-in **Replace Taskbar** switch + `--replace` flag with panic-safe/Drop-safe atomic restore (`--restore`), auto-collapsing **44 × 44 circular Fire-with-X side orb**, **System Tray (`^`, Wi-Fi, Bluetooth)**, and `packaging/` kit (`redemption.iss` for `Redemption-2.0-Setup.exe`, `AppxManifest.xml` MSIX sparse package, `sign-release.ps1` Authenticode script, and `SECURITY_AND_DEFENDER.md`).
- **Phase 9 Thick Glass Material System (DONE):** Upgraded `paint_squircle_layer` in `crates/glass/src/win/d2d_path.rs` to an 8-stage physically inspired optical glass slab (dual-layer SDF shadow, underside thickness lip, 3-stop translucent tint over live `HostBackdrop + GaussianBlur(24) + Saturation(1.85)`, internal ambient occlusion vignette + side edge AO, curved caustic sheen, bottom bounce reflection, subtle chromatic edge dispersion glint, cached micro-grain, dark anchor hairline, and machined triple-rim specular bevel).
- **Phase 10 Live `IsolatedState` + Versioned `MessageBus` (DONE):** Encapsulated `TaskManager`, `Explorer`, `Weather`, and `Launcher` state inside `velvet_core::bus::IsolatedState<T>` and routed cross-module actions via schema-validated `MessageBus<BarAction>` (`BUS_SCHEMA_VERSION = 1`) in `crates/shell-host/src/main.rs` with fault isolation.
- **Phase 11 System Intelligence Center (DONE):** Upgraded Task Manager (`crates/taskmgr/src/intel.rs`, `560 × 456` panel) with composite Impact scoring (`0..=100`), CPU/RAM spike explanations, sustained memory-leak trend detection (`>= 4` strictly climbing samples, `+24 MiB`), HKCU Startup App impact analyzer (`list_user_startup_apps` + backed-up non-critical disable), `Safe` / `Caution` / `Protected` risk tiers, and one-click **Smart Optimize** (`%LOCALAPPDATA%\Temp` stale files >24h capped at 500; never auto-kills critical services).
- **Decoupled Local System Assistant & Autonomous Watcher Contract:**
  - Redemption 2.0 does **not** train an AI model in real time or retrain from scratch (optional curated fine-tuning later).
  - **System observation never depends on AI availability:** The deterministic Rust telemetry watcher (`ModuleId::TaskManager`, `crates/taskmgr/src/intel.rs`) stays continuously operational even if any future LLM crashes, unloads, restarts, or becomes unresponsive.
  - **Bounded queues & persistent alert journal (`crates/taskmgr/src/journal.rs`):** Critical watcher events (`severity >= 2`) pass through a deduplicated, bounded in-memory queue (`128` pending entries max, oldest dropped on overflow) and are appended to a size-capped rotating JSONL journal (`%LOCALAPPDATA%\Redemption\alert-journal.jsonl`, `512 KiB` + `.1` backup) so events survive outages and restarts.
  - **Decoupled local AI explainer (`ModuleId::Assistant`, `crates/shell-host/src/assistant.rs`):** Strictly separate from telemetry watching. Runs `ggml-org/llama.cpp` (`b13735` Vulkan x64) + verified `ggml-org/Qwen3-1.7B-GGUF` (`Qwen3-1.7B-Q4_K_M.gguf`, `1,282,439,264` bytes, Apache-2.0, stored externally in `%LOCALAPPDATA%\Redemption\ai\` so `Redemption 2.0.exe` stays small) bound strictly to `127.0.0.1:18421` loopback with `--ctx-size 1024 --no-webui --log-disable`. Launches on demand when the user clicks **Explain AI** and auto-unloads after `120s` idle (0 MB idle RAM/VRAM). Because `Qwen3-1.7B` is dense (not MoE), every query evaluates all 1.7B weights, so efficiency comes from on-demand execution, compact single-alert prompts, `/no_think`, and bounded `max_tokens = 120`.
  - **Guarded Windows Help Bot (`crates/shell-host/src/bot.rs`):** Every Qwen3 action is parsed into a typed `BotAction` and validated strictly in safe Rust before presentation as an explicit **`✓ Approve / ✕ Cancel`** proposal. Hard-blocks all photo/video extensions & folders, `AppData`, credentials/secrets, executables/scripts, raw shells (`cmd`/`powershell`/`regedit`), path traversal, and OS directories; file deletions use Recycle Bin only (`IFileOperation`). Inline Wi-Fi/Bluetooth tray flyouts (`crates/platform/src/win/network.rs`) and morphic spring panel/window transitions (`bar_host.rs`) complete the live interactive shell.
  - **MoState™ Dynamic Island (`crates/platform/src/win/media.rs`, `sound.rs`):** Top-center obsidian liquid-glass capsule displaying the mini Fire-with-X logo, glowing activity bar, and live WinRT `GlobalSystemMediaTransportControls` media session (YouTube/Spotify/Music + browser-title YouTube upgrade) with inline `Prev` / `Pause-Play` / `Next` controls. Auto-hides whenever an app window is open unless background media is actively playing, a focus timer is running, Qwen3 AI is busy, or its dropdown is open. Ships a pure-Rust synthesized in-memory ~220 ms whoosh PCM WAV played asynchronously via `PlaySoundW` (`SND_MEMORY | SND_ASYNC | SND_NODEFAULT`), with persisted `[mostate]` (`enabled`, `sound`) toggles in Quick Settings and `config.toml`.
  - **Live telemetry vs. queued:** Live now — CPU, RAM, per-PID paths, spikes, sustained RAM climbs, HKCU startup apps, continuous background watch tick (every 10s when closed / 1s when open), persistent alert journal, and guarded loopback Qwen3-1.7B Help Bot. Queued next — live DXGI/PDH GPU, disk, and network counters, per-app resource budgets, stutter correlation timelines, workspace-aware switching, and batch command center.
- **Next Intelligence Roadmap (queued):** Live DXGI/PDH GPU, disk, and network telemetry counters; optional local LLM explainer module behind `MessageBus`; per-app resource budgets; stutter "what changed" correlation timelines; workspace-aware task switching; and batch command center.
