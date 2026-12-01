---
name: windows-memory-apis
description: Use when reading process or system memory on Windows in ra-platform, deciding between commit bytes vs working set, calling GetProcessMemoryInfo or GetPerformanceInfo, detecting foreground/fullscreen state, or handling sleep/resume events.
---

# Windows Memory APIs

## Memory Metrics (Use Consistently Everywhere)
| Metric | Meaning | Role in Tidemark |
|---|---|---|
| **Commit / private bytes** (`PrivateUsage`) | Memory the process has promised to use. Grows steadily during leaks. | **Primary signal for leak detection.** |
| **Working set** (`WorkingSetSize`) | Physical RAM currently mapped; Windows trims freely. | Secondary / display context only. |
| **Private working set** | Working set minus shared pages (matches Task Manager "Memory"). | Primary display metric per app (`"Chrome: 3.1 GB"`). |
| **System commit vs limit** | `CommitTotal` vs `CommitLimit` (RAM + pagefile ceiling). | System health banner; warns before real OOM even with free RAM. |
| **Available** | Free + standby cache (never call cached RAM "wasted"). | System headroom display. |

> Never sum per-process working sets for system totals (over-counts shared pages). Always use `GetPerformanceInfo` for system totals.

## Win32 APIs & Least Privilege
1. **Process enumeration & CPU:** Reuse a single long-lived `sysinfo::System` instance so CPU/process diffs remain valid across ticks.
2. **Per-process commit & working set:** Call `GetProcessMemoryInfo` (`PROCESS_MEMORY_COUNTERS_EX` / `EX2`).
3. **System commit, limit & physical available:** Call `GetPerformanceInfo`.
4. **Foreground app weighting:** Call `GetForegroundWindow` + `GetWindowThreadProcessId`.
5. **Fullscreen / quiet-hours detection:** Call `SHQueryUserNotificationState`.
6. **Power & session events:** Listen for `WM_POWERBROADCAST` and `WTSRegisterSessionNotification`; pause sampling on lock and drop the first 2 samples after resume so trimmed working sets do not create fake deltas.
7. **Least-privilege handles:** Open processes with `PROCESS_QUERY_LIMITED_INFORMATION` only. Wrap every Win32 `HANDLE` in an RAII struct implementing `Drop` with a `// SAFETY:` comment.
8. **Access denied is normal:** Never auto-elevate. Mark unreadable/protected/elevated processes as `access: 'limited'` so the UI renders them calmly.

## Verification
- Keep `ra-core` free of OS/Win32 calls and verify platform mapping with unit tests in `ra-core` using a fake `ProcessSource` trait implementation.
- Sanity-check sampled commit and private working set figures against Windows Task Manager and Resource Monitor.
