# ADR 0007: Windows 11 Mica Plus Calibrated CSS Glass Scrims

- **Status:** Accepted

## Context

The Deep-water instrument design system uses frosted glass layering over a dark oceanic canvas. However, Windows OS-level Acrylic (`SetWindowCompositionAttribute` / DWM Acrylic) suffers from laggy resize behavior, GPU driver quirks, and contrast failures when bright desktop windows sit behind translucent panels.

## Decision

Use **Windows 11 `micaDark`** (`windowEffects: { effects: ["micaDark"] }` in `tauri.conf.json`, gracefully falling back to solid `--ink-0` `#070B10` on Windows 10) paired with **calibrated CSS glass scrims** (`--glass-1: rgba(16, 26, 34, 0.82)` + `18px` blur; `--glass-2: rgba(20, 32, 42, 0.90)` + `28px` blur) and solid `--ink-2` (`#101A22`) surfaces on data tables, headers, and lists. Never use OS-level Acrylic, limit visible blurred layers to at most 3, and verify worst-case `#FFFFFF` backdrop contrast via `contrast.mjs`.

## Alternatives

- **Windows OS Acrylic:** Visually translucent over arbitrary windows, but fragile across drivers/resizes and fails WCAG contrast over light wallpapers.
- **Pure opaque UI:** Zero contrast risk, but loses the calm depth and visual hierarchy of the Deep-water instrument aesthetic.

## Consequences

- Passes WCAG 2.1 AA (`0` failing pairs in `contrast.mjs` and `0` critical/serious axe violations even over `#FFFFFF`).
- Pairs cleanly with the in-app **Reduce transparency** toggle and Windows `forced-colors: active` mode.
