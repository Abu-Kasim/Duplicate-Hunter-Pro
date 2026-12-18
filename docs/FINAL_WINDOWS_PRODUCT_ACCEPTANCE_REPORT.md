# Final Windows Product Acceptance Report

Date: 2026-12-18 · Version 0.1.0 (Beta) · Windows 11 x64 · WebView2 159.0.4402.55
Verification-only task: no code, config, branch, installer or user data was changed.

## Executive Summary

Technical-level checks pass: branch integrity is clear, the existing installer
is authentic (SHA-256 verified) but predates 12 commits, and install / launch /
uninstall work correctly with the official icon. The backend suites
(155 Rust tests, 25 frontend tests) pass.

**Every functional test that requires driving and observing the WebView2
window is NOT VERIFIED or BLOCKED**: this environment cannot click the GUI or
capture its content. In particular, duplicate detection, media playback and
PDF rendering inside the real application were not observed. The product is
therefore **not declared Production Ready**.

## T-01 Git and Branch Integrity

Environment: local repository. Steps: `git branch -v`, merge-base, logs.

| Branch | Tip | Content since the common base |
| --- | --- | --- |
| `main` | `791bd3e` | Older product state |
| `feature/multiformat-preview` | `5d9e110` | All product code through Phase C (B/C fixes in its history) + Office exclusion |
| `audit/deep-project-audit` | `5434647` | Reports only (`0f74bb4`, `5434647`) |
| `fix/runtime-reliability` | `7ba4dcf` | Runtime fixes (`630e3f7`), independent verification (`d090c19`), IV-01 repair (`5797f37`), docs (`512babb`, `7ba4dcf`) |

- Common ancestor of all three: **`5d9e110`**.
- Shared by all: the product through `5d9e110`.
- Only on the audit branch: the audit reports.
- Only on the fix branch: the runtime/IV-01 work.
- Natural future merge point: `fix/runtime-reliability` into
  `feature/multiformat-preview` (or both into `main`) after review - **not done**.

Result: **PASS** (documented; no merge performed).

## T-02 Build and Installer Identity

| Item | Actual |
| --- | --- |
| Installer | `Duplicate Hunter Pro_0.1.0_x64-setup.exe` |
| Size | 2,803,031 bytes |
| SHA-256 | `928B0EBC6A8F189DA19737F1275E76C7A777AB3F0B1BFAC2D67168266A3AFA5D` (matches the validation build) |
| Source commit | `de21f22` |
| Commits it does NOT contain | 12 (`de21f22..HEAD`), including Phase B acceptance fixes, PDF support, runtime reliability fixes and IV-01 |
| Rebuild | Not performed (forbidden in this phase) |

Result: identity **PASS**; "represents the current version" **FAIL** (documented
mismatch). It cannot be used to accept the current code.

## T-03 Duplicate Detection (functional)

Steps: the GUI workflow (select folder → scan → results) cannot be driven.
Evidence available: `tests/workflow_tests.rs` and
`tests/duplicate_detection_tests.rs` (executed in `cargo test`, passing):
byte-verified fixtures, no false positives or misses, correct counts,
consistent after reopening the database.

Result: backend **PASS**; GUI **NOT VERIFIED**.

## T-04 Video and Audio (WebView2)

MP4 H.264/AAC, WebM, MOV, AVI, MKV and MP3/WAV/OGG/FLAC/M4A playback, pause,
seek, volume and switching in the real window could not be observed.
Earlier protocol-level tests only prove byte serving, not playback.

Result: **NOT VERIFIED** (no playback was ever observed).

## T-05 PDF (WebView2)

Rendering, navigation, zoom, Arabic text, password handling and the
JavaScript/link behaviour inside the Tauri window could not be observed. No
real Arabic, encrypted, image or embedded-JS PDF fixture exists either.
Backend streaming and hardening tests pass; that is not visual rendering.

Result: **NOT VERIFIED**.

## T-06 Memory and Resource Lifecycle

Only the idle baseline was measured (7 processes):

```
app process:        Working Set 28.8 MiB · Private WS 3.1 MiB · Private Bytes 4.2 MiB
whole process tree: Working Set 328.9 MiB · Private WS 76.1 MiB
```

The 25/50/100-cycle measurements (images, video, audio, PDF, switching,
closing while loading) require GUI interaction and WebView2 memory readings.

Result: baseline **PASS**; cycle measurements **NOT VERIFIED**. No leak claim.

## T-07 Network Monitoring

| Activity | Actual |
| --- | --- |
| Startup / idle (7 processes, 2 samples) | 0 TCP connections, 0 UDP endpoints - **PASS** |
| Scan, results, export, image/video/audio/PDF preview, quarantine, restore, purge | **NOT VERIFIED** (GUI cannot be driven) |

The local `dhpmedia` protocol is local IPC-like traffic, not an internet
connection. No DNS activity was observed at idle.

## T-08 Data Integrity

Engine-level (executed suites): scan acceptance cycle, quarantine, restore,
purge, reopen after forced close, backup/restore, replaced/missing file refusal
- all pass. GUI-level operations and real power-loss handling are not tested.

Result: engine **PASS**; GUI **NOT VERIFIED**.

## T-09 Arabic / English UI in WebView2

The Arabic RTL and English LTR layouts were checked in the embedded Chromium
browser earlier (no clipping, correct direction, persistence), but that is not
WebView2 evidence. **No genuine screenshot of the WebView2 content exists**:
attempts could not bring the window to the foreground without disturbing the
owner's session.

Result: **NOT VERIFIED** for WebView2.

## T-10 Installer and Uninstaller (executed now)

| Check | Actual | Status |
| --- | --- | --- |
| Silent per-user install (no admin) | installs to `%LOCALAPPDATA%` | PASS |
| Start Menu shortcut | created (1) | PASS |
| Official icon in the installed exe | extracted and visually confirmed (the project logo) | PASS |
| First launch | window "Duplicate Hunter Pro" | PASS |
| Uninstall | program folder, shortcut and registry entry removed | PASS |
| User data preserved | `%APPDATA%\com.duplicatehunter.pro` kept | PASS |
| Clean-machine install | no clean Windows environment available | NOT VERIFIED |

## Screenshots and Evidence

- Available: browser-rendered UI screenshots from the earlier QA (not
  WebView2), extracted icon images (exe, installer, installed exe), installer
  hash, command outputs saved in the session.
- Missing: any screenshot of the WebView2 application content. None is
  claimed.

## Failed Tests

- T-02 "installer represents the current version": FAIL (12 commits behind).

## Blocked Tests

- T-03 GUI, T-04, T-05, T-06 cycles, T-07 activities, T-09 WebView2 - blocked
  by the environment (no GUI automation or observation).

## NOT VERIFIED Items

Duplicate detection in the GUI; media playback; PDF rendering; memory cycles;
network during activities; WebView2 UI in both languages; clean-machine
installation; real power loss.

## Risk Matrix

| Risk | Severity | Status |
| --- | --- | --- |
| Installer does not contain the latest fixes | High (release) | Open - rebuild after acceptance |
| Core functions unverified in the GUI | High | Open - owner step |
| WebView2 memory behaviour unmeasured | Medium | Open |
| Arabic/English WebView2 layout unverified | Medium | Open |
| Earlier documented risks (disk full, power loss, single instance, source change, no secure erase, HDD) | Medium/Low | See `docs/BETA_RISKS.md` |

## Final Acceptance Decision

**NOT ACCEPTED for production.** The criteria that require real GUI
verification (duplicate detection, previews, PDF, resource lifecycle, data
operations through the app, WebView2 UI in both languages) are unmet and are
not claimed. What is accepted is the technical backend state: clean branches,
authentic installer, working install/uninstall, and passing automated suites.

Conditions before any acceptance: rebuild the installer from the merged
latest code and perform the owner GUI validation.
