---
name: a11y-audit
description: Use before finishing any UI screen or component to verify keyboard navigation, focus rings, ARIA labels, color-independent status indicators, target sizes, DPI scaling, reduced motion, and high contrast.
---

# Accessibility Audit Checklist

Verify every screen and interactive component against all items below before marking UI work complete:

1. **Keyboard navigation:** Full logical `Tab` order across all controls; `Esc` closes modals, popovers, and flyouts; keyboard shortcuts are surfaced cleanly.
2. **Visible focus:** Every focusable element displays a clear `2 px` `--tide` focus ring.
3. **Charts & non-text data:** Provide ARIA labels and a plain-text alternative for the `Waterline` chart and sparklines (e.g., `"Memory rose 12% in the last hour"`).
4. **Never color alone:** Always pair `--warn` (amber) or `--alert` (coral) with an icon and clear text label.
5. **Minimum target size:** All interactive controls and buttons are at least `32 × 32 px`.
6. **System preferences & scaling:**
   - Verify layout and legibility at `125%`, `150%`, and `200%` Windows DPI scaling.
   - Verify `prefers-reduced-motion`, in-app "Reduce transparency", and Windows High Contrast (`forced-colors`).
7. **Screen-reader & automated checks:** Run Playwright + axe accessibility checks (`npx playwright test`) and verify critical flows with Windows Narrator.
