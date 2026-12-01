# UI Tokens & Glass Legibility Rules

- Use only the CSS variables defined in the Deep-water instrument design system (`Planning/02-ui-design-system.md` / `docs/DESIGN_SYSTEM.md`): `--ink-0`, `--ink-1`, `--ink-2`, `--glass-1`, `--glass-2`, `--line`, `--line-hi`, `--text-1`, `--text-2`, `--text-3`, `--tide`, `--tide-dim`, `--warn`, `--alert`, `--ok`.
- **Glass = scrim + blur:** Never place text on raw blur. Glass is allowed only on floating L1/L2 layers, with a maximum of **3 blurred layers** visible at once.
- **Solid data surfaces:** Dense data tables and scrolling lists stay solid `--ink-2` with no blur.
- **Contrast gate:** Run `node .agents/skills/glass-ui/scripts/contrast.mjs` before declaring UI work done; raise scrim opacity (never change text color) if contrast fails against the worst-case backdrop.
- **Accessibility & motion:** Honour the in-app "Reduce transparency" toggle, `prefers-reduced-motion`, and Windows High Contrast (`forced-colors`). Pause animations when unfocused/hidden.
