# ADR 0002: Commit Bytes as Primary Leak Signal

- **Status:** Accepted

## Context

Task Manager and basic process monitors highlight Working Set (RSS), which Windows trims aggressively whenever the user minimizes windows, switches tasks, or resumes from sleep. Tracking Working Set alone produces noisy false alarms when pages are paged back in and misses leaks whose pages sit paged out.

## Decision

Use per-process private **commit bytes** (`PrivateUsage` from `GetProcessMemoryInfo` / `PROCESS_MEMORY_COUNTERS_EX2`) as the primary signal for Theil–Sen slope leak detection in `ra-core`, while displaying **private working set** (`PrivateWorkingSetSize`) as the user-facing per-app memory metric and `GetPerformanceInfo` commit/limit counters for system health.

## Alternatives

- **Working Set / RSS only:** Easily distorted by Windows memory trimming and shared DLL pages; high false-positive rate on sleep/resume refaults.
- **ETW / heap profiling:** Much higher complexity, overhead, and privilege requirements.

## Consequences

- Leak slopes remain monotonic and reliable even when Windows trims physical RAM under pressure.
- UI clearly separates Simple mode (`Memory` = private working set) from Expert mode (`Commit` + `Procs` + `Memory`) without confusing non-technical users.
