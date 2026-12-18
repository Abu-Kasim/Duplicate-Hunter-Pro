# Windows Product Acceptance Report

Date: 2026-12-18 · Duplicate Hunter Pro 0.1.0 (Beta) · Windows 11 x64

Baseline correction: the repository's current commit is `9be6576`; the
installer under test (`6F78CCB0…213B58`) was built at commit `c08648a`.
No installer was rebuilt for this acceptance task.

Environment limitation (applies to Tests 1–3): the desktop window (WebView2)
cannot be driven or observed reliably from this automated session. UI
Automation exposes the controls inconsistently, no click was ever confirmed
to reach the React handler, and the window could not be brought to the
foreground for a screenshot without disturbing the owner's active desktop
session. No GUI result is claimed.

## TEST 1 — Actual duplicate scanning

| Requirement | State | Notes |
| --- | --- | --- |
| Install and launch | PASS | Installer hash matched; process starts with window title "Duplicate Hunter Pro" (title check only, no visual confirmation) |
| Select directory through the UI | NOT VERIFIED | Requires GUI interaction |
| Start scan from the UI | NOT VERIFIED | |
| Progress reporting | NOT VERIFIED | |
| Scan completion | NOT VERIFIED | |
| Results page navigation | NOT VERIFIED | |
| Correct duplicate groups / counts / paths / content equality | NOT VERIFIED | Displayed results were never observed |

Backend evidence exists but does not substitute for the GUI test:
`tests/duplicate_detection_tests.rs` (byte-verified fixtures, no false
positives/misses) and `tests/workflow_tests.rs` (scan → persist → retrieve →
paginate → expand → reopen). The owner-reported detection issue was **not
reproduced** in the backend.

Expected-results manifest: prepared inside the automated fixtures. Actual
displayed results: not obtained.

## TEST 2 — Visual preview

| Requirement | State |
| --- | --- |
| Open a duplicate group, select a member, click preview in the desktop app | NOT VERIFIED |
| JPEG / PNG / WebP / BMP through the GUI | NOT VERIFIED |
| Arabic filenames through the GUI | NOT VERIFIED |
| Missing, corrupted, unsupported, large files through the GUI | NOT VERIFIED |
| Error messages understandable, UI responsive | NOT VERIFIED |
| Genuine WebView2 screenshots | None captured |

The preview engine is implemented and unit-tested at the backend level
(7 tests: all four formats, unicode names, missing/unsupported/corrupted,
size and dimension limits, locked file). The Tauri command wrapper was not
exercised in a running window.

## TEST 3 — Arabic and English

Arabic RTL and English LTR rendering were previously checked in the embedded
Chromium browser (all 8 pages, no clipping, correct `dir` switching, language
persistence). Per this directive, a browser check is **not** accepted as
WebView2 validation, so:

| Requirement | State |
| --- | --- |
| Arabic RTL in the installed desktop app | NOT VERIFIED |
| English LTR in the installed desktop app | NOT VERIFIED |

## TEST 4 — Installer integrity

| Requirement | State | Evidence |
| --- | --- | --- |
| SHA-256 matches the documented release | PASS | Re-computed: `6F78CCB0926E733543EFAA37D65F6556F5DE94F34BA7B1BDC14665692F213B58` |
| Installer icon | PASS | Icon extracted from the installer and visually confirmed as the project logo |
| Application icon | PASS | Icon extracted from the installed executable and visually confirmed |
| Start Menu shortcut | PASS | Created on install, absent after uninstall |
| First launch | PASS | Process starts, window titled "Duplicate Hunter Pro" |
| Clean uninstall | PASS | Program folder, registry entry and shortcut removed |
| User data preservation | PASS | `%APPDATA%\com.duplicatehunter.pro` kept after uninstall |
| Clean-machine validation | NOT VERIFIED | No independent clean Windows environment available |

## Screenshots

Genuine desktop captures were taken, but the application window could not be
brought to the foreground (the desktop was in active use), so they show other
windows, not the product. No screenshot of the application's WebView2 content
is claimed or included.

## Test dataset

Prepared programmatically in the automated test suites (identical files with
different names, separate folders, multiple copies, same size/different
content, unique files, Arabic names, empty/binary/large files). A manual
dataset through the GUI was not created because the GUI workflow could not be
driven.

## Remaining owner requirements

1. Observe the desktop workflow (scan → results → preview) and confirm or
   send reproduction steps.
2. Approve the icon formally.
3. Decide signing and distribution.
4. Run the clean-machine installation.

## Final decision

**NOT READY for production acceptance.** The installer and uninstaller are
verified, but the two core product functions (duplicate scanning and visual
preview) have not been verified in the actual desktop application. Beta
technical scope stands; GUI acceptance remains open.
