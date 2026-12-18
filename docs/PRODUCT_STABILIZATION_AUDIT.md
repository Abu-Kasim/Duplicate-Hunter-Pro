# Product Stabilization Audit

Date: 2026-12-18 · Version 0.1.0 (Beta) · Environment: Windows 11 x64

## 1. Repository and project state

| Item | Finding |
| --- | --- |
| Git repository | **Does not exist** (`fatal: not a git repository`) |
| Architecture | Tauri 2 + Rust backend (`src-tauri/src`) + React/TypeScript frontend (`src`) |
| Database | SQLite (7 migrations-free schema files: 2 versioned migrations, `schema_migrations` ledger) |
| Tests | 10 Rust test files (122 `#[test]` functions) + 2 Vitest files |
| Installer | NSIS, 2,443,023 bytes, SHA-256 `3D6388141D7166A686DB43FD9B84906E6323A99A01B14C4326047FB1030F2104` |
| Dependencies | tauri 2, rusqlite 0.44 (bundled), blake3 1.8.9, walkdir 3.1.1, windows-sys 0.101, tauri-plugin-dialog 2.9; react 19, tailwind 4, vite 8, vitest 5 |

## 2. Duplicate detection

**Reported**: "duplicate file detection is not working correctly".

**Reproduction attempt**: a new consolidated fixture
(`src-tauri/tests/duplicate_detection_tests.rs`) writes nine categories:
identical content with different names, identical files in different
directories with different extensions, four copies of one file, same-size
different content, empty files, binary files with NUL bytes, 2 MiB large
files, Arabic/Unicode names in nested directories, and a unique file.

**Result: could not reproduce a detection defect at the engine level.**

- Every produced group was verified **independently of BLAKE3**: the member
  files are read and compared byte-by-byte (no false positives).
- The expected groups (derived from the known fixture contents) match exactly
  (no missed duplicates), and the unique file is never grouped.
- Reopening the database returns the same groups.
- All existing scan/hash/duplicate tests (128 Rust tests) pass.

**Severity: High (claimed) / unverified.** The failure may be in the UI layer
(results page state, session selection, filters) or a specific user
workflow that I cannot click through in this environment. Exact reproduction
steps or a screenshot from the owner are required; without them no defect can
be claimed or fixed.

## 3. Visual file preview

**Reported**: "visual previews of duplicate files do not open correctly".

**Finding**: the feature **does not exist**. Searching the whole frontend and
backend finds no preview command, no preview UI and no asset-protocol
permission; `MEMBER_PREVIEW_LIMIT` only truncates result lists. It is the 4B
sub-phase ("previews"), marked *not started* in the Phase 4 plan.

**Severity: High (missing functionality).** This is a feature to implement,
not a bug in existing code.

## 4. Application icon

**Finding**: only the generated Tauri default icon set exists
(`src-tauri/icons/32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.icns`,
`icon.ico`, `icon.png`, Windows Store logos). There is **no official
Duplicate Hunter Pro icon source asset** in the repository.

**Severity: Medium.** Blocked: the directive requires the official icon and
forbids inventing a replacement. A source asset (SVG or PNG at 1024×1024 or
larger) is required from the owner to regenerate every format with
`tauri icon`.

## 5. Project cleanup

Observations to act on after the functional work:

- `public/` is empty (no favicon or assets) while `index.html` references none.
- The frontend has no favicon reference; the default Tauri icons are unused by the UI.
- `src/scheduler/` is a documented empty module (reserved for a future phase) - keep unless the owner decides otherwise.
- Documentation has grown to 15 markdown files; `docs/ROADMAP.md` contains historical phases - keep as history, but the plan should remain the entry point.
- No unused npm/cargo dependency was found by inspection (each is referenced).

No file has been removed yet: removal requires verified absence of references.

## 6. Git

No repository exists. Creating one is authorized by the directive. Planned
`.gitignore`: `node_modules/`, `dist/`, `src-tauri/target/`, `*.log`, local
databases (`*.sqlite3*`), and the app data is outside the workspace anyway.
No remote is configured and none will be added without explicit
authorization.

## 7. Summary of defects

| # | Item | Severity | Status |
| --- | --- | --- | --- |
| D1 | Duplicate detection reported broken | High | Not reproduced at the engine level; needs owner reproduction steps |
| D2 | Visual preview missing | High | Confirmed missing feature; implementation pending |
| D3 | Official icon missing | Medium | Blocked on the source asset |
| D4 | No Git repository | Medium | Authorized; to be created after the changes |
| D5 | Cleanup items | Low | Listed above |

## 8. Required inputs from the owner

1. The official icon source asset (SVG or ≥1024 px PNG).
2. The exact steps (and ideally a screenshot) where duplicates were not
   detected.
