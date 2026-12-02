---
name: False positive report
about: Report an incorrect leak alert or an antivirus/SmartScreen detection
title: "[False Positive]: "
labels: false-positive
---

## Type of False Positive

- [ ] **Leak detection alert** (Tidemark flagged an app that was not leaking memory)
- [ ] **Antivirus / SmartScreen detection** (Windows Defender or another scanner flagged a release binary)

---

## Option A: Leak Detection False Positive

- **App name & executable path:** (e.g., `code.exe`, or redact username in path)
- **Publisher shown in Expert view:**
- **Observed growth & confidence:** (e.g., `+450 MB over 2 h`, `Medium` confidence)
- **What you were doing:** (e.g., indexing a large repo, rendering video, normal tab usage)
- **Optional CSV snippet:** You can export data via **Settings → Data → Export CSV** and attach or paste the relevant rows (review and redact any app names you do not want public).

---

## Option B: Antivirus / SmartScreen False Positive

- **Tidemark release version & artifact filename:** (e.g., `Tidemark_0.1.0_x64-setup.exe`)
- **SHA-256 hash of the file:** (from `Get-FileHash <file> -Algorithm SHA256`)
- **Scanner / vendor name & detection string:**
- **Downloaded from:** (`https://github.com/DTA563/Tidemark/releases` / other)
