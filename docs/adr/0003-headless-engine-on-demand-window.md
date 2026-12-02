# ADR 0003: Headless Engine with On-Demand Window

- **Status:** Accepted

## Context

Even with WebView2, keeping an interactive browser view alive in the background consumes ~100 MB+ across `msedgewebview2.exe` helper processes. A memory advisor whose own UI sits at 150 MB while idle undermines user trust.

## Decision

Run `ra-app` as a **headless Rust tray engine** (`< 40 MB` working set target, `< 0.5%` idle CPU) that hosts the sampler thread, ring buffers, SQLite persistence, and rule engine. Create or show the WebView2 window only on demand (or keep it hidden on `--minimized` autostart), intercept window close to hide/teardown rather than exit, and emit `"pulse"` / `"alert"` IPC events only while the `"main"` window is visible.

## Alternatives

- **Keep hidden WebView2 loaded permanently:** Faster reopen latency, but wastes ~100 MB+ of RAM continuously in the background.
- **Exit when the window closes:** Saves RAM, but breaks multi-hour background leak detection.

## Consequences

- Reopening from the tray takes slightly longer than unhiding an already-rendered DOM when WebView2 is cold, which is an acceptable trade-off for a tiny always-on footprint.
- All sampling, SQLite batching, and alert evaluation live strictly in Rust (`ra-app::engine`), never in React.
