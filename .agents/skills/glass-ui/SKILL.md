---
name: glass-ui
description: Use when building or styling Tidemark UI components, screens, charts, or themes using the Deep-water instrument design system, tokens, glass layering, and contrast checks.
---

# Deep-Water Instrument Glass UI

## Core Tokens (`ui/`)
Use only tokens from `Planning/02-ui-design-system.md`:
- Surfaces: `--ink-0: #070B10`, `--ink-1: #0B1218`, `--ink-2: #101A22`, `--glass-1: rgba(16,26,34,.66)`, `--glass-2: rgba(20,32,42,.84)`
- Borders: `--line: rgba(160,220,235,.14)`, `--line-hi: rgba(160,220,235,.28)`
- Text: `--text-1: #E9F3F6`, `--text-2: #A9BEC7`, `--text-3: #7C919B`
- Accents: `--tide: #3DD6C6`, `--tide-dim: #1E8F86`, `--warn: #F2B14C`, `--alert: #FF7A6B`, `--ok: #7BE0A4`
- Radii / Blur / Easing: `--r-1: 12px`, `--r-2: 18px`, `--blur-1: 18px`, `--blur-2: 28px`, `--ease: cubic-bezier(.2,.8,.2,1)`

## Layering & Legibility Rules
1. **L0 Base:** Solid `--ink-0` + 2 static faint radial glows (teal 12%, amber 6%; slow drift optional only while focused).
2. **L1 Panels (cards/sidebar):** `--glass-1` with `18px` blur.
3. **L2 Popovers (menus/toasts/tray flyout):** `--glass-2` with `28px` blur.
4. **Data tables & scrolling lists:** Solid `--ink-2`, **zero blur**.
5. **Glass = scrim + blur:** Never place text on raw blur. Max **3 blurred layers** visible simultaneously.
6. **Typography (local OFL assets only, no CDN):** `Bricolage Grotesque` for UI/headings, `JetBrains Mono` (`font-variant-numeric: tabular-nums`) for numbers. Keep licence files in `/assets/fonts/`.
7. **Windows window material:** Use Win 11 **Mica** (fallback to solid `--ink-0` on Win 10). Never use OS-level Acrylic/Blur.
8. **Motion & accessibility:** 150–250 ms `--ease`, pause all animation when unfocused, support "Reduce transparency", `prefers-reduced-motion`, and `forced-colors`.
9. **Anti-AI-slop:** No purple-blue gradient heroes, no emoji icons (use one icon family—Phosphor or Lucide—plus custom Tidemark glyph), asymmetric layout, plain human copy.

## Mandatory Contrast Check
Run `node .agents/skills/glass-ui/scripts/contrast.mjs` after style or token changes. If any pair fails (`< 4.5:1` for body text or `< 3.0:1` for large text/UI icons against worst-case white backdrop), **raise the glass scrim opacity** rather than altering text colors.
