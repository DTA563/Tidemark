# ADR 0008: Store-First Windows Distribution with GitHub Releases and winget

- **Status:** Accepted

## Context

Unsolicited executables downloaded from the web face Windows SmartScreen reputation warnings and Windows 11 Smart App Control blocks, even when clean. As an independent Nigeria-based publisher (**David Abe**), Azure Artifact Signing is currently restricted to US/Canada individuals and US/Canada/EU/UK organizations, while commercial OV certificates still require building per-file SmartScreen reputation.

## Decision

Adopt a **Store-first distribution strategy** built on clean, verifiable release channels:
1. **GitHub Releases** as the canonical source of truth (per-user NSIS installer, portable ZIP, `SHA256SUMS.txt`, CycloneDX SBOM, and build provenance attestation), pursuing **SignPath Foundation** open-source Authenticode signing.
2. **Microsoft Store (MSIX)** as the primary warning-free consumer install channel once individual developer verification (government ID + selfie) and MSIX packaging are completed for signed `v1.0`.
3. **`winget` (`DTA563.Tidemark`)** via `microsoft/winget-pkgs` for power-user CLI installs, pointing only to official signed GitHub Release artifacts.

## Alternatives

- **Unsigned installers only:** Forces every user through SmartScreen prompts and fails under Smart App Control.
- **Third-party software download portals:** Introduces repackaging risk and fragments SmartScreen reputation across hashes.

## Consequences

- Pre-v1.0 GitHub Releases document SmartScreen verification transparently in `KNOWN_ISSUES.md` and `SECURITY.md` (hash verification, never disabling AV).
- Release cadence favors fewer, meaningful releases so per-file reputation accumulates rather than resetting frequently.
- Every release stays a **draft** behind an explicit human approval gate before signing or publishing.
