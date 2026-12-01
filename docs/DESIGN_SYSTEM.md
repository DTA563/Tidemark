# Tidemark — Deep-Water Instrument Design System

## Concept & Signature Elements
A calm, dark instrument panel showing memory as a waterline through frosted glass:
- **PulseSentence:** One plain sentence at the top instead of KPI card grids.
- **Waterline:** Hero horizontal tide-line chart with a dashed high-water mark.
- **Tide traces:** Compact per-app sparklines with subtle amber glow when rising.

## Layering & Legibility Rules
- **L0 Base:** Solid `--ink-0` (`#070B10`) with two faint radial glows.
- **L1 Panels:** `--glass-1` (`rgba(16,26,34,0.66)`) + `18px` blur.
- **L2 Popovers:** `--glass-2` (`rgba(20,32,42,0.84)`) + `28px` blur.
- **Data tables & scrolling lists:** Solid `--ink-2` (`#101A22`), zero blur.
- **Hard rules:** Never put text on raw blur, max 3 blurred layers visible, ≥ 4.5:1 body / ≥ 3.0:1 UI contrast against worst-case white backdrop, honour "Reduce transparency", `prefers-reduced-motion`, and Windows `forced-colors`.
- **Typography:** Locally bundled OFL fonts (`Bricolage Grotesque` + `JetBrains Mono` with `tabular-nums`). No CDN fonts.
- **Window material:** Windows 11 Mica (solid `--ink-0` fallback on Windows 10); never OS-level Acrylic.
