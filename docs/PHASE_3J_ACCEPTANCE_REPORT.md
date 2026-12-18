# Phase 3J — Beta Acceptance Report

Date: 2026-12-18 · Platform: Windows 11 x64 (NTFS C:, exFAT D:) · Version: 0.1.0

## 1. Method

The complete lifecycle was executed through the same backend functions the
Tauri commands call, on disposable data in temporary directories. The UI path
itself was **not** exercised: reliable WebView automation is not available in
this environment, and no visual check is claimed here.

The acceptance cycle (`src-tauri/tests/acceptance_tests.rs`):
scan → review groups → quarantine 2 files → close and reopen the database →
restore 1 file → quarantine it again → purge the re-quarantined copy → audit.

## 2. Executed tests and numeric results

### Acceptance cycle (all assertions passed)

| Step | Verified |
| --- | --- |
| Scan of 9 mixed files (pair, unicode pair, 3-file group, unique, empty) | 3 groups, 7 duplicate files, unique file never grouped |
| Quarantine of 2 files | 2 items moved, other copies stay, sources gone |
| Database close + reopen | No interrupted operations; both items still `quarantined` |
| Restore of 1 file | Restored, exact content, and a **new scan groups it with the original under the same BLAKE3 group hash** |
| Quarantine again | New item quarantined |
| Purge of that copy only | Item `purged`; the other quarantined copy kept; unregistered file in the quarantine folder untouched |
| Untouched originals | All contents unchanged (including Arabic unicode names and the empty file) |

### Database audit after the cycle

- `PRAGMA integrity_check` → `ok`
- `PRAGMA foreign_key_check` → 0 violations
- `files_count` equals actual membership; no group with < 2 members
- No false-positive members (member hash/size equal the group's)
- All stored hashes are 32-byte BLOBs
- Operation history preserved (≥ 4 operations, none deleted)
- Item states exactly `[restored, quarantined, purged]`
- No unfinished operations; the scan session is `completed`

## 3. Real defect found and fixed during acceptance

The reviewer's principle (passing tests are not proof) paid off: repeated
full-suite runs exposed an intermittent corruption of quarantine file names
(e.g. `ملف أول.bin` followed by garbage UTF-16 units), which made the restore
step fail with "file not found". Root cause and fix:

1. The `FILE_RENAME_INFORMATION` buffer was filled through an **unaligned
   `*mut` struct pointer** (undefined behaviour). Rewritten as explicit
   byte-wise writes using `offset_of!` (`handle_ops.rs`).
2. Filesystem filters read the rename target as a **NUL-terminated** string,
   but the buffer had no terminator after the name, so adjacent heap bytes
   were appended. The buffer now reserves one zero `u16` (the declared
   `FileNameLength` still excludes it).

Evidence after the fix: the previously failing test passed **15/15**
consecutive runs, and the full suite passed **3/3** consecutive runs
(118 Rust tests + 10 Vitest each time).

A false alarm during the investigation: a PowerShell loop matched `FAILED`
case-insensitively against `0 failed` and reported 12/12 failures that did
not exist. The loop was corrected to match `panicked` before drawing
conclusions.

## 4. Regression matrix (fresh runs)

| Check | Result |
| --- | --- |
| `cargo fmt --check` | OK |
| `cargo check` | OK, no warnings |
| `cargo test` | **118 passed, 0 failed** (×3 consecutive) + 14 ignored heavy tests |
| `cargo build --release` | OK |
| `cargo audit` | 0 vulnerabilities (401 crates) |
| `npm run typecheck` | OK |
| `npm run build` | OK |
| `npm test` | 10 passed |
| `npm audit` | 0 vulnerabilities |

## 5. Release package fingerprint

The installer was **rebuilt** after the defect fix, so the Phase 3I fingerprint
is superseded (it must not be reused):

| | |
| --- | --- |
| Installer | `Duplicate Hunter Pro_0.1.0_x64-setup.exe` |
| Size | 2,443,023 bytes |
| SHA-256 | `3D6388141D7166A686DB43FD9B84906E6323A99A01B14C4326047FB1030F2104` |
| Verified | Silent install → window opened ("Duplicate Hunter Pro") → silent uninstall removed the program |

Identity is consistent: 0.1.0 in `package.json`, `Cargo.toml`, `tauri.conf.json`;
product `Duplicate Hunter Pro`; identifier `com.duplicatehunter.pro`.

Documentation present: `RELEASE_NOTES.md`, `docs/USER_GUIDE.md`,
`docs/USER_GUIDE.ar.md`, `docs/BETA_RISKS.md`, `docs/RELEASE_CHECKLIST.md`.

## 6. Tests that could not be executed here

- Installing on a **clean Windows machine** (requires another device).
- **Visual** review of the Arabic (RTL) and English (LTR) UI.
- The end-to-end cycle **through the UI** (WebView automation is unreliable).
- HDD measurements; a real power cut.

These are recorded as pending in `docs/RELEASE_CHECKLIST.md` and are not
claimed as done.

## 7. Remaining risks

Unchanged in `docs/BETA_RISKS.md`: insufficient disk space, real power loss,
single instance, source change during cross-volume copy, no secure erase,
initial-open TOCTOU window (mitigated), HDD performance, very large scans,
unsigned installer, pending visual review.

## 8. Decision

**Beta Accepted (technical scope).** All acceptance criteria of Phase 3J are
met with fresh evidence: the full lifecycle passed, no data was lost, the
audit records are consistent, regression and release builds pass, and the
package identity and fingerprint are established. The five human items
(clean-machine install, visual RTL/LTR review, signing, distribution channel)
remain officially pending and must be closed before public distribution.

Phase 4 is not started.
