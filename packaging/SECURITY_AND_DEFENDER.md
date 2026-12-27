# Security, Microsoft Defender & Packaging Guide

## Why No Software Can Guarantee Zero False Positives Without Signing
Microsoft Defender SmartScreen and ML heuristics score **reputation + code signatures + runtime behavior**. An unsigned, freshly compiled `.exe` can still trigger SmartScreen warnings on first download even when the code is completely clean.

## Structural Fixes Built Into Redemption 2.0
Compared to Smooth v0.5.0, Redemption 2.0 removes the main behavioral triggers:
- **Zero global `WH_KEYBOARD_LL` hook** (no keylogger heuristic; keyboard focus is used only inside the Search panel when opened).
- **Zero `Shell_TrayWnd` spoofing** or 2-second `HWND_TOPMOST` z-order fighting timers.
- **Zero hidden detached watchdog chains** (`--guard` / `--watch` / `--strip`).
- **Zero raw SQLite scraping** of `wpndatabase.db`.
- **Zero self-modifying/self-replacing updater** (future updates require offline Ed25519 signature checks).
- **Passive Task Manager Anomaly Alerts**: Checks only `QueryFullProcessImageNameW` (`PROCESS_QUERY_LIMITED_INFORMATION`), cached per PID while Task Manager is open—zero memory reading, zero injection, zero Defender risk.
- **Standard-user integrity** (`mediumIL`, zero admin rights required for portable execution, `HKCU\...\Run\RedemptionShell` autostart toggle, `IFileOperation` for safe file management, and DPAPI encryption for sensitive local data).

## Release Steps to Prevent Defender / SmartScreen Warnings
1. **Sign with Authenticode** (OV/EV certificate or **Azure Trusted Signing**) using `packaging\sign-release.ps1`.
2. **Optional `setup.exe`**: Compile `packaging\redemption.iss` with Inno Setup (`iscc packaging\redemption.iss`) and sign the resulting `Redemption-2.0-Setup.exe`.
3. **Optional MSIX Sparse Package**: Use `packaging\AppxManifest.xml` to grant clean Windows 11 package identity and enable native event-driven `UserNotificationListener` push events.
4. **Submit False Positives**: If Defender flags any newly built release, submit the signed binary directly to **Microsoft Security Intelligence** (`https://www.microsoft.com/en-us/wdsi/filesubmission`) before distributing publicly.
5. **Reproducible Checksums**: Publish SHA-256 hashes alongside detached Ed25519 signatures so users never rely solely on the release host's JSON metadata.
