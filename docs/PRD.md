# Tidemark — Product Requirements Document (PRD)

## What It Is
Tidemark is a lightweight Windows tray app that watches memory over time and tells a normal person, in one plain sentence, whether something is slowly eating their PC and which app it is.

- **Primary user:** Someone whose Windows laptop got slow and who wants to know why without decoding Task Manager.
- **Secondary user:** Developers who want a reliable leak trend over hours without leaving Process Explorer open.
- **Core promise:** *"Tells you what's slowing your PC down. Never changes anything without asking."*

## Strict Non-Goals
- No "Clean RAM" or "Boost" buttons (flushing working sets degrades responsiveness).
- No automatic process killing.
- No cloud accounts, sync, or telemetry.

## Windows Memory Model
- **Commit / private bytes (`commit_bytes`)** is the primary signal for leak detection.
- **Private working set (`private_ws_bytes`)** is used for per-app display.
- **System commit vs commit limit** (`GetPerformanceInfo`) powers system-health warnings.

## Release Milestones
- **v1.0:** Read-only advisor (dashboard, grouped apps, leak flags, plain-language advice, rate-limited notifications, local SQLite history).
- **v1.1:** Graceful window close (`WM_CLOSE` with explicit confirmation and protected-process enforcement).
- **v1.2:** Startup-impact analyzer.
