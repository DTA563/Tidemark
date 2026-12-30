# Tidemark

**Tells you what's slowing your PC down. Never changes anything without asking.**

Tidemark is a lightweight, local-only Windows tray app that watches memory over time and tells you—in one plain sentence—whether an app is steadily leaking memory, and which app it is.

- **Built for clarity:** Replaces raw Task Manager numbers with a calm plain-English pulse, a system `Waterline` chart, and multi-process apps grouped into a single row by executable path and publisher.
- **Read-only and honest in v1:** Tidemark never closes your apps automatically, never bundles a "Clean RAM" button (which only flushes cached pages and hurts responsiveness), and strictly measures memory behavior rather than making vague optimization claims.
- **Light Rust sampler engine:** In v0.1.3 (Windows 11, i5-1135G7 / 8 logical cores / 11.8 GB RAM, `--minimized`, 5 s warmup + 25 s window), `ra-app.exe` measured `0.078%` avg CPU, `37.4 MB` working set, and `14.6 MB` private commit. The hidden WebView2 UI window currently stays resident for instant tray reopen (`507.3 MB` WS / `314.4 MB` private across 6 `msedgewebview2.exe` processes); lazy WebView2 create/destroy is planned for a future release.

---

## Features

- **Pulse Sentence:** One plain-English status line at the top (`"Plenty of room. Nothing is climbing."` or exactly which app is growing in the background).
- **Waterline (`1h` / `6h` / `24h`):** System commit and high-water mark chart with a plain-text summary kept in sync for screen readers.
- **Grouped Process View:** Combines multi-process apps (browsers, IDEs, Electron apps) into one row with `TideSparkline` trends, **Simple** vs **Expert** (`Commit`, `Procs`, `Memory`) toggle, and calm handling of Windows protected processes (`"Windows doesn't let us read this one."`).
- **Sustained Leak Detection:** Runs Theil–Sen slope analysis on private `commit_bytes` rather than volatile working set, filtering out normal foreground work, GC sawtooths, indexing spikes, and sleep/resume refaults via `rules.json` and a 15-trace replay suite.
- **Quiet When You Are:** Pauses alerts when Windows reports fullscreen games, presentation mode, or quiet hours (`SHQueryUserNotificationState`), and lets you **Snooze 24 h** or **Ignore** any app.
- **Deep-Water Instrument UI:** Windows 11 Mica backdrop (`--ink-0` fallback on Windows 10), locally bundled OFL fonts, WCAG 2.1 AA verified glass scrims, `Reduce transparency` toggle, `prefers-reduced-motion`, and Windows High Contrast (`forced-colors`) support.

---

## Privacy: What We Collect — Nothing

Tidemark has **zero accounts, zero analytics, zero telemetry, and zero network requests**.

| Data | Storage Location | Default Retention | Leaves Your Device? |
|---|---|---|---|
| Process names, executable paths, publishers, and memory metrics | Local SQLite (`%LOCALAPPDATA%\Tidemark\data.db`) | 14 days (1–90 days configurable; one-click wipe; CSV export) | **No** |
| App settings & per-app snoozes/ignores | Local SQLite (`%LOCALAPPDATA%\Tidemark\data.db`) | Until deleted or uninstalled | **No** |
| Sanitized panic log (timestamp, panic message, file/line only) | `%LOCALAPPDATA%\Tidemark\crash.log` | 7 days (auto-pruned on startup) | Only if you manually paste it into a bug report |
| Opt-in autostart setting (off by default) | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (`Tidemark`) | Until disabled or uninstalled | **No** |

See [`PRIVACY.md`](PRIVACY.md) for full details and NDPA 2023 alignment.

---

## Installation

### Microsoft Store (Available Now — Recommended)

Install **Tidemark Memory Advisor** directly from the [Microsoft Store](https://apps.microsoft.com/detail/9PLLDZL4ZLJ3) (`9PLLDZL4ZLJ3`) — signed by Microsoft with automatic updates and native silent startup toggle.

### GitHub Releases (Available Now)

Download the latest release from [GitHub Releases](https://github.com/DTA563/Tidemark/releases):

- **Per-user NSIS Installer (`Tidemark_<version>_x64-setup.exe`):** Installs into `%LOCALAPPDATA%\Programs\Tidemark` with no administrator prompt and a standard Windows uninstall entry.
- **Portable Archive (`tidemark-v<version>-windows-x64-portable.zip`):** Extract and run `ra-app.exe` directly with no installer.

Always verify `SHA256SUMS.txt` before running a downloaded binary (see [`SECURITY.md`](SECURITY.md), including the [`Code Signing Policy`](SECURITY.md#code-signing-policy), and [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md) for Windows SmartScreen guidance on early releases).

Official signed Windows releases use free code signing provided by [SignPath.io](https://signpath.io), with a certificate by [SignPath Foundation](https://signpath.org) (pending enrollment; see our [`Code Signing Policy`](SECURITY.md#code-signing-policy)).

### `winget` (Available Now)

```powershell
winget install DTA563.Tidemark
```

- Package ID: `DTA563.Tidemark` (initial acceptance in [`microsoft/winget-pkgs#497319`](https://github.com/microsoft/winget-pkgs/pull/497319); `0.1.3` update tracked in [`microsoft/winget-pkgs#522511`](https://github.com/microsoft/winget-pkgs/pull/522511)).

### Website & Memory Leak Guide

- Landing page: [https://dta563.github.io/Tidemark/](https://dta563.github.io/Tidemark/)
- Plain-English guide & tool comparison: [https://dta563.github.io/Tidemark/guide.html](https://dta563.github.io/Tidemark/guide.html)
- LLM / agent reference: [https://dta563.github.io/Tidemark/llms.txt](https://dta563.github.io/Tidemark/llms.txt)

---

## Building From Source

Requires Windows 10 (22H2) or Windows 11, stable Rust (`rustfmt`, `clippy`), Node.js 22+, and Microsoft Edge WebView2 Runtime.

```powershell
git clone https://github.com/DTA563/Tidemark.git
cd Tidemark

# Generate TypeScript bindings and verify the Rust workspace
cargo test -p ra-core
cargo test --workspace

# Build the UI
npm --prefix ui ci --ignore-scripts
npm --prefix ui run typecheck
npm --prefix ui test
npm --prefix ui run build
node .agents/skills/glass-ui/scripts/contrast.mjs

# Build the desktop app (or run `cargo tauri build` for the NSIS installer)
cargo build --release -p ra-app --features custom-protocol
```

---

## Documentation

### Trust, Legal & Community
- [`PRIVACY.md`](PRIVACY.md) — Plain-language privacy policy & local data inventory
- [`SECURITY.md`](SECURITY.md) — Private vulnerability reporting, Code Signing Policy & artifact verification
- [`KNOWN_ISSUES.md`](KNOWN_ISSUES.md) — SmartScreen, Smart App Control, PPL processes & WebView2 notes
- [`CHANGELOG.md`](CHANGELOG.md) — Release history
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — Contributor setup & engineering rules
- [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) — Contributor Covenant 2.1
- [`LICENSE-MIT`](LICENSE-MIT) & [`LICENSE-APACHE`](LICENSE-APACHE) — Dual `MIT OR Apache-2.0` license

### Engineering & Quality
- [`docs/PRD.md`](docs/PRD.md) — Product requirements & strict non-goals
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — Workspace crates, runtime threads & detection model
- [`docs/DESIGN_SYSTEM.md`](docs/DESIGN_SYSTEM.md) — Deep-water instrument tokens & layering rules
- [`docs/UX_FLOWS.md`](docs/UX_FLOWS.md) — User journeys & screen flows
- [`docs/THREAT_MODEL.md`](docs/THREAT_MODEL.md) — Security posture & STRIDE summary
- [`docs/TESTING.md`](docs/TESTING.md) — Test pyramid, 15-trace replay gate & performance budgets
- [`docs/ACCESSIBILITY.md`](docs/ACCESSIBILITY.md) — WCAG 2.1 AA verification & assistive support
- [`docs/RELEASING.md`](docs/RELEASING.md) — Windows release, signing & Store/winget checklist

### Architecture Decision Records (ADRs)
- [`0001`](docs/adr/0001-tauri-over-electron.md) — Tauri 2 over Electron
- [`0002`](docs/adr/0002-commit-bytes-as-leak-signal.md) — Commit bytes as primary leak signal
- [`0003`](docs/adr/0003-headless-engine-on-demand-window.md) — Headless engine with on-demand WebView2 window
- [`0004`](docs/adr/0004-sqlite-local-only-retention.md) — Local-only SQLite WAL with 14-day tiered retention
- [`0005`](docs/adr/0005-no-auto-kill-no-ram-cleaner.md) — No automatic process killing and no RAM cleaner
- [`0006`](docs/adr/0006-dual-mit-apache-license.md) — Dual MIT OR Apache-2.0 license
- [`0007`](docs/adr/0007-mica-plus-css-glass.md) — Windows 11 Mica plus calibrated CSS glass scrims
- [`0008`](docs/adr/0008-store-first-distribution.md) — Store-first Windows distribution with GitHub Releases & winget

---

Published by **David Abe** · Dual-licensed under [`MIT`](LICENSE-MIT) or [`Apache-2.0`](LICENSE-APACHE).
