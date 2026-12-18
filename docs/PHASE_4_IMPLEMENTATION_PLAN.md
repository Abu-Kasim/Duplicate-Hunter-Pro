# Phase 4 Implementation Plan

Status: proposed for review · Baseline: Phase 3J Beta Accepted (0.1.0)
Author: engineering agent · Date: 2026-12-18

Phase 4 turns the accepted Beta into a finished product experience. It adds
no scanning, hashing, quarantine, restore or purge behaviour. The Phase 3J
baseline (installer, database schema, audit log semantics, safety rules) is
protected by every sub-phase.

## 1. Objectives

Derived only from the documented roadmap (`docs/ROADMAP.md`) and the Beta
backlog:

1. Make large result sets usable (large-group UX).
2. Let the user inspect a file before deciding (previews).
3. Let the user take results away as reports (CSV, JSON, HTML export).
4. Let the user review the operation log and manage scan-history retention
   without ever losing audit or quarantine records.
5. Finish the remaining UX gaps (persisted preferences, light theme,
   accessibility polish).

Explicitly out of scope: image/video similarity, any change to the scanner
pipeline, any new deletion capability, background scheduling, installer
signing (a decision outside the code), and the unresolved 100k performance
investigation (tracked separately).

## 2. Scope

| Area | In scope | Out of scope |
| --- | --- | --- |
| Results | Loading, paging, filtering, ordering, expanding groups, previews | Changing what a duplicate is |
| History | Retention setting, audit-log viewer, export | Deleting `operations` / `quarantine_items` rows |
| Quarantine | Read-only log display, existing restore/purge flows | New file operations |
| Settings | Persisted language/theme/retention, light theme | Changing hash/scan defaults |
| Database | **Additive** migrations only | Any incompatible change |

## 3. Sub-phases

Each sub-phase is small, independently verifiable and ends with a report.
The next one starts only if the core tests pass.

### 4A — Large-group UX and results performance
Goal: results stay responsive with thousands of groups and huge groups.
Affected: `src-tauri/src/commands/database.rs`,
`src-tauri/src/database/repository.rs`,
`src/pages/ResultsPage.tsx`, `src/services/databaseService.ts`.
Work: replace the per-group file loading (N+1) with one batched query;
virtualize/paginate the member list inside a group; collapse groups by
default with an expand action; show a per-group recoverable size.
Acceptance: identical groups/members to the current query (verified by a
comparison test); a scan with 2,000 groups renders without loading all
members; no regression in filters/sorting.
Tests: Rust repository test comparing batched vs per-group results; UI check
in the embedded browser with a seeded database.

### 4B — File previews
Goal: preview text and images of a selected file, read-only.
Affected: new `src-tauri/src/commands/preview.rs`, `models`, Results page.
Work: a command that returns a bounded preview (text capped at e.g. 64 KiB
with binary detection; images decoded with the `image` crate and size caps,
sent as base64 or through the Tauri asset protocol). Never executes content.
Acceptance: previews only for files of the current scan; hard size limits;
unsupported formats show an explicit message; unicode text renders.
Tests: Rust tests for caps/binary detection/unicode; UI check.
Dependencies: `image` crate (+ capability if the asset protocol is used).

### 4C — Report export (CSV, JSON, HTML)
Goal: export one scan's results with summary and per-file rows.
Affected: new `src-tauri/src/commands/export.rs`, `src-tauri/src/reports/`,
Results and History pages, `dialog:allow-save` capability.
Work: three self-contained formats; CSV escaped against formula injection and
quoting; JSON via serde; HTML with escaped paths (no script). Save through the
native dialog.
Acceptance: round-trip tests parse each export; paths with commas/quotes/
Arabic/newlines survive; the summary matches the DB; no HTML injection.
Tests: Rust unit tests per format + an integration test on a scanned tree;
file-content assertions.

### 4D — Audit log viewer and scan-history retention
Goal: let the user see operations/quarantine history and optionally prune old
scan data.
Affected: `src/pages/HistoryPage.tsx`, `QuarantinePage.tsx`, a new
`AuditLogPage` (or a History tab), repository, possibly an additive migration.
Work: paginated operations viewer (type, status, dates, items); a retention
setting (default **off**) that prunes only `scan_sessions`/`files`/
`duplicate_groups` older than N days, with an explicit confirmation dialog;
`operations` and `quarantine_items` are never deleted.
Acceptance: audit rows survive any pruning (verified by counts before/after);
pruning is refused while a scan is running; default keeps everything.
Tests: Rust test that prunes and then asserts audit/quarantine rows intact;
UI confirmation test.

### 4E — UX polish
Goal: finish small gaps.
Work: persist language/theme in the SQLite settings (currently language lives
in localStorage), light theme using the existing tokens, keyboard focus states,
empty-state polish, README/user-guide updates.
Acceptance: both languages and themes render correctly; settings survive a
restart; all tests keep passing.
Tests: unit tests for the settings round-trip; browser UI check.

## 4. Acceptance criteria (project level)

- All existing 119 Rust tests and 10 Vitest tests keep passing in every
  sub-phase (no assertion weakened).
- `cargo fmt --check`, `cargo check`, `cargo test`, `cargo build --release`,
  `cargo audit`, `npm run typecheck`, `npm run build`, `npm test`,
  `npm audit` pass at every sub-phase boundary.
- The database remains compatible: only additive migrations, verified by
  opening a pre-4.x database with the new binary.
- No change to quarantine/restore/purge behaviour without a documented
  reason and regression tests.
- Arabic RTL and English LTR keep working; every new string exists in both
  dictionaries (type-checked).
- Every sub-phase has a documented result and remaining risks.

## 5. Testing plan

| Layer | Tool | What |
| --- | --- | --- |
| Rust unit | `cargo test --lib` | CSV/JSON/HTML writers, preview caps, retention maths |
| Rust integration | `cargo test --test …` | exports of a real scan, batched group queries, retention preserving audits |
| Frontend unit | Vitest | pure helpers (formatting, export input shaping, preview classification) |
| UI | Embedded browser (Chromium) | real rendered pages, language switch, overflow checks |
| Manual (human) | WebView2 window | final visual review (still pending from Beta) |
| Regression | Full matrix | after every sub-phase |

No sub-phase is complete without a test and its evidence.

## 6. Risks

| Risk | Severity | Mitigation |
| --- | --- | --- |
| A retention feature deletes audit/quarantine history | High | Hard rule in SQL + test asserting rows survive; default off |
| Previewing untrusted files (decode bombs, huge images) | Medium | Size caps, dimension caps, whitelist, never execute |
| Export leaks paths into HTML/CSV unescaped | Medium | Escaping tests with Arabic, quotes, commas, newlines, `<script>` |
| N+1 fix changes command shape | Low | Keep the old repository method; compare results in a test |
| New dependency (`image`) increases attack surface | Low | Pin version, `cargo audit`, decode limits |
| DB migration mistakes | Medium | Additive only; reopen an existing database in a test |
| Scope creep into Phase 5 media features | Low | Explicit out-of-scope list above |

## 7. Priorities

| Order | Sub-phase | Why |
| --- | --- | --- |
| 1 | 4C Export | Highest user value, low risk, purely additive |
| 2 | 4A Large-group UX | The main workflow's scalability |
| 3 | 4D Audit viewer + retention | Compliance/visibility; needs care |
| 4 | 4B Previews | Nice but riskiest (file decoding) |
| 5 | 4E Polish | Small finishing items |

Dependencies: 4B needs the `image` crate; 4C needs `dialog:allow-save`; 4D may
need one additive migration. 4A is independent.

## 8. Proposed execution protocol
For each sub-phase: goal → affected files → implementation → tests →
regression matrix → documentation update → remaining risks → review gate.
No sub-phase starts before the previous one's core tests pass, and Phase 5 is
not started inside this plan.

## 9. Progress log

| Sub-phase | Status | Evidence |
| --- | --- | --- |
| 4C Report export | Complete | `docs/PHASE_4A_PERFORMANCE_REPORT.md` follows; 4C delivered CSV/JSON/HTML with escaping tests (`tests/report_exports_tests.rs`) |
| 4A Large-group UX | Complete | `docs/PHASE_4A_PERFORMANCE_REPORT.md` (batched member loading, 100-member preview cap, expandable groups, paginated expansion) |
| 4B Previews | Not started | - |
| 4D Audit log + retention | Not started | - |
| 4E Polish | Not started | - |
