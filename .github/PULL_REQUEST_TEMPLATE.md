## Summary

Describe what this PR changes and why.

## Verification Checklist

Run and verify all applicable checks before requesting review:

- [ ] `cargo fmt --check`
- [ ] `cargo clippy --all-targets -- -D warnings`
- [ ] `cargo test --workspace` (including 15-trace replay gate `P=1.00 / R=1.00`)
- [ ] `cargo deny check`
- [ ] `npm --prefix ui run typecheck`
- [ ] `npm --prefix ui test`
- [ ] `npm --prefix ui run build`
- [ ] `node .agents/skills/glass-ui/scripts/contrast.mjs` (`0` failing pairs)
- [ ] `npx --prefix ui playwright test` (`0` critical/serious axe violations)

## Security, Privacy & Trust Checks

- [ ] Zero `.unwrap()` / `.expect()` outside `#[cfg(test)]`
- [ ] Every `unsafe` block has a `// SAFETY:` comment
- [ ] No networking crates added; zero telemetry or off-device requests
- [ ] TypeScript bindings regenerated via `cargo test -p ra-core` if IPC models changed
- [ ] Relevant docs, `CHANGELOG.md`, or ADRs updated (if applicable)
