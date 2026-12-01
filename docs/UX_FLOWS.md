# Tidemark — UX Flows

## Core Principles
1. **One sentence first, detail on demand.** Simple view by default; Expert toggle reveals commit vs working-set columns.
2. **Never alarm without a reason.** Alerts are rare, specific, and snoozable.
3. **Ask, don't act.** Every action requires an explicit user click.
4. **Honest about uncertainty.** Show Low/Medium/High confidence and `"Learning your PC"` until enough history exists.

## Key Flows
- **First run (~30 s):** Plain-language promise, opt-in startup toggle (off by default), immediate landing on Home in `"Learning your PC"` state.
- **Home ("Pulse"):** Top summary sentence + Waterline chart (`1 h` / `6 h` / `24 h`) + top 5 grouped apps ("Show all" expands) + contextual Advice rail when flagged.
- **Leak flag & Notifications:** Tray icon amber dot + rate-limited Windows toast (max 1 per app per 6 h, max 3/day, suppressed during fullscreen/quiet hours, never for protected processes).
- **Tray:** Left-click flyout (Pulse sentence, top 3 apps, Open); right-click menu (Pause 1 h, Open, Check for updates, Quit).
- **Limited access:** Elevated/protected processes show a calm lock icon and `"Windows doesn't let us read this one."`
- **Settings (4 sections):** General · Alerts · Data (retention, CSV export, Delete everything) · About.
