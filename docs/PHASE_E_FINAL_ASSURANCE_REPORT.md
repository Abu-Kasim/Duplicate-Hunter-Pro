# Phase E - Final Source & Runtime Assurance Report

Date: 2026-12-18 · Baseline: `a09f3e3` on `feature/multiformat-preview`
Verification only: no code, branch, database, installer or user data was changed.

Classifications: **VERIFIED** (checked with evidence), **TESTED** (executed by
a test), **PARTIALLY VERIFIED**, **NOT VERIFIED**, **FAILED**.
Levels are kept separate: unit/integration tests, source review, WebView2.

## 1. Repository baseline

- 17 commits since `main` (`791bd3e`), 44 files changed: 10 backend source,
  6 backend test files, 1 backend config/asset, 13 frontend, 12 docs, 2 root.
- 23 source code files changed in total.

## 2. Tool matrix (all executed now, exit code 0)

| Command | Exit | Result |
| --- | --- | --- |
| `cargo fmt --check` | 0 | formatted |
| `cargo clippy --all-targets` | 0 | 0 warnings |
| `cargo test` | 0 | **155 passed, 0 failed** (+16 ignored heavy) |
| `cargo audit` | 0 | 0 vulnerabilities |
| `npm ci` | 0 | 0 vulnerabilities |
| `npm run typecheck` | 0 | no errors |
| `npm run build` | 0 | production build OK |
| `npm test` | 0 | **25 passed** |
| `npm audit` | 0 | 0 vulnerabilities |

## 3. Area assurance

| Area | Source review | Unit / integration | WebView2 |
| --- | --- | --- | --- |
| Duplicate detection | VERIFIED: grouping only from stable, hashed rows; hardlinks excluded; SQL-based grouping | TESTED: byte-verified fixtures (no false positives, no misses), main-query workflow, 100k validation with DB integrity | NOT VERIFIED |
| BLAKE3 | VERIFIED: `blake3` crate only (pinned 1.8.9), no custom crypto | TESTED: known empty-input vector, hash round-trips | - |
| SQLite, transactions, recovery | VERIFIED: single guarded writer, WAL, per-transaction writes, `ON DELETE RESTRICT` audit rows | TESTED: migrations, rollback, reopen, crash recovery (simulated), backup/restore | - |
| Quarantine / restore / purge | VERIFIED: handle-based operations, fail-closed identity, containment, rows before moves | TESTED: full cycle, conflicts, locked/corrupted files, recovery, cross-volume on real D: | NOT VERIFIED |
| Preview protocol (Range/HEAD/identity) | VERIFIED: `file_id` only, identity fail-closed, signature checks, 16 MiB cap | TESTED: range matrix, HEAD, 200 concurrent requests, replacement and symlink swaps | NOT VERIFIED |
| PDF / pdf.js / CSP | VERIFIED: pinned pdfjs-dist 6.5.438, no scripting layer, no remote fonts; CSP restricts to self + local media origin | TESTED: PDF streaming via protocol, signature mismatch, size limit | NOT VERIFIED |
| MediaViewer / PdfViewer lifecycle | VERIFIED: element captured in the effect, destroy with rejection handler, render cancel | TESTED: 12 component tests incl. 50-cycle stress | NOT VERIFIED |
| Dependencies and external connections | VERIFIED: every direct dependency used; no runtime network code | Audits 0/0; fresh runtime sample: **7 processes, 0 TCP, 0 UDP** | Connections during activities NOT VERIFIED |
| Large / corrupted file boundaries | - | TESTED: sparse >limit files (413), corrupted image/text/binary, short read, empty file, 4 GiB hash, locked file | - |
| Performance and memory | - | TESTED (fresh): 50k members - load 200 groups 22.7 ms -> 20.0 ms batched; exports csv 156 ms / json 125 ms / html 96 ms; huge group 5,000 members 5.1 ms. Memory: idle baseline only | Preview-cycle memory NOT VERIFIED |

## 4. Failures

None. No executed test failed in this phase.

## 5. NOT VERIFIED items

- Any behaviour inside the WebView2 window (detection UI, media playback,
  PDF rendering, RTL/LTR visual review, memory growth over preview cycles).
- Network connections during scan/export/preview/quarantine/restore/purge.
- Real power loss, HDD performance, clean-machine installation.
- These require the owner's GUI session; automated success is not GUI acceptance.

## 6. Conclusion

The consolidated branch is **technically sound at the source and automated
test level** (VERIFIED/TESTED) and carries all documented security controls.
It is **not** a fully accepted product: the WebView2/GUI items remain
unverified, and no merge to `main` is recommended until they are closed.
No merge, installer or release was produced in this phase.
