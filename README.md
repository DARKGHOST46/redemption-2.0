<p align="center">
  <img src="packaging/assets/redemption-logo.svg" width="96" height="96" alt="Redemption 3.0 Squircle Azure Mini-Door logo" />
</p>

<h1 align="center">Redemption 3.0</h1>

<p align="center">
  <strong>Solid Matte Obsidian continuous Windows 11/10 shell built in safe Rust — with a reactive azure-blue gradient outline, Hidden Tray Icons (`^`), Sound controls, isolated system watcher, and optional local Qwen3-1.7B AI.</strong>
</p>

<p align="center">
  <a href="https://darkghost46.github.io/redemption-2.0/"><strong>Live Landing Page</strong></a> ·
  <a href="https://github.com/DARKGHOST46/redemption-2.0/releases/tag/v2.0.0"><strong>Download v2.0.0</strong></a> ·
  <a href="ARCHITECTURE.md"><strong>Architecture</strong></a> ·
  <a href="packaging/SECURITY_AND_DEFENDER.md"><strong>Security &amp; Defender</strong></a>
</p>

<p align="center">
  <img alt="Beta" src="https://img.shields.io/badge/Status-BETA-ffb020" />
  <img alt="Rust 2024" src="https://img.shields.io/badge/Rust-Edition%202024-orange?logo=rust" />
  <img alt="Windows 11" src="https://img.shields.io/badge/Windows-11%20x64-0078D4?logo=windows" />
  <img alt="Unsafe Guard" src="https://img.shields.io/badge/Upper%20Crates-forbid(unsafe__code)-2ea043" />
  <img alt="Local AI" src="https://img.shields.io/badge/Local%20AI-Qwen3--1.7B%20Q4__K__M-ff7315" />
  <img alt="License" src="https://img.shields.io/badge/License-MIT%20%7C%20Apache--2.0-blue" />
</p>

> **BETA Notice:** Redemption 2.0 is actively evolving. Features include the **Option A — Matte Obsidian** solid continuous bar (`#0F1117`, zero glass, reactive `#005A9E → #0078D4 → #38BDF8 → #5CC8FF` azure gradient outline), geometric **ajar Mini-Door** Start logo, **Diamond Node** AI icon, **3×3 Grid** All Apps (A–Z) button, **Hidden Tray Icons (`^`)** flyout (Windows Security / Defender, Steam, Epic Games Launcher, Discord, Spotify, and more as miniature icons), **Sound & Volume** controls (Mute, −10%, +10%, SFX toggle, Windows Sound Mixer), **desktop-icon-safe taskbar hiding** (never mutates `ABM_SETSTATE` / work area), **French & Arabic (RTL)** localization with a mini `EN`/`FR`/`AR` switcher, MoState™ Dynamic Island, live connected/detected Wi-Fi &amp; Bluetooth flyouts, universal vertical scrolling, Turn Off / Restart / Hibernate power controls with custom shutdown timer, customizable user profile, optional toggleable Visi side companion, and offline Qwen3-1.7B Live Chat.
>
> **Windows Compatibility:** Desktop-icon-safe coexistence and runtime-resolved DPI/monitor APIs support Windows 7/8.1/10/11 loader safety (`SetProcessDpiAwarenessContext` → `SetProcessDpiAwareness` → `SetProcessDPIAware`). The hardware compositor (`DirectComposition` + `Windows.UI.Composition`) targets **Windows 10 1803+ and Windows 11 x64**.

---

## Visual UI Gallery

All previews below are exported directly from Redemption 2.0's real Direct2D/DirectWrite GPU renderer (`Redemption.exe --export-previews`).

<p align="center">
  <img src="docs/assets/preview-fr.png" width="94%" alt="Continuous liquid-glass dock bar with French UI and the mini FR language button" /><br />
  <sub><strong>Continuous Dock Bar + French (FR)</strong> — the bar is now <strong>one unified liquid-glass capsule</strong> with flush segments and hairline dividers instead of separate islands. The mini <code>EN</code>/<code>FR</code>/<code>AR</code> button cycles the whole UI language instantly (persisted in <code>config.toml</code>).</sub>
</p>

<p align="center">
  <img src="docs/assets/preview-ar.png" width="94%" alt="Arabic right-to-left UI with the mini AR language button" /><br />
  <sub><strong>Arabic (AR) with true Right-to-Left layout</strong> — DirectWrite <code>RIGHT_TO_LEFT</code> reading direction, mirrored row titles/badges and right-aligned headers, with full Arabic bundles for the bar, Start Hub, Task Manager, Explorer, Power, Profile, Wi-Fi/Bluetooth &amp; Qwen3 chat (English fallback for any untranslated key).</sub>
</p>

<p align="center">
  <img src="docs/assets/preview-all-apps.png" width="94%" alt="All Apps A-Z drawer with Fire-with-A button, scrollbar, and Zing SFX" /><br />
  <sub><strong>Fire-with-A Mini Squircle + All Apps (A–Z) + Vertical Scrollbar</strong> — universal Windows app launcher combining <code>FOLDERID_AppsFolder</code> (built-in Windows &amp; Microsoft Store/MSIX apps), Start Menu shortcuts, and Registry <code>App Paths</code> — sorted strictly A–Z with live filtering, real native/Store icons, mouse wheel/touchpad/clickable liquid-glass scrollbar navigation, and a pure-Rust synthesized <strong>Zing SFX</strong>.</sub>
</p>

<p align="center">
  <img src="docs/assets/preview-power.png" width="94%" alt="Power Options panel with Turn Off, Restart, Hibernate, Custom Shutdown Timer, and optional Visi side companion" /><br />
  <sub><strong>Power Options, Custom Shutdown Timer &amp; Optional Visi Companion</strong> — native Win32 <strong>Turn Off</strong>, <strong>Restart</strong>, and <strong>Hibernate</strong> controls (1-click confirmation guard + automatic taskbar restore), quick <code>15m/30m</code> &amp; customizable <code>5m–720m</code> shutdown timer, customizable user profile (picture + name), and the toggleable floating <strong>Visi</strong> emotional side companion reacting live to AI/watcher/media state.</sub>
</p>

<p align="center">
  <img src="docs/assets/preview-mostate.png" width="94%" alt="MoState™ Dynamic Island with YouTube media controls and mini Fire-with-X logo" /><br />
  <sub><strong>MoState™ Top-Center Dynamic Island</strong> — mini Fire-with-X logo + glowing activity bar, live YouTube/Spotify/Media tracking via Windows SMTC, inline <code>Prev / Pause / Next</code> controls, subtle synthesized <strong>Whoosh SFX</strong>, and smart auto-hide when an app is open with no background playback.</sub>
</p>

<p align="center">
  <img src="docs/assets/preview-qwen-chat.png" width="94%" alt="Qwen3 Windows Help Bot with direct Steam, file, picture viewer, and Word .docx support" /><br />
  <sub><strong>Fire-with-Q Mini Squircle + Direct Windows Help Bot</strong> — click the flame-with-Q icon beside Start to chat offline with Qwen3-1.7B or execute instant file tasks: locate Steam/apps, open folders &amp; pictures in Windows Photos, read/write text files, and create/read/modify Word <code>.docx</code> documents with zero confirmation prompts. Raw shells, OS system writes, executables, and credentials/secrets stay hard-blocked in Rust (note: <code>Qwen3-1.7B</code> is text-only, so it opens pictures for viewing rather than analyzing pixels).</sub>
</p>

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/assets/preview-intelligence.png" alt="System Intelligence Center with Qwen3-1.7B AI" /><br />
      <sub><strong>System Intelligence Center + Qwen3 AI</strong> — live CPU/RAM sparklines, Impact scores, leak/spike detection, Startup Audit, Smart Optimize &amp; Explain AI.</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/assets/preview-explorer.png" alt="This PC File Explorer" /><br />
      <sub><strong>This PC File Explorer</strong> — Windows Explorer-style drive cards with capacity bars (turns red ≥ 88%) and quick folders.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/assets/preview-hidden-tray.png" alt="Dedicated Hidden Tray Icons flyout" /><br />
      <sub><strong>Hidden Tray Icons (<code>^</code>)</strong> — dedicated bar chevron opening miniature clickable icons for <strong>Windows Security / Defender</strong>, <strong>Steam</strong>, <strong>Epic Games</strong>, Discord, Spotify, and OneDrive.</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/assets/preview-sound.png" alt="Dedicated Sound and Volume flyout" /><br />
      <sub><strong>Sound &amp; Volume Flyout</strong> — dedicated bar speaker button with <strong>Mute / Unmute</strong>, <strong>−10%</strong>, <strong>+10%</strong>, UI SFX toggle, and Windows Sound Mixer.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/assets/preview-tray.png" alt="System Tray and Quick Settings" /><br />
      <sub><strong>System Tray &amp; Quick Settings</strong> — solid Matte Obsidian panel (dark mode enforced, zero glass), balanced Wi-Fi &amp; Bluetooth bar pair, running apps, <strong>MoState™</strong>, <strong>Power</strong>, and <strong>Replace Taskbar</strong>.</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/assets/preview-wifi.png" alt="Inline Wi-Fi Mini Flyout" /><br />
      <sub><strong>Inline Wi-Fi &amp; Bluetooth Flyouts</strong> — switch cleanly inline inside the tray (falls back transparently to saved profiles if Windows Location is off).</sub>
    </td>
  </tr>
  <tr>
    <td width="100%" colspan="2" align="center">
      <img src="docs/assets/preview-orb.png" width="72%" alt="44x44 Auto-Collapse Fire-with-X Orb" /><br />
      <sub><strong>Auto-Collapse 44×44 Fire-with-X Orb</strong> — glides to the edge whenever an app is open (and hides <code>MoState™</code> unless background media is playing) so immersive work stays unobstructed.</sub>
    </td>
  </tr>
</table>

---

## Key Features

- **8-Stage Physically Inspired Thick Glass:** Dual-layer SDF shadow, underside thickness bevel lip, 3-stop tint over Windows 11 `HostBackdrop + GaussianBlur(24) + Saturation`, internal ambient occlusion, caustic top sheen, chromatic edge dispersion glint, anti-banding micro-grain, and machined triple-rim specular bevel. Renders offscreen in **~9.9 ms** on hardware DirectComposition.
- **Icon-Only Apps Dock & Futuristic Icon Controls:** Displays up to 8 open applications as compact `34 × 34` icon-only squircle tiles (extracting live native Windows icons with crisp Direct2D vector fallbacks for Chrome, VS Code, Terminal, Steam, Edge, Spotify, and Explorer) and replaces wordy media/navigation labels with luminous vector icons (`Prev`, `Pause/Play`, `Next`, `Sound`, `Back`, `Up`, `Close`, `Drives`, `Wi-Fi`, `Bluetooth`, `Send`, `Spark`).
- **MoState™ Top-Center Dynamic Island (Toggleable Option + Whoosh SFX):** Adaptive obsidian liquid-glass capsule featuring the mini **Fire-with-X** logo and live accent bar. Tracks **YouTube** (including Chrome/Edge/Brave/Firefox tabs), **Spotify**, and system media via WinRT `GlobalSystemMediaTransportControls` with icon-only inline playback controls, focus timers, Qwen3 AI status, and watcher alerts. **Smart visibility:** hides automatically when an app window is open and reappears on the Desktop or whenever media plays in the background. Includes a pure-Rust synthesized in-memory **Whoosh SFX** (~220 ms PCM WAV via `PlaySoundW`, zero external audio files) and persistent **MoState™ Island** + **Whoosh SFX** toggles in Quick Settings (`[mostate]` in `config.toml`).
- **Fire-with-A Mini Squircle & All Apps (A–Z) + Zing SFX:** Dedicated `48 × 48` glowing flame-with-**A** button beside Start &amp; Qwen3 opens a universal, strictly alphabetical **All Apps (A–Z)** drawer merging `FOLDERID_AppsFolder` (Windows &amp; Microsoft Store/MSIX apps), Start Menu `.lnk` shortcuts, and Registry `App Paths` (**264 installed apps** detected on the reference PC) — with lazy native/Store icon extraction (`IShellItemImageFactory`), live type-to-filter search, pagination, and a pure-Rust synthesized crystalline **Zing SFX** (~165 ms PCM WAV via `PlaySoundW`).
- **Auto-Collapsing Fire-with-X Side Orb:** With `auto_hide` enabled, opening apps smoothly clears the bottom strip and reveals a crisp `44 × 44` circular logo orb. Click to expand the 9-island bar anytime.
- **Fire-with-Q Mini Squircle & Direct Windows Help Bot:** Dedicated `48 × 48` glowing flame-with-**Q** button beside Start opens a multi-turn offline live chat & Windows Help Bot (`Qwen3-1.7B Q4_K_M`, `127.0.0.1:18421`, `--ctx-size 2048`, `/no_think`, `120s` idle auto-unload) backed by a deterministic Rust intent router (`detect_direct_intent`) so direct commands execute **immediately with zero LLM formatting flakiness and zero confirmation prompts**: locating Steam/app/file folders, opening files & pictures in default Windows viewers, reading `.txt`/`.docx` documents, writing/appending text files, and creating/modifying Word `.docx` files via pure safe-Rust OOXML (`docx.rs` + `miniz_oxide`). `RecycleFile`/`DisableStartup` keep a 1-click guard, and **raw shells (`cmd`/`powershell`/`regedit`), OS system writes, executables, and secrets/credentials (`.ssh`, `.env`, keys, passwords)** remain hard-blocked in Rust.
- **Morphic Spring Animations, Ping Ripples & Live Wi-Fi/Bluetooth Flyouts:** Switching panels, windows, and inline tray views (`Wi-Fi`, `Bluetooth`, `Overview`) plays GPU-accelerated spring `Scale`, `Offset`, `Opacity`, and expanding concentric **squircle ping ripple** animations with pure-Rust synthesized **whoosh + ping SFX** (respecting `reduced_motion` and the `Whoosh SFX` toggle). Wi-Fi shows your **currently connected** network first (using `Get-NetConnectionProfile` fallback when Location blocks `netsh wlan`) followed by actively detected nearby networks — never dumping disconnected saved profiles; Bluetooth uses Win32 `BluetoothFindFirstDevice` with background inquiry scanning to show **Connected**, **Available** (discovered nearby), and **Paired** devices.
- **System Tray (`^`, Wi-Fi, Bluetooth):** Clean miniature Direct2D status icons opening live running app controls plus allowlisted `ms-settings:network-wifi` and `ms-settings:bluetooth` actions.
- **Windows Explorer-Style `::ThisPC`:** Front view starts at live drives (`C:`, `D:`, `E:`, removable drives) with capacity bars, quick folders, and a paginated 4×3 visual tile grid backed by `IFileOperation`.
- **System Intelligence Center:** Impact scoring (`0..=100`), CPU/RAM spike explanations, sustained memory-leak watch (`≥ 4` strictly climbing samples, `+24 MiB`), HKCU Startup App analyzer with backed-up safe disable, risk tiers (`Safe` / `Caution` / `Protected`), and one-click **Smart Optimize** (`%LOCALAPPDATA%\Temp` stale files > 24h, never auto-kills critical services).
- **Local-First Weather & Keyboard-First Search:** Offline cached weather (`weather.json`) with opt-in TLS `WinHTTP` refresh to Open-Meteo, plus fuzzy Start Menu launcher with built-in inline calculator and direct **Redemption Qwen3 AI** command.
- **Continuous Dock Bar (default):** The bar is a single unified liquid-glass capsule (`BarLayout::Continuous`) — flush segments, hairline dividers, one shared glass surface with inset hover/active highlights. Quick Settings → `Layout` still cycles `Continuous` → `Floating` → `Full Width` → `Left Aligned`.
- **English / Français / العربية (RTL):** Mini `EN`/`FR`/`AR` button on the bar and a `Language` toggle in Quick Settings. Arabic switches DirectWrite to right-to-left reading direction with mirrored alignment. Bundles live in `crates/core/src/i18n.rs` (`Translator`, `cycle_locale`, English fallback).
- **Smooth Vertical Scrolling Everywhere:** Mouse wheel + Precision Touchpad delta accumulation, `PageUp`/`PageDown`/`ArrowUp`/`ArrowDown`, and a slim clickable right-edge liquid-glass scrollbar across **File Explorer** (folder tiles &amp; `::ThisPC` drives), **All Apps (A–Z)**, **Qwen3 Live Chat** history, **System Intelligence Center** (up to 40 ranked processes + startup items), **Quick Settings** (running windows, Wi-Fi &amp; Bluetooth flyouts), and **Start Hub** search results.
- **Power Controls &amp; Custom Shutdown Timer:** Dedicated **Turn Off**, **Restart**, and **Hibernate** actions in **Start Hub**, **Quick Settings → Power Options**, and Start Search — using native Win32 `ExitWindowsEx` + `SetSuspendState` + `AdjustTokenPrivileges(SeShutdownPrivilege)` (zero `shutdown.exe`/shell spawns), 1-click anti-misclick confirmation, automatic taskbar restoration, and a live ticking `15m`/`30m`/custom (`5m–720m`) shutdown timer.
- **Customizable User Profile &amp; Optional Visi Companion:** Set your own display name and avatar image (`IFileOpenDialog` PNG/JPG/WebP picker rendered as a crisp circular header portrait on **Start Hub** &amp; **Quick Settings → Profile**, stored in `config.toml`). Toggle the floating `44 × 44` right-edge **Visi** emotional side companion (`Calm`, `Happy`, `Thinking`, `Alert`, `Blink`, `Sleepy`) on or off anytime; clicking Visi opens Qwen3 Live Chat.
- **Portable & Defender-Safe:** Runs directly with zero installer (`Redemption-2.0.exe`, **2.15 MiB** stripped, zero packers/UPX), optional **Run with Windows** checkmark (`HKCU\...\Run\RedemptionShell`), and panic/drop-safe automatic native taskbar restoration (`--restore`).

---

## Strict Architecture: Independent Watcher vs. Local Qwen3 AI

Redemption 2.0 enforces strict module boundaries across **10 Rust crates** using `IsolatedState<T>` containers and a schema-validated `MessageBus<BarAction>` (`BUS_SCHEMA_VERSION = 1`). No upper UI crate contains `unsafe` code (`#![forbid(unsafe_code)]`).

```text
┌──────────────────────────────┐       bounded queue (128 max)       ┌───────────────────────────────┐
│  ModuleId::TaskManager       │  ───────────────────────────────►  │  ModuleId::Assistant          │
│  Deterministic Rust Watcher  │   + 512 KiB rotating JSONL journal  │  Local Qwen3-1.7B Explainer   │
│  • Always watching (10s/1s)  │     (%LOCALAPPDATA%\Redemption\     │  • 127.0.0.1:18421 loopback   │
│  • Spikes, leaks, hogs       │      alert-journal.jsonl)           │  • On-demand (--ctx 1024)     │
│  • Startup & path safety     │                                     │  • Auto-unloads after 120s    │
└──────────────────────────────┘                                     └───────────────────────────────┘
```

- **Observation never depends on AI availability:** Even if the LLM is uninstalled, unloaded, crashed, or unresponsive, the Rust telemetry watcher keeps observing, detecting, warning, and persisting events to `alert-journal.jsonl`.
- **No real-time retraining:** `Qwen3-1.7B` (`Q4_K_M`, dense 1.7B model, Apache-2.0) **interprets and explains** alerts already detected by Rust using `/no_think` and `max_tokens = 120`. Because it is dense (not MoE), efficiency comes from **on-demand startup** and **120s idle auto-unload (`0 MB` idle RAM/VRAM)**.
- **Transparent telemetry status:** Live today — **CPU, RAM, per-PID paths, spikes, sustained RAM climbs, drives, and HKCU startup apps**. Queued next — live **DXGI/PDH GPU, disk, and network** counters, resource budgets, and stutter correlation timelines.

---

## Quick Start (Portable + Local Qwen3 AI)

1. Download **`Redemption-2.0.exe`** (and optionally `redemption-llama-vulkan-trimmed-b13735.zip` + `setup-ai.ps1`) from **[Releases → v2.0.0](https://github.com/DARKGHOST46/redemption-2.0/releases/tag/v2.0.0)**.
2. Run **`Redemption-2.0.exe`** directly — the shell replaces the taskbar safely (restores automatically on exit/crash), or pass `--try` for side-by-side mode.
3. To enable offline **Qwen3-1.7B AI** alert explanations (stored externally under `%LOCALAPPDATA%\Redemption\ai\` so the `.exe` stays tiny):

```powershell
# Downloads & SHA-256 verifies llama.cpp b13735 Vulkan (trimmed to 62 MB) + Qwen3-1.7B Q4_K_M (1.28 GB, Apache-2.0)
powershell -ExecutionPolicy Bypass -File .\packaging\setup-ai.ps1
.\Redemption-2.0.exe --ai-status
```

### Build from Source

```powershell
git clone https://github.com/DARKGHOST46/redemption-2.0.git
cd redemption-2.0
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p velvet-shell-host --bin Redemption
```

## CLI Flags

| Flag | Description |
| --- | --- |
| *(none)* / `--replace` | Replace Windows taskbar with Redemption 2.0 (auto-restores on exit/panic) |
| `--try [--duration secs]` | Safe side-by-side mode beside Windows taskbar |
| `--apps` | Launch with Fire-with-A All Apps (A–Z) drawer open |
| `--chat` | Launch with Qwen3 Live Chat window open |
| `--taskmgr` / `--explorer` / `--search` / `--weather` | Open directly to that squircle panel |
| `--ai-status` | Verify installed `Qwen3-1.7B-Q4_K_M.gguf` + `llama-server.exe` status & pinned SHA-256 |
| `--probe` | Inspect monitors, windows, drives, DPAPI, backdrop mode, and Direct2D render time |
| `--export-previews <dir> [w] [h]` | Render real Direct2D/DirectWrite BGRA UI previews (default `1280x640`, supports `1920x1080`) |
| `--restore` | Restore native Windows taskbar visibility |
| `--self-check` | Verify pure domain crates offline |

## Licenses

Redemption 2.0 is dual-licensed under **MIT OR Apache-2.0** ([LICENSE](LICENSE)). Third-party AI runtime & model licenses are documented in [packaging/ai/THIRD_PARTY_LICENSES.md](packaging/ai/THIRD_PARTY_LICENSES.md).
