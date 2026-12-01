# Rust Safety & Dependency Rules

- **No panics in production code:** Never use `unwrap()` or `expect()` outside `#[cfg(test)]` / test modules. Propagate errors with `?` and typed `thiserror` errors.
- **Document every `unsafe` block:** Every `unsafe` block must have a `// SAFETY:` comment right above it explaining the exact invariants that make it sound.
- **Wrap OS handles in RAII:** Win32 `HANDLE` values and similar OS resources must be wrapped in RAII types that close them reliably on `Drop`.
- **Justify new dependencies:** Do not add a new crate or npm package without a one-line justification in the PR/commit summary. Never add networking crates to `ra-core` or `ra-platform`.
