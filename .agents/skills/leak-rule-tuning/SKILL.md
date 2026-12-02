---
name: leak-rule-tuning
description: Use when changing leak detection thresholds, rules.json, retention rollups, app grouping, or legitimate-growth profiles in ra-core, and replay fixtures/traces to verify precision and recall.
---

# Leak Rule Tuning & Trace Replay

## Grouping & Retention Model
- **App group key:** Normalised executable path + publisher (never evaluate leaks per raw PID alone).
- **Retention tiers:**
  - `10 s` raw samples kept for `1 h`
  - `1 min` rollups kept for `24 h`
  - `5 min` rollups kept for `14 d`

## Leak Detection Conditions (All Required)
Evaluate over window `W` (default `2 h`) using Theil–Sen robust slope on `commit_bytes`:
1. Slope `>= threshold`
2. `>= 80%` of intervals are non-decreasing
3. Total growth `>= floor` (e.g., `150 MB`)
4. Not recovering after a trough
5. App is mostly **not** foreground during `W`

- **Confidence:** Computed as a function of monotonicity, window length, and `R²` (`low` / `medium` / `high`).
- **Suppression & profiles:** Enforce per-app cooldown/dedupe, persistent user snooze/ignore, and higher floors in `rules.json` for apps that legitimately grow (browsers, IDEs, games, video editors).
- **Protected processes (never offer actions or leak alerts):** `System`, `Registry`, `Memory Compression`, `smss`, `csrss`, `wininit`, `winlogon`, `services`, `lsass`, `svchost` (as a group), `dwm`, `explorer`, `MsMpEng`/Defender, and Tidemark itself.

## Mandatory Replay & Reporting Workflow
1. Tune thresholds in `rules.json` rather than hardcoding magic numbers.
2. Replay all recorded CSV traces in `fixtures/traces/` (Chrome tabs, leaking Electron app, VS Code, game, idle desktop, sleep/resume) plus synthetic leaks from `tools/leaky`.
3. Report a **before vs after** false-positive / false-negative (precision & recall) table per rule and trace.
4. Do not lower precision on baseline (non-leaking) traces.

## Adversarial Verification Pass (M3 Gate)
1. Once the detector passes baseline traces and `tools/leaky`, run a lightweight single `research` / review subagent (rather than a full swarm) for an adversarial verification pass.
2. Have it design tricky false-positive and edge-case traces to try to break the rules: browser tab bursts, GC sawtooths, post-sleep/resume working-set trims, IDE indexing spikes, short-lived foreground editing bursts, and slow leaks hovering near the growth floor.
3. Add any uncovered failure cases to `fixtures/traces/` so they become permanent regression gates.
