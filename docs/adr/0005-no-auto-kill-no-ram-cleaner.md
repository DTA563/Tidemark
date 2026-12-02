# ADR 0005: No Automatic Process Killing and No RAM Cleaner

- **Status:** Accepted

## Context

Many Windows "PC optimizer" utilities bundle one-click "Clean RAM" / "Boost" buttons (which call `EmptyWorkingSet`) or automatically kill background processes. Flushing working sets forces Windows to re-read pages from disk and degrades responsiveness, while automatic process termination risks data loss and erodes trust.

## Decision

Tidemark v1 is **strictly read-only and advisory**: it never terminates processes automatically, never exposes a "Clean RAM" or "Boost" button, never requests administrator elevation, and enforces a built-in protected-process list (`System`, `Registry`, `Memory Compression`, `smss`, `csrss`, `wininit`, `winlogon`, `services`, `lsass`, `svchost`, `dwm`, `explorer`, `MsMpEng`). Even planned v1.1 closing actions will require explicit per-instance user confirmation via graceful `WM_CLOSE`.

## Alternatives

- **Include "Clean RAM" for market familiarity:** Produces misleading temporary drops in Working Set at the expense of real disk-thrashing slowdowns and snake-oil reputation.
- **Auto-kill threshold rules:** Unacceptable risk of destroying unsaved user work or destabilizing system services.

## Consequences

- Product messaging stays honest (*"Tells you what's slowing your PC down. Never changes anything without asking."*).
- Running with `PROCESS_QUERY_LIMITED_INFORMATION` only eliminates elevated helper CVEs and SmartScreen/AV behavioral red flags.
