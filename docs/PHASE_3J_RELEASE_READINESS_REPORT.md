# Phase 3J Release Readiness Report

Date: 2026-12-18 · Version 0.1.0 (Beta) · Windows 11 x64

## 1. Project status summary

Duplicate Hunter Pro 0.1.0 is a local-first Windows desktop application
(Rust + Tauri 2 + React + TypeScript + SQLite + BLAKE3) with a working
scanner, exact duplicate detection, quarantine/restore/purge, an audit log,
crash recovery and an English/Arabic UI. Phase 3J accepted the Beta on its
technical scope. This closure task verified what can be verified in this
environment and documents the rest honestly.

## 2. Windows clean machine validation

**Executed on this developer machine (not a clean machine):**

| Check | Result |
| --- | --- |
| Installer SHA-256 | `3D6388141D7166A686DB43FD9B84906E6323A99A01B14C4326047FB1030F2104` (matches the baseline) |
| Before install: program folder / registry entry / Run key / services / scheduled tasks | none / none / none / 0 / 0 |
| Silent install (no administrator rights needed; per-user) | installs to `%LOCALAPPDATA%\Duplicate Hunter Pro` |
| First launch after install | window opened, title "Duplicate Hunter Pro" |
| Uninstall | program folder and registry entry removed |
| After uninstall: services / scheduled tasks / Run key | 0 / 0 / none |
| User data after uninstall | preserved in `%APPDATA%\com.duplicatehunter.pro` |

**Not executed: install on a genuinely clean Windows machine.** No second
device or VM is available. Verification plan for whoever has one:

1. Fresh Windows 11 VM (no Rust, Node or build tools).
2. Verify the installer SHA-256, run it as a standard user.
3. Confirm the setup wizard, then launch: window, dashboard, language switch.
4. Run one scan of a sample folder, quarantine and restore one file.
5. Uninstall; confirm the program folder and registry entry are gone and
   `%APPDATA%\com.duplicatehunter.pro` remains.
6. Reinstall and confirm the previous scan history is listed.

## 3. Arabic RTL review

Reviewed by rendering the real React UI in the embedded Chromium browser and
switching the language to العربية (programmatic checks plus captured
screenshots). Pages reviewed: Dashboard, Scan Files, Duplicate Results,
Image Similarity, Video Analysis, Quarantine, Scan History, Settings.

- `<html dir="rtl">` on every page; headings in Arabic on every page.
- Sidebar mirrors to the right edge; navigation order flows right-to-left.
- Cards, badges and buttons are mirrored consistently (logical CSS
  properties: `border-e`, `ms-`, `me-`, `text-start`).
- Automated clipping check (visible overflow where `scrollWidth >
  clientWidth`): **0 issues on all 8 pages**.
- File paths are forced `dir="ltr"` so paths stay readable in Arabic layout
  (code-level; no paths are rendered in the browser preview without a backend).
- Screenshot captured (see browser export reference in the session log).

Limitation: this is Chromium via the embedded browser, not the WebView2
window; it validates layout and direction but not the final desktop rendering.

## 4. English LTR review

Same method in English:

- `<html dir="ltr">`, English headings on all 8 pages.
- Sidebar on the left, consistent alignment, no mixed-direction text.
- Automated clipping check: **0 issues on all 8 pages**.
- Screenshot captured.

The language choice persists across reloads (`localStorage`, verified: after
reload `dir = rtl`, `dhp.language = ar`).

## 5. Installer signing assessment

The installer is currently **unsigned**.

| Option | Requirements | Pros | Cons |
| --- | --- | --- | --- |
| OV code signing certificate | Verified legal identity, private key on hardware token/HSM (required for new certificates) | Cheapest certificate route; trusted publisher name | SmartScreen reputation builds over downloads |
| EV code signing certificate | Stronger identity checks, hardware key | Historically immediate SmartScreen reputation | Higher cost, stricter issuance |
| Azure Trusted Signing (cloud) | Microsoft account, identity validation, subscription | No hardware token, CI-friendly | Subscription cost, Microsoft-managed trust |
| Self-signed certificate | None | Free | Not trusted by Windows; useless for distribution |

Operational notes:

- Sign with `signtool sign /fd SHA256 /tr <timestamp server> /td SHA256 <installer>`
  and verify with `signtool verify /pa /v`.
- Tauri supports signing through `bundle.windows` settings
  (`certificateThumbprint`, `digestAlgorithm`, `timestampUrl`) or a custom
  `signCommand`.
- Timestamping keeps the signature valid after the certificate expires.
- Until signed, users will see SmartScreen warnings; the published SHA-256 is
  the only integrity check available to them.
- Signing also matters for any future automatic update mechanism.

No certificate was purchased and nothing was signed (as instructed).

## 6. Distribution channels assessment

| Channel | Requirements | Advantages | Risks |
| --- | --- | --- | --- |
| Direct download from the website | Hosting, HTTPS, checksum publication, update communication | Full control, own branding | Bandwidth cost, SmartScreen warnings, no auto-update |
| GitHub Releases | Public repository (the project is **not** a git repository yet), release assets | Free hosting, versioned assets, checksum alongside, community trust | Public source exposure policy must be decided |
| winget | Public manifest with installer URL + SHA-256, review | Easy install/upgrade for users | Review process; unsigned installers may be flagged; needs a stable URL |
| Microsoft Store | MSIX/Appx packaging, certification, Store signing | Best trust and update story | Packaging work, certification delays |
| Chocolatey / Scoop | Community package scripts | Developer reach | Third-party maintenance |

Recommendation: start with GitHub Releases (or direct download) plus a
published SHA-256; add winget after code signing; defer the Store.

## 7. Executed tests and results

| Check | Result |
| --- | --- |
| `cargo fmt --check` | OK |
| `cargo check` | OK, no warnings |
| `cargo test` | **119 passed, 0 failed** (20 unit + 21 database + 14 hash + 8 parallel + 31 quarantine/security + 12 reliability + 13 scanner + 1 beta acceptance) + 14 ignored heavy tests |
| `cargo build --release` | OK |
| `cargo audit` | 0 vulnerabilities (401 crates) |
| `npm run typecheck` | OK |
| `npm run build` | OK |
| `npm test` | 10 passed |
| `npm audit` | 0 vulnerabilities |

## 8. Issues found and fixes

- No new defect was found in this closure task. No source file was changed.
- Previously fixed during 3J acceptance (for context): corrupted rename
  targets caused by unaligned struct writes and a missing NUL terminator in
  `FILE_RENAME_INFORMATION`. After the fix: 15/15 runs of the failing test and
  3/3 full-suite runs passed.

## 9. Installer fingerprint

No new installer was produced in this task. The current artifact remains:

- File: `Duplicate Hunter Pro_0.1.0_x64-setup.exe`
- Size: 2,443,023 bytes
- SHA-256: `3D6388141D7166A686DB43FD9B84906E6323A99A01B14C4326047FB1030F2104`

## 10. Remaining tasks

Human steps:

1. Install and run on a clean Windows machine (plan above).
2. Visually review the WebView2 window in Arabic and English.
3. Decide and (optionally) purchase code signing.
4. Choose the distribution channel.

Documented technical risks kept open in `docs/BETA_RISKS.md`: insufficient disk
space during transfers, real power loss, single-instance assumption, source
change during a cross-volume copy, no secure erase on SSD, HDD performance,
very large scans, unsigned installer.

## 11. Final recommendation

**Release Ready for limited Beta distribution** (unsigned, SHA-256 verified,
documented limitations) and **Not Ready for general availability** until the
clean-machine validation, the visual review on the real WebView2 window and
the signing decision are closed. The Beta technical scope itself is accepted;
no further code changes are required for Beta.
