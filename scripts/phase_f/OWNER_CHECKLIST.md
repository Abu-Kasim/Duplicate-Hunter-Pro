# Phase F - Owner Checklist (technical gap closure)

These are the checks that need a human in the Windows GUI session. Do them in this
order. For each item write PASS / FAIL / NOT VERIFIED and what you actually saw.

Installer for all tests:

```
src-tauri\target\release\bundle\nsis\Duplicate Hunter Pro_0.1.0_x64-setup.exe
SHA-256 E4F702A958230444B234FA84CB06493DADCEFDEA3371D6DBF47E9ECF15F5C6EA
size 3,332,107 bytes
```

## A. Reinstall the current build (required first)

The copy installed on this machine predates the PDF and GIF fixes.

| Step | Expected |
| --- | --- |
| A1. `Get-FileHash "Duplicate Hunter Pro_0.1.0_x64-setup.exe" -Algorithm SHA256` | equals the SHA-256 above |
| A2. Run the installer (per-user, no admin) | installs 0.1.0 over the old copy |
| A3. Launch from the Start Menu | window opens on Scan Files; version 0.1.0 is visible in Settings -> About the Developer |

Result: ______

## B. Re-test PDF and GIF on the installed build

Prepare a folder with two copies of one PDF (English or Arabic) and two copies of one GIF.

| Step | Expected |
| --- | --- |
| B1. Scan the folder and open Results | one PDF group and one GIF group |
| B2. Preview the PDF | page renders, page counter e.g. 1 / 3, next page renders, zoom buttons present |
| B3. Preview the GIF | the image appears (animation may not be observable in a screenshot) |
| B4. Close and reopen each preview | no stale content, no error |

Result: ______

## C. English LTR visual review

| Step | Expected |
| --- | --- |
| C1. Switch the UI to English (bottom of the sidebar) | all text switches to English, direction LTR |
| C2. Scan Files, Duplicate Results, Quarantine, Scan History, Settings (the five working sections) | no clipped text, no overlapping buttons, tables aligned |
| C3. Preview dialog | title, buttons and controls readable and aligned |
| C4. File paths and Arabic file names | displayed without mojibake, path direction readable |
| C5. Switch back to Arabic | RTL restored correctly |

Result: ______

## D. Memory across preview cycles (script prepared, not run)

```powershell
pwsh -NoProfile -File scripts/phase_f/measure-preview-memory.ps1 -Cycles 25
# open/close a preview in the app, press Enter here after each closed preview
# repeat with -Cycles 50 for the second measurement
```

| Item | Expected |
| --- | --- |
| Baseline recorded | CSV written with timestamps |
| After 25 cycles | recorded |
| After 50 cycles | growth from 25 to 50 is bounded, not linear |
| Errors in the app | none |

Result: ______ (attach the CSV paths)

## E. Network during use (script prepared, not run)

```powershell
pwsh -NoProfile -File scripts/phase_f/monitor-network.ps1 -DurationSeconds 180
# use the app while it runs: scan, preview, export, quarantine, restore
```

| Item | Expected |
| --- | --- |
| External endpoints | 0 (dhpmedia is local and must not count as internet) |
| Loopback/local endpoints | listed and explained |

Resource Monitor alternative: `resmon.exe` -> Network tab -> filter by the app processes.

Result: ______

## F. After all of the above

1. Record any FAIL with exact reproduction steps.
2. Decide: accept Phase F -> authorize the merge into `main` -> final installer.
