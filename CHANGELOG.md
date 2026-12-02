# Changelog

All notable changes to Tidemark are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Planned
- Authenticode signing via SignPath Foundation / Microsoft Store MSIX submission (`v1.0.0`).
- `winget` package submission (`DTA563.Tidemark`) after signed release verification.
- Graceful user-confirmed window close (`WM_CLOSE`) in `v1.1`.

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
