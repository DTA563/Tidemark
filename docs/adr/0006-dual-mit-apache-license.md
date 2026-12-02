# ADR 0006: Dual MIT OR Apache-2.0 License

- **Status:** Accepted

## Context

Tidemark requires an open-source license that supports Rust ecosystem conventions, enables free open-source Authenticode signing (such as SignPath Foundation), and gives users and contributors clear legal terms without restricting enterprise or personal adoption.

## Decision

Dual-license Tidemark under **`MIT OR Apache-2.0`** (`LICENSE-MIT` and `LICENSE-APACHE`), matching `Cargo.toml` (`license = "MIT OR Apache-2.0"`), with `Copyright 2026 David Abe`.

## Alternatives

- **AGPL-3.0:** Discourages proprietary forks, but adds friction for contributors, corporate users, and some ecosystem integrations.
- **MIT only:** Simpler single file, but lacks Apache-2.0's explicit patent grant and indemnification clauses.

## Consequences

- Compatible with virtually the entire Rust crate ecosystem (verified automatically via `cargo deny check`).
- Satisfies OSI-approved open-source requirements for SignPath Foundation and community contributions.
