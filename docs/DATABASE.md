# Database Design — Duplicate Hunter Pro

## 1. Engine and location

- **SQLite** through `rusqlite` 0.44 with the `bundled` feature (no system
  SQLite dependency on Windows).
- Database file: `dhp.sqlite3` in the Tauri application data directory
  (`%APPDATA%\com.duplicatehunter.pro\` on Windows).
- Local only; nothing is synchronized.

## 2. Connection settings

Set once at open (`src-tauri/src/database/connection.rs`) and validated:

```
PRAGMA journal_mode = WAL;      -- verified, open fails if SQLite reports another mode
PRAGMA foreign_keys = ON;
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 5000;
```

One connection is owned by `Database` behind a `Mutex`. SQLite allows a single
writer, so a pool is deliberately avoided. Tauri commands run their blocking
database work through `spawn_blocking` (`commands/database.rs`), never on the
UI thread.

## 3. Migration strategy

- Numbered SQL files in `src-tauri/migrations/`, embedded in the binary with
  `include_str!` and listed in `database/migrations.rs`.
- Applied versions are recorded in `schema_migrations (version, applied_at)`.
- Each migration runs inside its own transaction; a failure rolls it back.
- Migrations are idempotent: already-applied versions are skipped.
- A database created by a newer binary is rejected (`SchemaTooNew`) instead of
  being silently used.

Current migrations: `0001_initial_schema.sql`.

## 4. Schema

```text
scan_sessions ──< files
      │            │
      ├──< duplicate_groups ──< duplicate_group_members >── files
      └──< scan_errors

operations ──< quarantine_items

settings (key/value)
```

Key rules:

- `files` has `UNIQUE (scan_id, path)` and a per-file `scan_status`.
- `blake3_hash`, `hash` and `file_hash` are `BLOB` with
  `CHECK (length(...) = 32)`; BLAKE3 is 32 bytes.
- All sizes and counters are `INTEGER` with `CHECK (... >= 0)`. Rust `u64`
  values are range-checked before writing; `u64::MAX` is rejected, never
  truncated.
- Audit tables (`operations`, `quarantine_items`, `scan_errors`, and rows
  referenced by them) use `ON DELETE RESTRICT`: nothing is cascaded away.
  Pruning old scans therefore requires deleting dependent rows explicitly.
- Status columns are constrained by `CHECK` to the enum values used in Rust.

## 5. Indexes

```sql
files(scan_id, size)          -- size grouping
files(scan_id, blake3_hash)    -- hash matching
files(scan_id, scan_status)   -- progress filters
duplicate_groups(scan_id)
duplicate_group_members(group_id), (file_id)
scan_errors(scan_id)
operations(created_at DESC)
quarantine_items(operation_id), (status)
scan_sessions(started_at DESC), (status)
```

## 6. Repository layer

`database/repository.rs` provides typed operations; every query is
parameterized and every paginated query takes a validated `PageRequest`
(1-based page, page size 1..=500) and returns `Page<T>` with the total count.

Implemented: scan session create/update/get/list · file insert · chunked batch
insert (one transaction per chunk) · query files by size · query files by hash ·
duplicate group create/list · group member add/list · scan error record/list ·
settings get/set/load/save · operation create/get/complete · quarantine item
create/get/list · counters/status updates · interrupted-scan recovery ·
cursor paging of pending files · hardlink alias collapsing · duplicate-hash
listing · group creation from hashed files · reusable-hash lookup.

## 7. Crash recovery

Startup recovery marks sessions left in `pending`, `running` or `paused` as
`failed` (never `completed`) with `completed_at` set and a `scan_interrupted`
row in `scan_errors`. Committed files, hashes and duplicate groups are kept,
and recovery is idempotent. No schema change is required.

## 8. Settings keys

`language` · `theme` · `max_scan_threads` · `hash_cache_enabled` ·
`batch_size` · `hash_reuse_policy` · `hash_workers` (each stored as JSON text).

## 9. Tests

`src-tauri/tests/database_tests.rs` runs 20 integration tests on temporary
database files: initialization (WAL, foreign keys, timeout, integrity check),
migrations and idempotency, session CRUD, file insertion, batch insertion,
duplicate-path constraint, BLAKE3 storage/retrieval and length validation,
oversized value rejection, foreign keys, duplicate groups, scan errors,
quarantine records, settings round-trip and corruption handling, transaction
rollback, pagination bounds, reopen persistence and a hash hex round-trip
property check.

`src-tauri/tests/reliability_tests.rs` adds crash recovery (after a simulated
shutdown and reopen), recovery idempotency, incremental reuse/invalidation
(unchanged, modified, renamed, deleted, hardlinks), cancellation during an
incremental scan, byte-budgeted buffering and a 300-member duplicate group.
