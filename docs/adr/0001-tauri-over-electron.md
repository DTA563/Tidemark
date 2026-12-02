# ADR 0001: Tauri 2 over Electron

- **Status:** Accepted

## Context

Tidemark is a memory and leak advisor that stays resident in the Windows system tray all day. Bundling a separate Chromium runtime and Node.js process per application would impose heavy disk and memory overhead on the very machine the user is diagnosing.

## Decision

Use **Tauri 2** with a Rust backend (`ra-core`, `ra-platform`, `ra-store`, `ra-app`) and the system **Microsoft Edge WebView2** runtime for the UI (`React + TypeScript + Tailwind v4`), paired with `ts-rs` to generate TypeScript IPC bindings from Rust structs.

## Alternatives

- **Electron:** Consistent cross-platform webview, but ships an extra ~150 MB Chromium/Node runtime and higher baseline RAM usage.
- **Pure Win32 / WinUI / egui:** Very small footprint, but slower iteration on rich SVG charts (`Waterline`, `TideSparkline`), accessible ARIA patterns, and CSS glass styling.

## Consequences

- Installer size and idle memory footprint stay small because no browser runtime is bundled.
- On Windows 10 (22H2), the installer must ensure the Evergreen WebView2 Runtime is present (pre-installed on Windows 11).
- Strict Tauri 2 CSP and minimal capabilities keep the webview boundary locked down.
