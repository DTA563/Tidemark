# Changelog

All notable changes to Tidemark are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Planned
- Authenticode signing via SignPath Foundation (`v1.0.0`).
- `winget` package submission (`DTA563.Tidemark`) updates after signed release verification.
- Graceful user-confirmed window close (`WM_CLOSE`) in `v1.1`.

## [0.1.3] - 2026-12-27

### Added
- **1-Hour Growth Deltas, Personal Baselines & Startup Impact (`ra-core`, `ra-store`, `ra-platform`, `ra-app`, `ui`):**
  - Added compact 1-hour commit growth delta (`· +450 MB` / `· -140 MB`) right next to each app's trend badge in the Home table.
  - Added `"Compared to your normal"` personal baseline readout on `AppDetailView` using 3–14 days of median commit history from local SQLite.
  - Added collapsible `Startup impact` panel on Home inspecting standard-user startup entries (`HKCU\Run`, `HKLM\Run`, and Startup folder) matched to live running processes.
- **Anonymized Diagnostics Export, Quiet Alert Chime & Weekly Summary (`ra-platform`, `ra-app`, `ui`):**
  - Added `Export diagnostics` button in Settings → Data backed by native `IFileSaveDialog`, producing a scrubbed report (version, OS, config, memory totals, app basenames, and redacted `crash.log` tail — zero paths or usernames).
  - Added opt-in (off by default) `Quiet alert sound` (`MessageBeep` for high-confidence leak alerts) and `Weekly local summary` calm digest toast, both respecting quiet/fullscreen mode.
- **Living Instrument Motion & Stand-Out UX (`ra-core`, `ra-app`, `ui`):**
  - Replaced synthetic sparklines with bounded 12-point real commit history ring buffers seeded from local SQLite.
  - Added interactive pointer & keyboard chart scrubbing crosshairs (`ArrowLeft` / `ArrowRight` / `Esc`) on `Waterline` and `AppDetailView`.
  - Added `Commit limit advisor` explaining Windows "Out of memory" squeezes when commit exceeds 85% while physical RAM remains free.
  - Added instant app search filter, sort selector (`Memory` / `Commit` / `Climbing`), and privacy-safe one-click `"Copy summary"` Markdown snapshots.
  - Added GPU-composited living animations (porthole flowing water wave, live status pulse, Waterline crest glint, beacon bob, marching learning sparklines, sliding nav rail pill, and 320 ms numeric tweening) — automatically paused when unfocused, hidden, or under `prefers-reduced-motion`.
- **SEO / GEO / AEO & Trust Surface (`site`, `.github/workflows/pages.yml`, `README.md`):**
  - Added GitHub Pages deployment workflow for `site/`, `llms.txt`, `llms-full.txt`, `.well-known/security.txt`, `guide.html` (answer-first guide + 5-tool comparison table), `og-card.png` (1200×630), refreshed UI screenshots, Microsoft Store primary CTA (`9PLLDZL4ZLJ3`), and measured live footprint receipts.

### Fixed
- **Silent MSIX Startup (`packaging/msix/AppxManifest.xml`, `ra-platform`, `ra-app`):**
  - Added `uap10:Parameters="--minimized"` to `<desktop:Extension Category="windows.startupTask">`, isolated WinRT `StartupTask` & `GetActivatedEventArgs()` onto dedicated MTA worker threads, evaluated `start_minimized` before `SingleInstanceGuard` so duplicate silent launches never unhide the window, and cleared stale `HKCU\Run\Tidemark` entries when packaged.
- **Pinned Title Bar & Settings Reliability (`ra-app`, `ui`):**
  - Locked app shell to `h-screen overflow-hidden` so `TitleBar` stays pinned at top during scroll with a sticky desktop nav rail.
  - Wired native `set_effects(None)` / `MicaDark` for `Reduce transparency`, stronger solid high-contrast CSS, native `IFileSaveDialog` CSV export (`export_csv_file`), immediate retention pruning and sensitivity re-evaluation inside `Engine::set_settings`, `settingsVersionRef` stale-fetch guard, `formatIpcError` string-error handling, and debounced retention saves flushed on blur/Enter/unmount.

## [0.1.2] - 2026-12-21

### Fixed
- **Microsoft Store MSIX Embedded UI (`ra-app`, `scripts`):**
  - Enabled Tauri's `custom-protocol` feature (`custom-protocol = ["tauri/custom-protocol"]`) in `crates/ra-app/Cargo.toml` so plain `cargo build --release -p ra-app --features custom-protocol` embeds `ui/dist` instead of booting in dev mode pointing WebView2 at `http://localhost:1420`.
  - Added a compile-time `build.rs` guard that refuses `release` builds of `ra-app` without `custom-protocol` enabled.
  - Added a pre-pack binary verification check in `scripts/build-msix.ps1` that refuses to package any `ra-app.exe` missing embedded Vite assets (`assets/index-*.js`).
  - Updated `README.md` release build instructions to include `--features custom-protocol`.

## [0.1.1] - 2026-12-21

### Added
- **Silent MSIX Startup & Background Leak Toasts (`ra-platform`, `ra-app`, `ui`):**
  - Declared `windows.startupTask` (`TidemarkStartupTask`, `Enabled="false"`) in `AppxManifest.xml` with WinRT `StartupTask` autostart routing for packaged Microsoft Store installs.
  - Added `is_startup_task_activation()` (`Windows.ApplicationModel.AppInstance::GetActivatedEventArgs()` checking `ActivationKind::StartupTask`) so Store sign-in launches boot silently to the tray with zero window flash.
  - Added native Windows Toast notifications (`Windows.UI.Notifications`) when leaks fire while running hidden in the tray, respecting `is_quiet_or_fullscreen()`, deduplicating active alert IDs, and opening/focusing Tidemark on click.
  - Updated first-run onboarding default to `Start silently with Windows` (ON by default, opt-out anytime in onboarding, Settings, or Windows Startup Apps).
- **Windows OS Integration & Single-Instance Lock (`ra-platform`, `ra-app`):**
  - Added `PowerSessionMonitor` (hidden `WS_OVERLAPPED` top-level window handling `WM_POWERBROADCAST` and `WM_WTSSESSION_CHANGE`, dropping 2 warmup samples on resume/unlock).
  - Added `SingleInstanceGuard` + `focus_existing_window("Tidemark")` so launching a second instance brings the existing window forward.
- **Deep-Water Instrument UI Animations (`ui`):**
  - Added subtle GPU-compositor CSS/SVG animations (`view-enter`, `overlay-*`, `waterline-draw`, `tide-beacon-ring`, `brand-alert-glow`, `row-enter`, `btn-tactile`) that pause automatically when the window is unfocused or under `prefers-reduced-motion`.

### Fixed
- **Core Leak Detection & SQLite Store (`ra-core`, `ra-store`):**
  - Introduced typed `SnoozeMode` enum (`"snoozed"` / `"ignored"`), fixed backward clock-skew cooldown lock, preserved `gap_before_window` post-sleep warmup detection across `window_start`, fixed short-tail `second_half_growth`, wired `trough_recovery_tolerance_ratio`, switched timestamp deltas to `i128`, stabilized active `LeakAlert.id`, added `RuleSet` bounds validation, and normalized `\\?\UNC\` paths.
  - Migrated SQLite schema `v1 -> v2`, configured `PRAGMA busy_timeout=5000` before `WAL`, used `TransactionBehavior::Immediate`, fixed aligned `apply_retention` buckets without re-averaging, added `wal_checkpoint(TRUNCATE)` on wipe, pruned orphaned rows, and neutralized spreadsheet formula prefixes in CSV exports.
- **Tray, IPC, Accessibility & Dependencies (`ra-app`, `ui`, `site`):**
  - Auto-resolved active alerts on app exit/recovery, synchronized sampling and wipe with `writer_gate`/`wipe_epoch`, distinguished `TrayVisualMode` (`Healthy` / `HighMemory` / `LeakAlert`), replaced deprecated `AtomicU8::fetch_update` with `compare_exchange_weak`, and updated `serde_json` to `1.0.157` (`RUSTSEC-2026-0649`, `RUSTSEC-2026-0650`, `RUSTSEC-2026-0659`).
  - Eliminated 5 s `Waterline` skeleton flicker, paused polling when hidden, preserved `onboardingCompleted` on wipe, fixed `SettingsView` retention draft validation, added `Dialog`/`TrayFlyout` focus restoration and `Segmented` roving focus, added High Contrast toggle/SVG rules, and fixed `site/` anchor `scroll-margin-top` and license metadata.

## [0.1.0] - 2026-12-02

Initial feature-complete MVP covering Milestones M0 through M5.

### Added
- **M0–M1 — Core Domain & Leak Engine (`ra-core`):**
  - Pure-Rust domain models (`Pulse`, `AppGroup`, `LeakAlert`, `SystemHistory`, `AppHistory`, `AppSettings`, `SnoozedApp`, `Sensitivity`) with `ts-rs` TypeScript binding generation (`ui/src/bindings/`).
  - App grouping by normalized executable path and publisher, plus a built-in protected system process list (`System`, `Registry`, `Memory Compression`, `smss`, `csrss`, `wininit`, `winlogon`, `services`, `lsass`, `svchost`, `dwm`, `explorer`, `MsMpEng`).
  - Theil–Sen slope estimator on `commit_bytes` configured via embedded `rules.json` (requiring sustained monotonicity `>= 80%`, growth floor, non-recovery, and background activity weighting), with legitimate-growth profiles for browsers, IDEs, games, and media editors.
- **M2 — Windows Platform & Local Storage (`ra-platform`, `ra-store`):**
  - Least-privilege Windows memory sampling via `GetPerformanceInfo`, `GetProcessMemoryInfo` (`PROCESS_MEMORY_COUNTERS_EX2` / `EX` fallback), `GetForegroundWindow`, and `GetFileVersionInfoW` using `PROCESS_QUERY_LIMITED_INFORMATION` handles only (`AccessLevel::Limited` for PPL/elevated processes).
  - Fullscreen/quiet-mode detection via `SHQueryUserNotificationState` (`is_quiet_or_fullscreen()`).
  - Opt-in per-user autostart helpers targeting `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (`"<exe>" --minimized`) with RAII handle cleanup.
  - Local SQLite WAL persistence (`%LOCALAPPDATA%\Tidemark\data.db`, `SCHEMA_VERSION = 1`) with 10 s / 1-min / 5-min tiered retention rollups, configurable 1–90 day retention (14-day default), CSV export, and one-click full wipe.
- **M3 — Calibration & Headless Tray Engine (`ra-app`, `tools/leaky`, `fixtures/traces/`):**
  - Headless background sampler thread (`10 s` tick, `60 s` batched SQLite flush and rule evaluation) with on-demand Tauri 2 window lifecycle and close-to-tray behavior.
  - System tray menu (`Open Tidemark`, `Pause 1 h` / `Resume`, `Quit`) and `--minimized` startup flag.
  - Controlled leak calibration tool (`tools/leaky`) and 15 recorded/adversarial CSV trace fixtures achieving `1.00` precision and `1.00` recall in `crates/ra-core/tests/trace_replay.rs`.
- **M4 — Deep-Water Instrument UI & Accessibility (`ui/`):**
  - Custom frameless titlebar with Windows 11 Mica (`micaDark`), local OFL variable fonts (`Bricolage Grotesque`, `JetBrains Mono` with `tabular-nums`), and `lucide-react` icons.
  - `PulseSentence`, `Waterline` (`1h` / `6h` / `24h` chart + dashed high-water mark + synced plain-text summary), grouped process list (`Top 5` / `Show all`, Simple vs Expert columns, `TideSparkline`), `AppDetailView`, `AdvicePanel`, `AlertToast`, `TrayFlyout`, `OnboardingModal`, and 4-section `SettingsView`.
  - WCAG 2.1 AA contrast verified via `.agents/skills/glass-ui/scripts/contrast.mjs` (`--glass-1` `0.82` / `--glass-2` `0.90`, `0` failing pairs), `Reduce transparency`, `prefers-reduced-motion`, `forced-colors`, and a 64-test Playwright + `@axe-core/playwright` suite (`0` critical/serious violations).
- **M5 — Trust, Packaging, Release & Documentation:**
  - Dual `MIT OR Apache-2.0` licensing (`LICENSE-MIT`, `LICENSE-APACHE`), `PRIVACY.md` (with NDPA 2023 alignment), `SECURITY.md`, `KNOWN_ISSUES.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, GitHub issue/PR templates, `docs/TESTING.md`, `docs/ACCESSIBILITY.md`, `docs/RELEASING.md`, and ADRs `0001`–`0008`.
  - Sanitized local panic logging (`%LOCALAPPDATA%\Tidemark\crash.log`, 7-day pruning), per-user NSIS bundle metadata, `cargo-deny` supply-chain checks, draft release workflow with CycloneDX SBOM + `SHA256SUMS.txt` + build provenance attestation, WinGet/MSIX manifest templates, and static zero-cookie landing site (`site/`).
