# Testing Strategy & Quality Gates

Tidemark verifies correctness, leak-rule precision/recall, accessibility, and Windows trust through a multi-layer test pyramid.

---

## 1. Test Pyramid

| Layer | Scope | Tools & Location |
|---|---|---|
| **Rust unit & integration** | Domain models, Theil–Sen slope math, grouping, retention rollups, settings validation, Win32 helpers, IPC commands | `cargo test --workspace` (`crates/ra-core`, `ra-platform`, `ra-store`, `ra-app`, `tools/leaky`) |
| **15-trace deterministic replay** | Recorded & adversarial CSV memory traces validating leak rules without false positives | `crates/ra-core/tests/trace_replay.rs` + `fixtures/traces/*.csv` |
| **UI unit & component** | Onboarding, Waterline, Show all, Simple/Expert toggle, AppDetailView, Settings, Reduce transparency, Delete dialog, mock IPC | `npm --prefix ui test` (`ui/src/App.test.ts`, Vitest + Testing Library + jsdom) |
| **WCAG glass contrast gate** | Exact RGBA compositing of `--glass-1` (`0.82`) and `--glass-2` (`0.90`) against `--ink-0` and `#FFFFFF` | `node .agents/skills/glass-ui/scripts/contrast.mjs` |
| **UI E2E & accessibility** | Full flows, keyboard Tab/Esc, `>= 32x32 px` targets, `forced-colors`, `prefers-reduced-motion`, DPI scaling, `@axe-core/playwright` | `npx --prefix ui playwright test` (64 tests in `ui/e2e/tidemark.spec.ts`) |
| **Supply chain & static checks** | Formatting, strict clippy lints, TypeScript check, license & crate bans (`reqwest`/`hyper`/`ureq` denied) | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo deny check`, `npm --prefix ui run typecheck` |
| **Windows manual matrix** | Real Windows VMs, Defender/SmartScreen, sleep/resume, fullscreen suppression, install/upgrade/uninstall | Manual checklist below |

---

## 2. Deterministic 15-Trace Replay Gate (`P = 1.00 / R = 1.00`)

[`crates/ra-core/tests/trace_replay.rs`](../crates/ra-core/tests/trace_replay.rs) replays 15 labeled CSV traces from [`fixtures/traces/`](../fixtures/traces/README.md) against embedded [`crates/ra-core/rules.json`](../crates/ra-core/rules.json) and asserts **`precision == 1.00`**, **`recall == 1.00`**, **`fp == 0`**, and **`fn == 0`**:

- **Positive leak traces (3):** `leaking_electron.csv`, `leaky_tool_calibration.csv`, `adv_slow_leak_floor_gc.csv`
- **Negative / adversarial baseline traces (12):**
  - Normal workloads: `chrome_tabs_baseline.csv`, `vscode_workspace_baseline.csv`, `game_session_baseline.csv`, `idle_desktop_baseline.csv`, `sleep_resume_baseline.csv`, `protected_svchost.csv`
  - Adversarial edge cases: `adv_browser_staggered_bursts.csv`, `adv_gc_sawtooth_aliasing.csv`, `adv_sleep_resume_refault.csv`, `adv_ide_indexing_spike.csv`, `adv_fg_editing_bursts.csv`, `adv_trough_recovery_bypass.csv`

Any tuning to `rules.json` or `ra-core` leak evaluation **must** pass this replay gate without lowering precision or recall.

---

## 3. UI & Accessibility Verification

- **Vitest (`ui/src/App.test.ts`):** 9 component/integration tests using deterministic mock IPC (`VITE_MOCK_IPC=1`).
- **Playwright + axe-core (`ui/e2e/tidemark.spec.ts`):** 64 browser tests verifying all user journeys, modal focus traps, capture-phase `Esc` handling, forced-white `#FFFFFF` backdrop contrast, `prefers-reduced-motion`, `forced-colors`, `100%`–`200%` DPI viewports, `>= 32x32 px` interactive targets, and `0` critical/serious axe-core violations. See [`docs/ACCESSIBILITY.md`](ACCESSIBILITY.md) for details.

---

## 4. Windows Manual Verification Matrix

Run before every tagged release on clean VMs:

- **OS versions:** Windows 10 (22H2) and Windows 11 (current).
- **Hardware profiles:** 4 GB RAM constrained VM and 16 GB+ workstation; multi-monitor setup.
- **Display & accessibility:** 100%, 125%, 150%, and 200% DPI scaling; Windows Light/Dark mode; Windows High Contrast; Windows Narrator walkthrough.
- **Security & privileges:** Standard user account (verify zero UAC prompts), Windows Defender enabled, Windows 11 Smart App Control check (for signed v1.0).
- **Lifecycle:** Fresh per-user NSIS install, portable ZIP launch, opt-in `--minimized` autostart across reboot, sleep/resume cycle, fullscreen game suppression (`SHQueryUserNotificationState`), in-place upgrade, and clean uninstall.

---

## 5. Performance & Resource Budgets

| Metric | Target Budget |
|---|---|
| Idle tray engine working set | `< 40 MB` |
| Idle tray CPU usage | `< 0.5%` average |
| Total working set with window open (incl. WebView2) | `< 180 MB` |
| Cold start to tray ready | `< 1.5 s` |
| Sampler tick interval / SQLite flush & rule eval | `10 s` tick (`< 30 ms` CPU budget per sample), `60 s` batch SQLite write & rule evaluation |
