# Security Policy

## Reporting a Vulnerability

Please report security vulnerabilities privately using GitHub Security Advisories (**"Report a vulnerability"**):

- [https://github.com/DTA563/Tidemark/security/advisories/new](https://github.com/DTA563/Tidemark/security/advisories/new)

**Please do not open public GitHub issues for security bugs.**

- **Acknowledgement target:** Within **72 hours**.
- **Supported versions:** Latest release only.

## Security Architecture & Least Privilege

Tidemark is built to minimize attack surface by omitting risky capabilities:

- **Zero network requests in v1:** No telemetry, no cloud sync, no remote webview URLs, and HTTP client crates (`reqwest`, `hyper`, `ureq`) banned in [`deny.toml`](deny.toml).
- **Standard-user execution:** Tidemark never requests administrator elevation (`requireAdministrator`). Process handles are opened solely with `PROCESS_QUERY_LIMITED_INFORMATION`.
- **Read-only memory advisor in v1:** Tidemark never terminates processes, injects into other processes, or modifies memory.
- **Hardened Tauri 2 boundary:** Strict CSP (`default-src 'self'`), minimal capabilities in [`crates/ra-app/capabilities/default.json`](crates/ra-app/capabilities/default.json), no `shell` / `http` / broad `fs` scopes, and validated IPC inputs. See [`docs/THREAT_MODEL.md`](docs/THREAT_MODEL.md) for the full STRIDE summary.

## Verifying Release Artifacts

Before running an installer or portable archive downloaded from [GitHub Releases](https://github.com/DTA563/Tidemark/releases):

1. **Verify the SHA-256 checksum** against `SHA256SUMS.txt` attached to the release:

   ```powershell
   Get-FileHash .\Tidemark_0.1.0_x64-setup.exe -Algorithm SHA256
   Get-Content .\SHA256SUMS.txt
   ```

2. **Verify the Authenticode signature** (once Authenticode-signed builds are published):

   ```powershell
   signtool verify /pa .\Tidemark_0.1.0_x64-setup.exe
   ```

3. **Inspect the CycloneDX SBOM** (`tidemark-sbom.json`) and GitHub build provenance attestation attached to the release.

---

## Code Signing Policy

Free code signing provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org).

### Status
- **Pending SignPath Foundation enrollment:** `v0.1.0` was published unsigned as an early preview. Authenticode signing will apply to official Windows releases starting with the first release cut after SignPath approval.

### What is Signed
- **Platform:** Windows (`x64`).
- **Artifacts:** Only official release binaries built directly from the public repository (`https://github.com/DTA563/Tidemark`) via our automated GitHub Actions release workflow ([`.github/workflows/release.yml`](.github/workflows/release.yml)) — specifically the per-user NSIS installer (`Tidemark_<version>_x64-setup.exe`) and the standalone application executable (`ra-app.exe`).
- Local developer builds and unrelated third-party binaries are never signed.

### Build & Signing Pipeline
1. Changes land on `main` through reviewed commits and pass automated CI gates ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)).
2. A tagged release triggers `.github/workflows/release.yml` on GitHub Actions to build unsigned draft artifacts, CycloneDX SBOM, and SLSA build provenance attestation.
3. Draft artifacts are submitted to SignPath.io for Authenticode signing.
4. A designated Approver manually reviews the draft build and approves the signing request using Multi-Factor Authentication (MFA) before SignPath signs via Hardware Security Module (HSM).
5. Signed binaries are verified with `signtool verify /pa`, re-hashed into `SHA256SUMS.txt`, and published.

### Team Roles
- **Authors / Committers:** David Abe ([`@DTA563`](https://github.com/DTA563))
- **Reviewers:** David Abe ([`@DTA563`](https://github.com/DTA563))
- **Approvers:** David Abe ([`@DTA563`](https://github.com/DTA563), MFA enabled on GitHub and SignPath)

### Privacy Policy
> "This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it."

In v1, Tidemark has zero network code, zero telemetry, and makes no network requests of any kind. See [`PRIVACY.md`](PRIVACY.md) for the full local data inventory.
