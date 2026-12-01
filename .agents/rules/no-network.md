# Zero-Network Posture (v1)

- Tidemark v1 makes **zero network calls**. Everything stays strictly local on the user's PC.
- Do not add `reqwest`, `hyper`, `ureq`, `tokio-tungstenite`, Tauri `http` or `shell` plugins, or any telemetry/analytics SDK.
- Do not load remote URLs, remote fonts, remote images, or CDN assets in the webview; keep CSP locked to `default-src 'self'`.
- If a feature or fix appears to require network access, **stop and ask** the user before introducing any networking code or capability.
