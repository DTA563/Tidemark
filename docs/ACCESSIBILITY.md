# Accessibility Statement & Verification

Tidemark targets **WCAG 2.1 Level AA** conformance across every screen, modal, popover, and chart. Accessibility is enforced in automated CI checks rather than treated as a manual afterthought.

---

## 1. Visual & Glass Legibility (`contrast.mjs`)

Translucent surfaces over desktop wallpapers or bright windows can silently break legibility. Tidemark prevents this by enforcing opaque-enough glass scrims in [`ui/src/styles/tokens.css`](../ui/src/styles/tokens.css) and verifying every token pair against both `--ink-0` (`#070B10`) and worst-case `#FFFFFF` backdrops via [`.agents/skills/glass-ui/scripts/contrast.mjs`](../.agents/skills/glass-ui/scripts/contrast.mjs):

- **L1 glass scrim (`--glass-1`):** `rgba(16, 26, 34, 0.82)` + `18px` backdrop blur.
- **L2 popover scrim (`--glass-2`):** `rgba(20, 32, 42, 0.90)` + `28px` backdrop blur.
- **Solid data surfaces (`--ink-2` / `.surface-solid`):** `#101A22` with zero blur on process tables, headers, and scrolling lists.
- **Verified contrast:** `contrast.mjs` reports **0 failing pairs** across `--text-1` (`#E9F3F6`), `--text-2` (`#A9BEC7`, `>= 4.5:1` body text), and semantic accents `--tide` (`#3DD6C6`), `--warn` (`#F2B14C`), `--alert` (`#FF7A6B`), and `--ok` (`#7BE0A4`, `>= 3.0:1` UI/large text), including when composited over `#FFFFFF`.
- **In-app `Reduce transparency`:** Toggling **Settings → General → Reduce transparency** sets `data-reduce-transparency="true"` on `<html>`, disabling `backdrop-filter` and switching `.glass` and `.glass-popover` to solid `--ink-2`.

---

## 2. Keyboard Navigation & Focus Management

- **Visible focus ring:** `:focus-visible` renders a `2px solid var(--tide)` outline with `2px` offset across every button, link, switch, radio, and table row button.
- **Modal focus trapping:** `OnboardingModal` and the `"Delete all local data?"` confirmation `Dialog` trap `Tab` / `Shift+Tab` inside the dialog and move initial focus inside on open.
- **Layered `Esc` dismissal:** Modal `Dialog` handles `Escape` in the capture phase (`stopImmediatePropagation()` + `preventDefault()`) so confirmation dialogs always dismiss before background popovers (`AlertToast` or `TrayFlyout`) or `AppDetailView`.
- **Radiogroup arrow keys:** Time-range selectors (`1h` / `6h` / `24h` on `Waterline` and `AppDetailView`) and alert sensitivity (`Calm` / `Balanced` / `Sensitive`) expose proper `role="radiogroup"` / `role="radio"` semantics with `ArrowLeft` / `ArrowRight` support.

---

## 3. Non-Color Status & Chart Alternatives

- **Never color alone:** Status chips (`PulseSentence`), alert rails (`AdvicePanel`), toast notifications (`AlertToast`), and limited-access rows (`AccessLevel::Limited`) pair Lucide icons (`aria-hidden="true"`) with explicit plain-language text (`"Windows doesn't let us read this one."`).
- **Accessible charts:** The `Waterline` SVG (`role="img"`) and `AppDetailView` trace keep a visible plain-text summary paragraph synchronized with the chart's `aria-label` (for example, `"Commit is steady around ... over 1h."`).

---

## 4. Reduced Motion, High Contrast & Scaling

- **`prefers-reduced-motion: reduce`:** Collapses animation and transition durations to `0.01ms` (`animation-iteration-count: 1`). Off-focus windows also pause `.waterline-draw` and `.instrument-transition` via `[data-window-focused="false"]`.
- **Windows High Contrast (`forced-colors: active`):** Maps `.glass`, `.glass-popover`, `.surface-solid`, and `.surface-rail` to `Canvas` / `CanvasText` / `ButtonText`, disables `backdrop-filter`, and adds explicit `1px solid ButtonText` control borders.
- **DPI & responsive layouts:** Verified across `1280x800` (100%), `1024x640` (125%), `920x600` (minimum window size), `853x533` (150%), and `640x400` (200% equivalent) plus `deviceScaleFactor` `1.25`, `1.5`, and `2` with zero horizontal overflow.
- **Minimum interactive target size:** Every visible interactive control (`button`, `a`, `input`, `switch`, `radio`, `tab`) is verified to be at least **`32x32` CSS px**.

---

## 5. Automated Audit Coverage (64-Test Playwright + axe Suite)

[`ui/e2e/tidemark.spec.ts`](../ui/e2e/tidemark.spec.ts) executes **64 Playwright tests** against the built UI (`VITE_MOCK_IPC=1`), including:

- **13 `@axe-core/playwright` sweeps** (`wcag2a`, `wcag2aa`, `wcag21a`, `wcag21aa`, `wcag22aa`, `best-practice`) covering onboarding, healthy home (`1h` & `6h`), expert + `Show all`, flagged home, app detail, snoozed/ignored states, settings, `Reduce transparency`, delete dialog, tray flyout, and post-wipe learning state — asserting **0 critical or serious violations**.
- **4 forced-white `#FFFFFF` backdrop contrast stress checks** (Home, L2 toast + tray flyout, Settings, AppDetailView).
- **9 minimum target-size (`>= 32x32 px`) sweeps** across all key screens and overlays.
- **Keyboard Tab order, focus trap, `Esc` layering, `prefers-reduced-motion`, `forced-colors`, and responsive/DPI scaling tests.**
