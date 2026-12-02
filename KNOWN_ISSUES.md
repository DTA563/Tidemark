# Known Issues & Windows Platform Notes

## 1. Windows SmartScreen Warning ("Windows protected your PC")

**Why it happens:** Microsoft Defender SmartScreen scores downloaded executables by *per-file reputation* (hash + signer). Early or unsigned GitHub Releases—and even newly signed releases right after a certificate change—have not accumulated download volume yet, so Windows may display *"Windows protected your PC"*.

**What to do safely:**
1. Verify the downloaded file's SHA-256 hash against `SHA256SUMS.txt` on the official [GitHub Releases](https://github.com/DTA563/Tidemark/releases) page (see [`SECURITY.md`](SECURITY.md)).
2. If the hash matches, click **More info** → **Run anyway**.

> [!CAUTION]
> **Never disable Windows Defender or your antivirus** to run Tidemark (or any software). If a release is ever flagged by an AV engine, check the release notes for the VirusTotal scan link or report it using the [False Positive issue template](.github/ISSUE_TEMPLATE/false_positive.md) so we can submit it directly to the vendor.

## 2. Smart App Control (Windows 11)

On Windows 11 devices where **Smart App Control** is turned **On** (evaluation/enforced), unsigned binaries from GitHub Releases may be blocked. Signed v1.0 releases (via SignPath Foundation / Microsoft Store MSIX) are planned to resolve this cleanly.

## 3. Antivirus False Positives (Developer Submission Process)

Tidemark is compiled as a plain Rust release binary (`lto = true`, `codegen-units = 1`, `strip = true`) with **no packers (no UPX)** and **no obfuscation**. If Windows Defender or another vendor flags a build:

- Maintainers submit the exact binary + source link through the **Microsoft Security Intelligence** developer file-submission portal (`https://www.microsoft.com/en-us/wdsi/filesubmission`) and publish VirusTotal results in the release notes.
- Community members can flag vendor detections via the [False Positive template](.github/ISSUE_TEMPLATE/false_positive.md).

## 4. Protected Processes (`AccessLevel::Limited`)

Because Tidemark runs strictly as a **standard user** using `PROCESS_QUERY_LIMITED_INFORMATION` (and never requests admin elevation), Windows denies memory queries for certain Protected Process Light (PPL), kernel, or elevated system services (for example `svchost.exe`, `csrss.exe`, `lsass.exe`, or `MsMpEng.exe`).

- In Tidemark, those rows display a calm lock icon and *"Windows doesn't let us read this one."*
- This is intentional least-privilege behavior, not a bug or a leak warning.

## 5. Microsoft Edge WebView2 Runtime

Tidemark uses the system **Microsoft Edge WebView2 Runtime** for its on-demand window (keeping the idle tray footprint small without bundling Chromium):

- **Windows 11:** Pre-installed on the OS.
- **Windows 10 (22H2):** Usually already installed via Windows Update or Edge; if missing, the NSIS installer bootstraps the official Microsoft Evergreen WebView2 Runtime, or you can install it directly from Microsoft.

## 6. First-Run "Learning your PC" State

Leak detection evaluates sustained growth over at least **60 minutes** of samples (and longer windows for browsers/IDEs/games). Right after a fresh install or after running **Delete everything**, Tidemark displays *"Learning your PC — check back in a few hours."* until enough baseline history has been collected.
