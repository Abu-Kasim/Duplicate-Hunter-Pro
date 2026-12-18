# Product Stabilization Progress Report

Date: 2026-12-18 · Version 0.1.0 (Beta)

## Status overview

| Item | Status |
| --- | --- |
| Duplicate detection | **OPEN** — backend workflow verified, GUI observation pending |
| Visual preview | **IMPLEMENTED** — GUI not verified |
| Cleanup | **PARTIAL** — audited, no unverified removal |
| Git | **INITIALIZED / COMMITTED** |
| Official icon | **INTEGRATED** — existing logo set verified in the exe and the installer |
| Release installer | **BUILT / VERIFIED** — install, launch and uninstall tested |

## 1. Duplicate detection

**Reported defect**: duplicates are not detected. **Reproduction**: not
obtained at the backend level.

Evidence collected:

- `tests/duplicate_detection_tests.rs` (new): nine fixture categories
  (same content/different names, different directories and extensions, four
  copies, same size with different content, empty files, binary files, 2 MiB
  files, Arabic names in nested folders, a unique file). Groups are verified
  **independently of BLAKE3** by reading the files and comparing bytes:
  no false positives; the expected groups match exactly (no misses); the
  unique file is never grouped; reopening the database returns the same
  groups. **PASSED.**
- `tests/workflow_tests.rs` (new): the full backend workflow the commands
  drive: scan start, persistence (`completed`, correct counters), filtered
  and ordered results, batched members, 100-member UI preview cap, page 3
  pagination, on-demand group expansion, byte-verified member equality, and
  results after reopening the database. **PASSED.**

Not verified: actual GUI interaction (select folder → Start Scan → results
rendered). WebView automation is not reliable in this environment.

**Reproduction needed from the owner**: exact steps and, if possible, a
screenshot of the failure in the desktop window.

## 2. Visual preview

Implemented this session:

- Backend `src-tauri/src/preview/mod.rs` + command `get_file_preview`:
  - only a `file_id` from the database can be previewed (no arbitrary paths);
  - JPEG, PNG, WebP and BMP validated by content (magic), decoded under
    hard limits (20 MiB file, 8192 px dimension, 128 MiB allocation);
  - text files capped at 64 KiB with clean UTF-8 boundary truncation;
  - distinct states for unsupported, missing, access denied, too large and
    corrupted files;
  - handles are closed when the function returns.
- Frontend: `PreviewDialog` opened from each member row in Results; shows the
  image (bounded base64 data URL), text, or the exact error state.
- Unit tests (7, passing): base64 vectors, all four formats, unicode names,
  missing/unsupported/corrupted, truncation + binary rejection, size and
  dimension limits, locked file (AccessDenied).

**GUI validation inside the real Tauri window: NOT DONE** (cannot be observed
here). The implementation is verified only at the backend/unit level and by
frontend type-check/build.

## 3. Cleanup

Audited: no unused npm/cargo dependency was found; `public/` is empty;
`scheduler/` is an intentionally documented empty module and was retained.
No file was deleted: every candidate is either referenced or intentionally
reserved. Cosmetic rewrites were avoided.

## 4. Git

- Repository created: branch `main`.
- Commit: `dd4e0891b58662adcd8632ab9c596c5c9d470c5a`
  ("Baseline: Duplicate Hunter Pro 0.1.0 Beta …").
- Local identity only (`Duplicate Hunter Pro <dev@duplicatehunter.local>`),
  set because no global Git identity existed; the owner can change it.
- `.gitignore` excludes build outputs, `node_modules`, local databases, user
  scan data, logs, temporary/incomplete files and secrets.
- No remote configured (none authorized).

## 5. Icon

**INTEGRATED.** The icon folder contains the project's own logo set (two
interlocking circles), not the Tauri defaults: PNGs at 32/128/256/512 plus
Store logos, a 6-entry `icon.ico` (16-256) and `icon.icns`. The embedded
resources were extracted and visually verified: the executable shows the
logo, and after adding `bundle.windows.nsis.installerIcon` the installer
shows the logo too. The vector master (SVG) is not in the repository; it is
not required because the full set already exists.

## 6. Release installer

Built and verified: `Duplicate Hunter Pro_0.1.0_x64-setup.exe`,
2,803,622 bytes,
SHA-256 `6F78CCB0926E733543EFAA37D65F6556F5DE94F34BA7B1BDC14665692F213B58`.
Silent install created the Start Menu shortcut, the application launched
(window "Duplicate Hunter Pro"), and the uninstall removed the program,
the shortcut and the registry entry while keeping user data.

## 7. Regression results

| Command | Result |
| --- | --- |
| `cargo fmt --check` | OK |
| `cargo check` | OK, no warnings |
| `cargo test` | **137 passed, 0 failed** + 13 ignored heavy tests |
| `cargo build --release` | OK |
| `cargo audit` | 0 vulnerabilities |
| `npm run typecheck` | OK |
| `npm run build` | OK |
| `npm test` | 10 passed |
| `npm audit` | 0 vulnerabilities |

## 8. Files changed in this continuation

Created: `src-tauri/src/preview/mod.rs`, `src-tauri/src/commands/preview.rs`,
`src-tauri/tests/duplicate_detection_tests.rs`,
`src-tauri/tests/workflow_tests.rs`, `src/types/preview.ts`,
`src/services/previewService.ts`, `src/components/PreviewDialog.tsx`,
`CHANGELOG.md`, `.gitignore` (rewritten), this report.
Modified: `src-tauri/{Cargo.toml,src/lib.rs,src/commands/mod.rs}`,
`src/pages/ResultsPage.tsx`, `src/i18n/{en,ar}.ts`.

## 9. Known limitations

- GUI observation of detection and preview is pending (needs the desktop
  window and a human).
- Icon blocked on the owner's asset.
- The final signed/clean installer is not produced yet.
