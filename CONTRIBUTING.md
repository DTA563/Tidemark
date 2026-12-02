# Contributing to Tidemark

Thank you for helping make Tidemark calmer, clearer, and more trustworthy.

## Principles

- **Honest scope:** Tidemark measures Windows memory over time and explains sustained leaks in plain language. Never add "Clean RAM" / working-set flushing features, automatic process killing, cloud accounts, or telemetry.
- **Standard-user least privilege:** Never require administrator elevation or add networking crates to the Rust workspace (`deny.toml` bans `reqwest`, `hyper`, and `ureq`).
- **Accessibility first:** Follow [`docs/ACCESSIBILITY.md`](docs/ACCESSIBILITY.md) and [`docs/DESIGN_SYSTEM.md`](docs/DESIGN_SYSTEM.md).

## Local Development Setup

### Prerequisites

- **Rust** stable toolchain (with `rustfmt` and `clippy`)
- **Node.js 22+** and `npm`
- **Windows 10 (22H2) or Windows 11** with Microsoft Edge WebView2 Runtime (for full desktop builds)

### Common Commands

```powershell
# 1. Regenerate TypeScript IPC bindings from Rust (ts-rs) and run core unit + 15-trace replay tests
cargo test -p ra-core

# 2. Install UI dependencies cleanly
npm --prefix ui ci --ignore-scripts

# 3. UI checks & build
npm --prefix ui run typecheck
npm --prefix ui test
npm --prefix ui run build
node .agents/skills/glass-ui/scripts/contrast.mjs

# 4. Rust formatting, linting, and workspace tests
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace

# 5. Browser E2E + axe-core accessibility suite (mock IPC)
npx --prefix ui playwright test
```

## Engineering Rules

1. **Rust safety & error handling:**
   - Zero `.unwrap()` or `.expect()` outside `#[cfg(test)]`. Use `Result` and `thiserror`.
   - Every `unsafe` block (for Win32 APIs in `crates/ra-platform/`) must have an explicit `// SAFETY:` comment explaining the upheld invariants and wrap handles in RAII `Drop` types.
   - Do not add dependencies or `unsafe` code without explaining why in the PR description.
2. **IPC contract parity:**
   - Types shared between Rust and TypeScript live in `crates/ra-core` with `#[derive(TS)]`. Regenerate `ui/src/bindings/` by running `cargo test -p ra-core` — never hand-edit generated bindings.
3. **Leak-rule tuning (`crates/ra-core/rules.json`):**
   - Any change to leak thresholds or rules must pass `crates/ra-core/tests/trace_replay.rs` with **precision = 1.00** and **recall = 1.00** across all recorded traces in `fixtures/traces/`. Add a regression trace fixture for any newly discovered false positive or false negative.
4. **UI & Design System:**
   - Bundle fonts and icons locally (zero external CDNs).
   - Keep `contrast.mjs` passing with `0` failing pairs against both `--ink-0` and worst-case `#FFFFFF` backdrops.
   - Ensure Playwright + `@axe-core/playwright` passes with `0` critical or serious violations.

## Pull Requests

Please fill out [`.github/PULL_REQUEST_TEMPLATE.md`](.github/PULL_REQUEST_TEMPLATE.md) and review [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) before submitting.
