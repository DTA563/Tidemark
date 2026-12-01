# Product Scope Guardrails (v1)

- **Strictly read-only in v1:** Tidemark advises; it never mutates other processes.
- Never add process termination (`TerminateProcess`), automatic process killing, or "Clean RAM" / "Boost" / working-set flushing buttons.
- Do not add user accounts, cloud sync, or usage telemetry.
- Graceful window close (`WM_CLOSE` with explicit user confirmation and protected-process enforcement) is deferred to v1.1; do not implement it in v1 unless explicitly requested.
