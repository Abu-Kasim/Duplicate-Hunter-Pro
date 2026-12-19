# Roadmap — Duplicate Hunter Pro

Each phase must build, pass its tests, and update this document before the next
phase starts. No phase ships simulated results.

## Phase 0 — Foundation (current: complete)
- Tauri 2 + React 19 + TypeScript + Tailwind project.
- Backend module skeleton: commands, models, scanner, engine, database,
  file_manager, scheduler.
- Frontend structure: app, components, pages, services, hooks, store, types,
  i18n, utils.
- English/Arabic i18n with RTL/LTR switching.
- Navigation shell for the eight main pages.
- Engineering docs (architecture, security, database, algorithms, roadmap).
- Exit criteria: frontend typecheck and production build pass; `cargo check`
  and `tauri dev` pass on a machine with Rust + MSVC toolchain.

## Phase 1 — Core architecture and database (complete)
- Domain models shared between Rust and TypeScript (scan, file, duplicate
  group, error, operation, quarantine, settings).
- SQLite layer: WAL, versioned migrations, typed repositories, pagination,
  batch inserts, audit-safe foreign keys.
- Typed Tauri database commands (no arbitrary SQL).
- Integration tests on temporary databases.
- Exit criteria: `cargo fmt`, `cargo check`, `cargo test`, `npm run typecheck`
  and `npm run build` pass.

## Phase 2A — Directory scanner (complete)
- Recursive traversal: multiple roots, exclusions, subfolder option, hidden
  files, Unicode, long paths, inaccessible and vanished paths.
- Metadata collection with file identity, bounded batched persistence.
- Real scan lifecycle (running/completed/cancelled/failed), progress events,
  cooperative cancellation; one scan at a time.
- 13 scanner integration tests and a measured benchmark.

## Phase 2B — Hashing and exact duplicate detection (complete)
- Streaming BLAKE3 hashing with a bounded buffer (files > 4 GiB supported).
- Candidate filtering by size group with at least two distinct file
  identities; hardlinks collapsed by file identity.
- Stability verification before/after hashing; unstable files are recorded
  and never grouped.
- Hashes and duplicate groups persisted in transactions; cancellation keeps
  persisted hashes; scan status is never `completed` after cancel/failure.
- Results page backed by real SQLite data with duplicate and recoverable
  storage summaries.
- Measured on this machine (debug build): 551 MiB/s on large files,
  ~8 MiB stable working set; see the Phase 2B report.

## Phase 2C — Reliability, performance and incremental scanning (complete)
- Crash recovery at startup: abandoned sessions become `failed` (never
  `completed`) with a `scan_interrupted` error row; committed data is kept;
  recovery is idempotent.
- Bounded memory: byte-budgeted metadata buffer, hash buffer limit, SQL-based
  hardlink collapsing and hash grouping (no per-group in-memory maps).
- Incremental hash reuse with an explicit policy (`conservative` default,
  `fast` opt-in keyed by size + mtime + file identity).
- Release benchmarks for 10k/100k files, many sizes, large same-size groups
  and real large files.

## Phase 2D — Bounded parallel hashing (complete)
- Bounded worker pool (1–8, default 1), bounded job/result queues, single
  SQLite writer, cooperative cancellation, clean worker shutdown.
- `hash_workers` setting validated in Rust, persisted in SQLite and exposed
  in Settings.
- Dedicated concurrency tests; warm-cache worker scaling measured.

## Phase 3 — Results and history
- Advanced filtering, sorting, virtualization, previews.
- Report export (CSV, JSON, HTML); pause/resume of scans.
- Exit criteria: history and exports fully backed by real scan data.

## Phase 3B — Safe quarantine engine (complete)
- Quarantine folder in the app data directory; files are moved, never deleted.
- Full re-verification (size, mtime, identity, BLAKE3) before any move; a file
  changed since the scan is refused.
- Cross-volume transfers copy with `CREATE_NEW`, flush, verify on disk, then
  remove the source; `rename` is never trusted as the atomic guarantee.
- Operation and quarantine rows written before the move; startup
  reconciliation marks ambiguous states failed and keeps both files.
- Restore to the original path with no overwrite; explicit confirmation dialog
  in the UI; permanent deletion is not implemented.

## Phase 3D — Permanent purge (complete)
- Deletes only verified quarantine copies: path resolves inside the
  quarantine folder, regular file, size and BLAKE3 re-checked.
- Explicit confirmation dialog; per-file results; operation logged before and
  after; crash recovery reconciles interrupted purges.
- Never touches original paths, unregistered files or folders.
- Ordinary deletion only: no secure-erase claim (SSD wear levelling means
  bytes may persist).

## Phase 3G — Production readiness audit (complete)
- Independent code review of every file-mutating call site; handle-based
  operations unified (path-based transfer removed).
- Cross-volume copy now verifies source stability and matches copied bytes
  against the verified hash before the source is deleted.
- Recovery verifies recorded hashes before declaring any operation complete.
- Long paths (> MAX_PATH) tested end to end; exFAT handle deletion tested on
  a real second volume; locked-file behavior tested.
- `cargo audit`: 0 vulnerabilities (401 crates); `npm audit`: 0; clean
  release build.

## Phase 3J — Beta acceptance (complete, technical scope)
- Full lifecycle acceptance test: scan → review → quarantine → database
  reopen → restore → quarantine → purge → audit (integrity, foreign keys,
  membership, audit log, item states).
- Found and fixed a real defect: corrupted rename targets caused by unaligned
  struct writes and a missing NUL terminator in `FILE_RENAME_INFORMATION`.
  After the fix: 15/15 runs of the failing test and 3/3 full-suite runs passed.
- Release package rebuilt after the fix. SHA-256
  `3D6388141D7166A686DB43FD9B84906E6323A99A01B14C4326047FB1030F2104`
  (supersedes the 3I fingerprint). Install → launch → uninstall verified.
- Remaining human items: clean-machine install, visual AR/EN review, code
  signing, distribution channel.
- Decision: **Beta Accepted (technical scope)**; see
  `docs/PHASE_3J_ACCEPTANCE_REPORT.md`.

## Beta hardening backlog (open risks, never closed by the 3G audit)
- Insufficient disk space / write failure during a transfer (code-reviewed,
  not tested).
- Real power loss: recovery is verified by simulation only (forced close +
  database reopen), not by an actual power cut.
- Single application instance assumption for crash recovery.
- Source change during a cross-volume copy: the guard exists but is not
  force-injected in a test.
- No secure erase: normal Windows deletion on SSD cannot guarantee physical
  erasure.

## Phase 4 — Safety layer (remaining review items)
- Automated retention policy for quarantine and audit-log review tooling.
- Production hardening: rollback test for failed post-restore verification,
  TOCTOU window review, and two-volume transfer tests.
- Exit criteria: safety test suite (delete, restore, protected files,
  excluded folders, cancellation) passes.

## Phase 5 — Media engines
- Image perceptual hashes and comparison UI.
- Video metadata and frame-based similarity.
- Exit criteria: similarity is advisory only; exact-match pipeline unchanged.

## Phase 6 — Performance
- Persistent hash cache, incremental scanning, disk-aware scheduling.
- Benchmarks at 1M+ files with measured RAM, CPU, duration and DB size.

## Phase 7 — Release
- Windows installer (NSIS/MSI), icons, versioning, error logging, signing
  decision, user documentation.

## Current build identity (2026-12-19)

- File: `Duplicate Hunter Pro_0.1.0_x64-setup.exe` (NSIS, unsigned)
- Size: 3,292,474 bytes
- SHA-256: `F4B987096F8DA306B0B7D069993A2EFA4143E10962E76BEF4FEE457482946D96`
- Source: v0.1.0 UI cleanup (Dashboard and Phase 5 placeholder tabs removed; Scan Files is the default page)
- Build command: `npm run tauri build -- --bundles nsis`
- Supersedes: `9219DC8F...77F4` and `A0D76EAD...1303CE`; NSIS output is not byte-reproducible
  (embedded timestamps), so the hash changes on every rebuild.
- Phase F acceptance is still pending the owner's GUI checks.

## v0.1.0 UI scope decision (2026-12-19, owner)

- The Dashboard page is removed from v0.1.0: Scan Files is the default landing page.
- The Phase 5 placeholder tabs (Image Similarity, Video Analysis) are removed from the
  v0.1.0 UI until Phase 5 is actually implemented. Visible navigation is limited to the
  working sections: Scan Files, Duplicate Results, Quarantine, Scan History, Settings.
- The working preview (image, GIF, audio, video, PDF, text) is unchanged.
- Git history preserves the removed pages, icons and translation keys for future Phase 5 work.
