# Tidemark — Architecture

## Workspace Layout
```text
Tidemark/
├─ crates/
│  ├─ ra-core/        Pure Rust domain models, ring buffers, grouping, leak slope rules (no OS calls)
│  ├─ ra-platform/    ProcessSource trait implementations (Windows Win32/sysinfo; macOS/Linux later)
│  ├─ ra-store/       Local SQLite WAL storage, migrations, retention rollups
│  └─ ra-app/         Headless tray engine + on-demand Tauri 2 window lifecycle & IPC
├─ ui/                React + TypeScript + Tailwind v4 (Vite)
├─ fixtures/traces/   Recorded CSV memory traces for deterministic replay tests
└─ tools/leaky/       Controlled memory-leaking CLI tool for calibration and e2e testing
```

## Runtime Model
- **Headless engine:** `Tidemark.exe` stays lightweight in the tray (`< 40 MB` working set target, `< 0.5%` CPU idle). The WebView2 window is created on demand and destroyed on close.
- **Sampler & persistence:** A dedicated sampler thread reads snapshots every `10 s` (adaptive `30 s` on battery/idle, paused when locked or fullscreen), batches SQLite writes every `60 s`, and evaluates leak rules every `60 s`.
- **Leak detection:** Evaluates per-app-group (`exe path + publisher`) Theil–Sen slope on `commit_bytes` using `rules.json`, requiring sustained monotonicity (`>= 80%`), growth floor, non-recovery, and mostly background activity.
