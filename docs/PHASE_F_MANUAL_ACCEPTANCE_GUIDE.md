# Phase F - Manual Windows GUI Acceptance Guide

Date: 2026-12-19
Applies to: Duplicate Hunter Pro 0.1.0 (NSIS x64 installer, unsigned)
Installer: `src-tauri\target\release\bundle\nsis\Duplicate Hunter Pro_0.1.0_x64-setup.exe`
Installer SHA-256: `E4F702A958230444B234FA84CB06493DADCEFDEA3371D6DBF47E9ECF15F5C6EA`
Built from commit: `9573d64` on `feature/multiformat-preview`

Result vocabulary (use exactly one per test):
**PASS** = directly observed working. **FAIL** = defect reproduced.
**NOT VERIFIED** = could not be executed. **BLOCKED** = needs an owner decision/input.

## 0. Preparation (do this first)

1. Verify the installer hash:
   `Get-FileHash "Duplicate Hunter Pro_0.1.0_x64-setup.exe" -Algorithm SHA256`
   It must equal the SHA-256 above. If not, stop - do not test a different build.
2. Make a **disposable working copy** of the test data (quarantine/purge tests will
   modify files):
   `robocopy C:\DHP-Test-Data\Documents\DHP-GUI-Test-Data\dataset C:\DHP-Test-Data\Documents\DHP-GUI-Test-Data\gui-run /E`
   The original `dataset` folder stays untouched as the reference.
3. Record the baseline hashes of the working copy:
   `Get-ChildItem C:\DHP-Test-Data\Documents\DHP-GUI-Test-Data\gui-run -Recurse -File | Get-FileHash -Algorithm SHA256 | Export-Csv baseline.csv`
4. Reference expectations: `docs/PHASE_F_TEST_DATA_REPORT.md`
   (33 files, 4 groups, 11 duplicates, 22 unique contents).

| Test | Steps | Expected result | PASS/FAIL/NOT VERIFIED/BLOCKED |
| --- | --- | --- | --- |
| A1 | Run the installer, choose per-user install, finish | Installs without admin prompt; Start Menu shortcut with the official icon | |
| A2 | Launch from the shortcut | Window opens on the Scan Files page, no blank page, no console | |
| A3 | Open Settings, switch Arabic | UI switches to Arabic with RTL layout | |

## 1. Scan workflow

| Test | Steps | Expected result | Result |
| --- | --- | --- | --- |
| B1 | Scan page -> Add Folder -> `gui-run` | Folder appears with its full path; no error | |
| B2 | Add the same folder again | Duplicate is prevented (clear message or ignored, no second entry) | |
| B3 | Add an inaccessible/nonexistent path (e.g. `Z:\nope`) | Clear validation error; path not silently discarded | |
| B4 | Remove the folder, add it back, press Start Scan | Scan starts; button state changes; progress appears | |
| B5 | Press Cancel during the scan, then start again | Scan stops promptly; status shows Cancelled (never Completed); no corrupt data | |
| C1 | Let a scan of `gui-run` complete | Progress counters increase (files discovered, directories, bytes); status Completed | |
| C2 | Check the Files/Errors counters | Errors = 0 for this dataset (all files are readable) | |

## 2. Duplicate results (the core function)

| Test | Steps | Expected result | Result |
| --- | --- | --- | --- |
| D1 | Open Duplicate Results for the completed scan | Exactly **4 groups** are listed | |
| D2 | Count members | **11 duplicate files** total (4+3+2+2) | |
| D3 | Inspect group 1 | `pair-a.txt`, `pair-b.txt`, `nested\deeper\pair-c.txt`, `مجلد\نسخة.txt` together (27 B) | |
| D4 | Inspect group 2 | `triple-1.bin`, `triple-2.bin`, `triple-3.bin` (256 B) | |
| D5 | Inspect group 3 | `sample.png` + `sample-png-copy.png` (1,477 B) | |
| D6 | Inspect group 4 | `ملف عربي.txt` + `نسخة.txt` (20 B) | |
| D7 | Search for `same-size-1.dat` / `same-size-2.dat` | Both are listed as files but **not** grouped (same size, different content) | |
| D8 | Search for `unique-1.txt` / `unique-2.txt` | Not grouped | |
| D9 | Expand/collapse each group | Members show name, full path, size; no stale members after collapse | |
| D10 | Sort and filter the results | Sorting/filtering change the visible rows without errors | |
| D11 | Close the app, reopen it, open Scan History -> the scan | The same 4 groups are still there (persisted in SQLite) | |

## 3. Preview

| Test | Steps | Expected result | Result |
| --- | --- | --- | --- |
| F1 | Preview `sample.png` | Image shown; filename/size/extension correct | |
| F2 | Preview `sample.jpg` | Image shown | |
| F3 | Preview `sample.bmp` | Image shown | |
| F4 | Preview `sample.gif` | Image shown | |
| F5 | Preview `animated.gif` | Animated (frames observed changing) | |
| F6 | Preview a WebP file (create one if none exists) | Image shown | |
| G1 | Preview `sample.mp4` | Video plays with controls (play/pause/seek/volume/duration) | |
| G2 | Close the player, reopen it | Playback restarts cleanly; no leftover sound | |
| G3 | Preview `sample.webm` | Audio-only sample: document what is shown; do **not** mark video playback as verified | |
| G4 | Preview `sample.avi` | Either playback works, or a clear "codec unsupported" message (Chromium has no AVI support - a clear message is the expected outcome) | |
| H1 | Preview `sample.wav` | Audio player with play/pause/seek/volume/duration | |
| H2 | Preview `sample.mp3` | Same | |
| I1 | Preview `english-single.pdf` | Page rendered, page 1/1, zoom works | |
| I2 | Preview `english-multipage.pdf` | 3 pages, navigation works, page counter correct | |
| I3 | Preview `arabic.pdf` | The Arabic text is visible and readable in the rendered page (the Arabic is rasterized into an image - visual check only, text selection is not expected) | |
| I4 | Try a password-protected PDF (if you have one) | Clear "password/encrypted" message, no crash | |
| J1 | Preview `corrupted.png` | Clear error message; no broken image, no crash | |
| J2 | Preview `corrupted.pdf` | Clear error message | |
| J3 | Preview `misleading.mp4` (text file) | Clear error (content does not match the extension) | |
| J4 | Preview `unsupported.xyz` | "Unsupported format" message with the extension named | |
| J5 | Preview `empty.txt` | Empty state or clear message, no crash | |
| K1 | Open a preview, close it during loading, immediately open another file | The second file is shown correctly; no stale content from the first | |
| K2 | Rapidly switch between an image, a video and a PDF 10 times | No freeze, no console errors, no growing number of open handles | |
| K3 | Resize the window with a preview open | Dialog stays usable (responsive layout) | |

## 4. Localization

| Test | Steps | Expected result | Result |
| --- | --- | --- | --- |
| L1 | Arabic UI: Scan, Results, History, Quarantine, Preview | RTL direction, buttons aligned, texts not clipped, Arabic file paths readable | |
| L2 | English UI: same pages | LTR, alignment consistent, no clipped text | |
| L3 | Mixed Arabic/English file names | Rendered without mojibake (e.g. `ملف عربي.txt`) | |

## 5. Quarantine / restore / purge (working copy only)

| Test | Steps | Expected result | Result |
| --- | --- | --- | --- |
| M1 | Quarantine one member of a duplicate group | Explicit confirmation dialog first; file leaves its folder; visible in Quarantine page | |
| M2 | Try to quarantine the **last** member of a group | Refused with a clear message | |
| M3 | Restore the quarantined file | File returns to its original path with the original content (hash unchanged) | |
| M4 | Quarantine again, close the app during/after the operation, reopen | State is recovered; no file is lost; the operation log is consistent | |
| N1 | On a **dedicated throwaway copy only**: quarantine a file, then permanently purge it with confirmation | File is deleted from quarantine; operation recorded; clear confirmation required | |
| N2 | Check the operation history | Quarantine/restore/purge entries are all present and not deleted | |

## 6. Uninstall

| Test | Steps | Expected result | Result |
| --- | --- | --- | --- |
| O1 | Uninstall from Windows settings | App removed; Start Menu shortcut removed | |
| O2 | Check `%APPDATA%`/`%LOCALAPPDATA%` for the app database and quarantine | User data is **preserved** (by policy), not deleted silently | |

## 7. Data integrity after all tests

1. Recompute hashes of the working copy:
   `Get-ChildItem ...\gui-run -Recurse -File | Get-FileHash -Algorithm SHA256 | Export-Csv after.csv`
2. Compare with `baseline.csv` (or compare against `manifest.csv` for the untouched
   originals). Every file that was not deliberately quarantined/purged must have
   the same hash; no file must be missing or changed.
3. The original `dataset` folder must be byte-identical to `manifest.csv`.

**Stop immediately and report** if: any file changes or disappears without an
explicit operation, the app shows duplicate groups that are not real, a preview
shows a different file than the selected one, or the database reports errors.

## 8. Evidence to return

For each test: the result state, what you actually saw (screenshot when possible),
and for FAIL the exact reproduction steps. Do not mark anything PASS that you did
not observe yourself - automated tests are not GUI acceptance.

## 9. Phase F closure scripts (`scripts/phase_f/`)

Two owner-run scripts were added for the remaining human checks. They are not run by the agent.

| File | Purpose | Usage |
| --- | --- | --- |
| `scripts/phase_f/measure-preview-memory.ps1` | Samples working set and private bytes (app + WebView2 children) at each manually completed preview cycle and writes a timestamped CSV | `pwsh -NoProfile -File scripts/phase_f/measure-preview-memory.ps1 -Cycles 25` (then 50) |
| `scripts/phase_f/monitor-network.ps1` | Samples TCP/UDP endpoints of the app process tree, flags non-loopback endpoints as EXTERNAL, writes a CSV | `pwsh -NoProfile -File scripts/phase_f/monitor-network.ps1 -DurationSeconds 180` while using the app |
| `scripts/phase_f/OWNER_CHECKLIST.md` | Ordered checklist: reinstall the current installer, re-test PDF/GIF, English LTR review, memory, network | manual |

Neither script modifies the app or any file; they only read process and network tables. Run them on the installed build whose installer SHA-256 is `E4F702A958230444B234FA84CB06493DADCEFDEA3371D6DBF47E9ECF15F5C6EA`.
