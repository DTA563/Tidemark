# Tidemark — Threat Model

## Security Posture
Local-only, standard-user, read-mostly desktop application. Zero network code in v1; no process termination in v1.

## Controls
- **Tauri hardening:** Strict CSP (`default-src 'self'`), minimal command capabilities, no `shell`, `http`, or broad `fs` scopes, devtools disabled in release builds, and strict validation on all IPC arguments.
- **Windows least privilege:** Standard user manifest (never auto-elevates), `PROCESS_QUERY_LIMITED_INFORMATION` handles only, per-user `%LOCALAPPDATA%` storage.

## STRIDE Summary
| Threat | Mitigation |
|---|---|
| **Spoofing** | Group apps by normalized full executable path + publisher; display path in Expert view. |
| **Tampering** | Per-user ACLs; DB and `rules.json` are advisory only with no privileged actions depending on them. |
| **Repudiation** | Local timestamped action log for any user-confirmed actions (v1.1+). |
| **Info Disclosure** | Local-only SQLite, short retention (14 d default), one-click wipe, export only on user request. |
| **DoS** | Budgeted sampler cycle (`< 30 ms`), adaptive intervals, watchdog backoff if over budget. |
| **Elevation** | No elevated service or helper; command allowlist; validated arguments; no shell invocation. |
| **Supply Chain** | `cargo deny` + `cargo audit`, committed `Cargo.lock` & `package-lock.json`, `npm ci --ignore-scripts`, pinned CI workflows. |
