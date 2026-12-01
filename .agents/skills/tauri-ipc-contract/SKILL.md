---
name: tauri-ipc-contract
description: Use when adding, modifying, or removing Tauri commands, IPC events, Rust DTOs, TypeScript bindings, or Tauri capability permissions in ra-app and ui.
---

# Tauri IPC Contract & Capabilities

## Core DTOs (Keep Rust & TS Synchronised)
- `AppGroup`: `{ key, name, procCount, commitBytes, privateWsBytes, trend: 'rising' | 'steady' | 'falling' | 'learning', isForeground, protected, access: 'full' | 'limited' }`
- `Pulse`: `{ ts, sentence, level: 'ok' | 'watch' | 'attention', system: { physTotal, physAvail, commitTotal, commitLimit, highWaterCommit }, top: AppGroup[] }`
- `LeakAlert`: `{ id, appKey, since, slopeBytesPerHour, growthBytes, windowMinutes, confidence: 'low' | 'medium' | 'high', ruleId }`

## Commands & Events
- **Commands:** `get_pulse`, `get_history(appKey, range)`, `list_alerts`, `snooze(appKey, minutes)`, `ignore(appKey)`, `get_settings`, `set_settings`, `export_csv`, `wipe_data`.
- **Events:** `pulse` (emitted on tick **only while a window exists**), `alert`.
- **v1 scope:** Keep `terminate_process` out of the contract (`close_app_gracefully` is v1.1+ only).

## Checklist for Every IPC Change
1. Update the Rust DTO / command signature in `ra-app`.
2. Regenerate TypeScript bindings (`tauri-specta` or `ts-rs`) so the contract cannot drift.
3. Validate every incoming argument at the command boundary (`appKey` length/charset, numeric/time ranges).
4. Grant only the minimum required commands in Tauri capabilities/permissions—never enable `shell`, `http`, or broad `fs` scopes, and keep CSP strict (`default-src 'self'`).
5. Add or update unit/integration tests covering command validation, serialization, and `VITE_MOCK_IPC=1` mock parity if used by the UI.
