# Privacy Policy

Tidemark runs completely locally on your Windows PC. **What we collect: nothing.**

## Publisher

- **Publisher / Maintainer:** David Abe
- **Official Repository:** [https://github.com/DTA563/Tidemark](https://github.com/DTA563/Tidemark)

## Local-Only Data Inventory

Tidemark does not create accounts, send analytics, phone home, or transmit telemetry. Every piece of information Tidemark observes stays in your Windows user profile:

| Data | Storage Location | Default Retention | Leaves Your Device? |
|---|---|---|---|
| Process names, executable paths, publishers, and memory metrics (`commit_bytes`, `private_ws_bytes`, system totals) | Local SQLite database (`%LOCALAPPDATA%\Tidemark\data.db`, WAL mode) | **14 days** (configurable from **1 to 90 days**; one-click **Delete everything** wipe; user-triggered CSV export) | **No** |
| App preferences, alert sensitivity, and per-app snoozes or ignores | Local SQLite database (`%LOCALAPPDATA%\Tidemark\data.db` `setting` and `snooze` tables) | Until you run **Delete everything** or uninstall | **No** |
| Local crash log (UTC timestamp, panic message, source file/line only — zero process names or PII) | `%LOCALAPPDATA%\Tidemark\crash.log` | **7 days** (pruned automatically on startup) | **Only if you manually copy and paste it into a bug report** |
| Opt-in autostart setting (off by default) | Windows Registry `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value `Tidemark` (`"<exe>" --minimized`) | Until disabled in Settings or uninstalled | **No** |

## Network & Telemetry Posture

- **Zero network code in v1:** Tidemark makes no outbound or inbound network requests. HTTP client crates (`reqwest`, `hyper`, `ureq`) are explicitly banned in `deny.toml`, and the Tauri webview Content Security Policy restricts all resources to `'self'`.
- **No silent background uploads:** Even crash logs stay strictly on disk unless you choose to open and share them in an issue report.

## Your Controls (NDPA 2023 Alignment)

Tidemark is designed in plain-language alignment with data-minimization and user-control principles, including the **Nigeria Data Protection Act (NDPA) 2023**:

- **No off-device collection or third-party processors:** Because David Abe / Tidemark collects zero personal data on any remote server, no data leaves your computer or crosses borders.
- **Transparency & purpose limitation:** Tidemark reads only process names, executable paths, publishers, and memory counters to tell you when an app is steadily growing in memory.
- **Access & portability:** You can export your local memory history at any time via **Settings → Data → Export CSV** (`tidemark-history.csv`).
- **Erasure ("Delete everything"):** You can wipe all stored history, alerts, snoozes, and settings at any time via **Settings → Data → Delete everything** (or by deleting `%LOCALAPPDATA%\Tidemark\`).
- **Retention control:** Shorten or extend local history between **1 and 90 days** in **Settings → Data**.

## Contact

For privacy questions or concerns, open a discussion or issue at [https://github.com/DTA563/Tidemark/issues](https://github.com/DTA563/Tidemark/issues), or report sensitive matters privately via [GitHub Security Advisories](https://github.com/DTA563/Tidemark/security/advisories/new).
