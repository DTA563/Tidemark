# Microsoft Store MSIX Packaging Blueprint

This directory contains the reference `AppxManifest.xml` for packaging Tidemark as a Windows MSIX app for Microsoft Store submission. Microsoft re-signs Store packages during ingestion, which gives standard users clean installation reputation without SmartScreen warnings.

## 1. Account Registration & Nigeria Eligibility Check

1. Register an individual developer account starting from the dedicated Microsoft Store portal: **[`https://storedeveloper.microsoft.com`](https://storedeveloper.microsoft.com)** -> **Get started for free** -> **Individual developer (free)**.
   - Microsoft's updated individual developer registration flow is free and uses government ID + selfie verification via your mobile phone. *(Avoid starting from legacy Partner Center links, which can still show the older $19 payment wall.)*
   - **Action required before submission:** Confirm that **Nigeria** is supported for your individual developer verification (government-issued Nigerian photo ID such as NIN/National ID, International Passport, or Driver's License + live selfie) and region during onboarding.
2. Reserved app name **Tidemark Memory Advisor** (`Store ID: 9PLLDZL4ZLJ3`, [`apps.microsoft.com/detail/9PLLDZL4ZLJ3`](https://apps.microsoft.com/detail/9PLLDZL4ZLJ3)) configured in `AppxManifest.xml`:
   - `Package/Identity/Name`: `DavidAbe.TidemarkMemoryAdvisor`
   - `Package/Identity/Publisher`: `CN=917FB16D-54FA-4A11-BB07-5CD018A95B77`
   - `PublisherDisplayName`: `David Abe`

## 2. Manifest & Asset Preparation

1. `AppxManifest.xml` holds the assigned Partner Center `Name` and `Publisher`; keep `Version` aligned (`<major>.<minor>.<patch>.0`) on each release.
2. Keep capabilities strictly minimal:
   - Only `<rescap:Capability Name="runFullTrust" />` (standard user, no admin elevation, no `internetClient` capability).
   - Verify `Executable="ra-app.exe"` matches the binary placed at the MSIX package root.
3. Store visual assets under `Assets\` (`StoreLogo.png`, `Square44x44Logo.png`, `Square150x150Logo.png`, `Wide310x150Logo.png`) are generated via `node scripts/render-brand-icons.mjs`.

## 3. Building & Local Verification

1. Build the release frontend and Rust binary (`npm --prefix ui run build` and `cargo build --release -p ra-app` — plain release build, never UPX).
2. Pack `target/msix/TidemarkMemoryAdvisor_<version>_x64.msix` using the helper script:
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build-msix.ps1
   ```
3. For local VM testing only, sign with a temporary dev certificate; for Store submission, upload the unsigned `.msix` / `.msixupload` directly to Partner Center so Microsoft signs it.
4. Test fresh install, upgrade, tray launch, `--minimized` behavior, and clean uninstall on clean Windows 10 (22H2) and Windows 11 VMs.

## 4. Human Approval Gate Before Submission

- Confirm `PRIVACY.md` URL and Store privacy declarations state zero data collection (`What we collect: nothing`).
- Note `runFullTrust` usage justification in Partner Center submission notes: Tidemark calls read-only Win32 memory APIs (`GetProcessMemoryInfo` with `PROCESS_QUERY_LIMITED_INFORMATION`, `GetPerformanceInfo`, `SHQueryUserNotificationState`) to advise the user on local memory leaks.
- **Stop for explicit project-owner review and approval before submitting to Partner Center or publishing.**
