# ADR 0004: Local-Only SQLite WAL with 14-Day Tiered Retention

- **Status:** Accepted

## Context

Detecting slow memory leaks and rendering `1h` / `6h` / `24h` / `14d` history requires persistent time-series storage across reboots without ballooning disk usage or sending user process activity to external servers.

## Decision

Store all app groups, samples, alerts, snoozes, and settings locally in `%LOCALAPPDATA%\Tidemark\data.db` using bundled **SQLite (`rusqlite`) in WAL mode** (`SCHEMA_VERSION = 1`). Apply nightly tiered rollups (10 s raw samples for 1 h, 1-minute rollups for 24 h, 5-minute rollups up to the configured retention window—**14 days** by default, user-configurable from **1 to 90 days**), with user-initiated CSV export and one-click **Delete everything** (`VACUUM`).

## Alternatives

- **Remote cloud database / telemetry backend:** Adds privacy risk, accounts, network attack surface, and operational cost for zero user benefit.
- **Flat JSON/CSV append logs:** Slow queries over multi-day ranges and awkward atomic updates for snoozes and rollups.

## Consequences

- Zero network code or cloud storage is required, directly supporting `PRIVACY.md` and NDPA 2023 alignment.
- Database growth stays bounded on disk while preserving multi-day leak context.
