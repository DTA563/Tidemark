# Windows Release & Trust Runbook

This runbook governs every public release of Tidemark (publisher: **David Abe**, repository: `https://github.com/DTA563/Tidemark`). It aligns with the `win-release` skill checklist and [`docs/THREAT_MODEL.md`](THREAT_MODEL.md).

---

## 1. Build Hygiene

- **Plain Rust release binary only:** `[profile.release]` uses `lto = true`, `codegen-units = 1`, `strip = true`, and `opt-level = "z"`. **Never** pack or obfuscate binaries with UPX or similar packers.
- **Executable version metadata:** Confirm `crates/ra-app/tauri.conf.json` populates `productName`, `version`, `publisher` (`"David Abe"`), `copyright`, `shortDescription`, `longDescription`, `category`, `license`, and `homepage`.
- **Per-user NSIS installer:** Targets `%LOCALAPPDATA%\Programs\Tidemark` (`installMode: "currentUser"`), never requests administrator elevation, and registers a standard Windows uninstall entry.
- **Supply-chain hardening:**
  - Keep `Cargo.lock` and `ui/package-lock.json` committed.
  - Install JS dependencies strictly with `npm --prefix ui ci --ignore-scripts`.
  - **GitHub Actions SHA-pinning recommendation:** Before `v1.0.0`, pin all third-party actions in `.github/workflows/ci.yml` and `.github/workflows/release.yml` (such as `actions/checkout`, `dtolnay/rust-toolchain`, `Swatinem/rust-cache`, `actions/setup-node`, `EmbarkStudios/cargo-deny-action`, `tauri-apps/tauri-action`, and `actions/attest-build-provenance`) to full 40-character commit SHAs with version comments.

---

## 2. Pre-Release Checklist

### A. Version & CI Verification
1. Bump version consistently in `Cargo.toml`, `crates/ra-app/tauri.conf.json`, `ui/package.json`, and `packaging/winget/*.yaml` (and `packaging/msix/AppxManifest.xml` when updating MSIX).
2. Update [`CHANGELOG.md`](../CHANGELOG.md) in Keep-a-Changelog format (`[X.Y.Z] - YYYY-MM-DD`).
3. Confirm CI is completely green on `main`:
   - `cargo fmt --check`
   - `cargo clippy --all-targets -- -D warnings`
   - `cargo test --workspace` (including the 15-trace replay gate `P=1.00 / R=1.00`)
   - `cargo deny check`
   - `npm --prefix ui run typecheck`
   - `npm --prefix ui test`
   - `npm --prefix ui run build`
   - `node .agents/skills/glass-ui/scripts/contrast.mjs` (`0` failing pairs)
   - Playwright + `@axe-core/playwright` E2E suite (`0` critical/serious violations)

### B. Draft Release, SBOM & Checksums
4. Push a release tag `vX.Y.Z` (or dispatch the release workflow) to build into a **draft** GitHub Release:
   - Per-user NSIS installer (`Tidemark_<version>_x64-setup.exe`)
   - Portable ZIP (`tidemark-v<version>-windows-x64-portable.zip` containing `ra-app.exe`, `README.md`, `PRIVACY.md`, `LICENSE-MIT`, `LICENSE-APACHE`)
   - CycloneDX SBOM (`cargo cyclonedx --format json` -> `tidemark-sbom.json`)
   - `SHA256SUMS.txt` over installer, portable ZIP, and SBOM
   - Build provenance attestation (`actions/attest-build-provenance`)

### C. Explicit Human Approval Gate (Mandatory)
5. **STOP before signing or publishing.** The release **must remain a draft** until the project owner (**David Abe**) explicitly reviews the build outputs, SBOM, and provenance attestation and approves code signing and publication.

---

## 3. Code Signing & Store Registration

### SignPath Foundation (Open-Source Authenticode Signing)
- **Prerequisite checks before applying:** Public GitHub repository (`DTA563/Tidemark`), OSI-approved license (`MIT OR Apache-2.0`), `README.md`, and tagged release workflow producing verifiable artifacts.
- Once approved by SignPath, connect the gated signing step in `.github/workflows/release.yml` so release tags require maintainer approval before signing `ra-app.exe` and the NSIS installer.

### Microsoft Store (MSIX Individual Developer Registration)
- Microsoft Store re-signs submitted MSIX packages, removing SmartScreen friction for Store users.
- **Individual developer registration check:** Confirm **Nigeria** eligibility and complete Microsoft Partner Center individual verification (government ID + selfie verification in the free individual flow) before reserving `"Tidemark"` and uploading `packaging/msix/` packages.
- Keep `AppxManifest.xml` configured as `runFullTrust` standard user only (no elevation).

### Signature Verification
6. Verify every signed binary and installer locally before publishing:

   ```powershell
   signtool verify /pa .\Tidemark_<version>_x64-setup.exe
   ```

---

## 4. Clean VM Install, Upgrade & Uninstall Matrix

7. Test the draft artifacts on clean **Windows 10 (22H2)** and **Windows 11** VMs (standard user account, Windows Defender enabled):
   - Fresh per-user NSIS install into `%LOCALAPPDATA%\Programs\Tidemark` (confirm no UAC elevation prompt).
   - Portable ZIP launch from a user folder.
   - First-run onboarding, opt-in `"Start with Windows"` (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` -> `"<exe>" --minimized`), tray minimize/restore, and clean reboot with `--minimized`.
   - In-place upgrade from the previous version preserving `%LOCALAPPDATA%\Tidemark\data.db`.
   - Clean uninstall via Windows Settings (`Apps & features`) verifying Run key and program directory removal.
   - Smart App Control check on Windows 11 (for signed releases).

---

## 5. VirusTotal & False-Positive Clearance

8. Scan the installer and portable ZIP on **VirusTotal** and record the scan permalink/summary in the GitHub Release notes.
9. If Windows Defender or any AV vendor flags a release artifact:
   - Submit the exact signed file, source repository link, and CI build run link via the **Microsoft Security Intelligence developer submission portal** (`https://www.microsoft.com/en-us/wdsi/filesubmission`) and equivalent vendor portals.
   - **Never** tell users to disable Windows Defender or antivirus software.

---

## 6. Publish & Downstream Distribution

10. Update [`PRIVACY.md`](../PRIVACY.md), [`KNOWN_ISSUES.md`](../KNOWN_ISSUES.md), and [`README.md`](../README.md) if any behavior, storage path, or signing status changed.
11. Publish the approved GitHub Release (keep releases infrequent and meaningful so SmartScreen per-file reputation can accumulate cleanly).
12. Submit the signed MSIX package in Microsoft Partner Center (Store).
13. Open a pull request to `microsoft/winget-pkgs` using the templates in `packaging/winget/` with the exact `InstallerSha256` from `SHA256SUMS.txt`.
