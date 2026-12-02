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
