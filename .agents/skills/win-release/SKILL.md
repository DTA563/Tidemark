---
name: win-release
description: Use when preparing a Windows release, version bump, changelog, SBOM, code signing verification, VirusTotal check, or Microsoft Store / winget distribution package.
---

# Windows Release & Trust Checklist

## Build Hygiene
- Plain Rust release build only (`lto = true`, `codegen-units = 1`, `strip = true`). Never pack or obfuscate with UPX.
- Populate exe version resource metadata (company/publisher, product name, description, version, copyright) in Tauri bundler config.
- Per-user NSIS installer (`%LOCALAPPDATA%\Programs\Tidemark`), no admin elevation prompt, standard uninstall entry.

## Pre-Release Verification Steps
1. Bump version and update `CHANGELOG.md` (Keep-a-Changelog format).
2. Confirm CI is completely green (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny check`, `npm run typecheck && npm run lint && npm test`, `npx playwright test`).
3. Generate SBOM (`cargo-cyclonedx`) and publish SHA-256 checksums.
4. Build via the tag workflow (`v*`) into a draft release.
5. **Human approval gate:** Stop before signing or publishing any release so the project owner approves signing (SignPath Foundation / Microsoft Store MSIX).
6. Verify signature (`signtool verify /pa`).
7. Test fresh install, upgrade, and uninstall on clean Win 10 (22H2) and Win 11 VMs.
8. Scan release artifacts on VirusTotal and record the result in release notes; if flagged, use the vendor/Microsoft Security Intelligence developer false-positive portal—never tell users to disable AV.
9. Update `PRIVACY.md` / `KNOWN_ISSUES.md` / `README.md` if behavior changed, then submit Store / `winget` PR (`microsoft/winget-pkgs`).
