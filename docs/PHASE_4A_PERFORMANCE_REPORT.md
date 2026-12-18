# Phase 4A Performance Report

Status: complete · Baseline: Phase 4C (126 Rust tests) · Result: 128 Rust tests + 10 Vitest passing

## 1. Initial baseline (measured before changes)

Benchmark: `src-tauri/tests/performance_tests.rs` (ignored, release):
`cargo test --release --test performance_tests -- --ignored --nocapture`

Seeded directly through the repository (10/100/500 groups × 100 members):

```
1k members  (10 groups):  load 20 groups per-group=1.22ms  | export csv=11.0ms json=9.0ms html=8.7ms
10k members (100 groups): load 20 groups per-group=2.12ms  | export csv=35.6ms json=33.1ms html=25.7ms
50k members (500 groups): load 20 groups per-group=2.29ms  | export csv=155ms json=134ms html=94ms
```

Huge group (5,000 members): loaded by SQLite in **4.6ms** - the query was
never the problem; the UI rendered all 5,000 rows per group.

## 2. Identified bottlenecks (with evidence)

| # | Bottleneck | Evidence | Verdict |
| --- | --- | --- | --- |
| 1 | N+1 member loading (one query per group) | 21 statements for a 20-group page, 201 for a 200-group export page | Real; query count removed. Wall-time gain modest (see below). |
| 2 | Unbounded member rendering | A 5,000-member group = 5,000 DOM rows × 20 groups per page; IPC carried every member | Structural bottleneck; bounded. |
| 3 | Export member loading | 200 member queries per export page | Batched to 1. Export duration unchanged within noise. |

Measured comparison of (1) after batching: consistently faster but by a
modest margin, e.g. 50k dataset, 200 groups: **21.5ms → 16.5ms (~23%)**;
20 groups: **2.3ms → 1.75ms (~24%)**. Earlier runs showed 5–10%; the number
is noisy at these sizes. No claim of a large speedup is made.

## 3. Changes implemented

Backend (`src-tauri`):

- `Repository::list_group_files_batched(group_ids)` - one JOIN query for a
  whole page, returned as `group id -> files`. Placeholders are generated
  from the count; values stay parameterized.
- `Repository::list_group_files_page(group_id, PageRequest)` - paginated
  members for on-demand expansion.
- `get_duplicate_results` uses the batched query and **truncates each group to
  `MEMBER_PREVIEW_LIMIT = 100` members** (`filesCount` still reports the real
  total).
- New command `get_group_files(group_id, page, page_size)`.
- `reports::for_each_group_page` (CSV/JSON/HTML export) uses the batched query;
  exports keep every member (verified by a 250-member test).

Frontend (`src`):

- `GroupCard` is collapsed by default: a header (size, copies, hash) plus
  "Show files (N)".
- Expanding loads up to 100 members (already delivered with the page) and a
  "Load more" button fetches further pages of 100.
- Keeper selection and quarantine operate on the loaded members.

## 4. Files modified

- `src-tauri/src/database/repository.rs`
- `src-tauri/src/commands/database.rs`
- `src-tauri/src/reports/mod.rs`
- `src-tauri/src/lib.rs`
- `src-tauri/tests/performance_tests.rs` (new benchmark)
- `src-tauri/tests/database_tests.rs` (+ batched-equality test)
- `src-tauri/tests/report_exports_tests.rs` (+ 250-member completeness test)
- `src/services/databaseService.ts`
- `src/pages/ResultsPage.tsx`
- `src/i18n/en.ts`, `src/i18n/ar.ts`
- `docs/PHASE_4_IMPLEMENTATION_PLAN.md`

No migration, no schema change, no dependency added.

## 5. Database query improvements

- Results page: `1 count + 1 select + N member queries` → `1 count + 1 select
  + 1 member query`.
- Export page: `N` member queries per page → `1`.
- No new index was added: the batched query reuses
  `duplicate_group_members(group_id)` and the `files` primary key, and no
  measurement indicated index-related cost.

## 6. Memory improvements

- IPC payload and React state per group are capped at 100 members instead of
  the full group (a 5,000-member group is now 50× smaller per group).
- Exports remain streamed page by page (unchanged from 4C).

## 7. Frontend improvements

- Bounded DOM (collapsed groups, 100-row pages, 20 groups per page).
- No virtualization library was added: pagination plus caps already bound the
  rendered tree, and no profiling evidence justified an extra dependency.
- Memoization was not added: no re-render measurement demonstrated a need.

## 8. Benchmark methodology and results

- Release builds, synthetic datasets seeded via the repository, identical
  data for each comparison, `Instant` timings, reproduced at 1k/10k/50k
  members and 20/200 group pages.
- Results are in sections 1 and 2. Numbers vary by ±10% between runs.

## 9. Regression test results

| Check | Result |
| --- | --- |
| `cargo fmt --check` | OK |
| `cargo check` | OK, no warnings |
| `cargo test` | **128 passed, 0 failed** + 15 ignored heavy tests |
| `cargo build --release` | OK |
| `npm run typecheck` | OK |
| `npm run build` | OK |
| `npm test` | 10 passed |

## 10. Remaining limitations

- The export and preview controls only render in the desktop runtime; the
  final visual check of the new UI still needs the WebView2 window (pending
  human item).
- Keeper selection is limited to loaded members; a member beyond the first
  100 must be loaded first (documented in the UI wording).
- A user who expands many huge groups can still grow the DOM - now bounded
  by deliberate user action, not by the initial load.
- Export wall time did not measurably improve; only the query count did.
- Scan-phase performance (the 100k anomaly) is out of scope for 4A.
