# Deep Project Audit Report

Date: 2026-12-18 · Version 0.1.0 (Beta) · Windows 11 x64
Branch audited: `feature/multiformat-preview` at `5d9e110` · Audit branch:
`audit/deep-project-audit` · No code was modified during this audit.

## Executive Summary

Duplicate Hunter Pro is a local-first Tauri desktop application with a
Rust backend and a React/TypeScript frontend. The audit found:

- **No Critical or open High security issues.** All three High findings from
  earlier phases (path-swap TOCTOU in file operations, corrupted rename
  targets, unverified identity when streaming) were already fixed with tests
  and verified in this audit's source review.
- **No runtime network connectivity.** The application makes no outbound
  requests in normal use; the only "network-shaped" references are local
  origins (its own custom protocol and the IPC endpoint), documentation
  links, and build-time package registries.
- **No dead code or unused dependencies** were found by the compiler, by
  clippy, or by manual reference checks. One empty module is intentional and
  documented.
- **25 clippy warnings** (9 in the library, 16 in tests) - quality issues of
  Low severity (collapsible ifs, one unused import, a `contains_key` + `insert`,
  an argument-count lint, test-only nits).
- Known product-level weaknesses remain the documented ones: single-instance
  assumption, real power loss untested, no secure erase, HDD unmeasured, and
  a pathological 100k-file scan slowness (~32 files/s) that is correctness-
  neutral.
- Several requested tools are **not installed** and were therefore not run:
  cargo-deny, cargo-geiger, cargo-llvm-cov, ESLint, Semgrep, Gitleaks,
  OSV-Scanner, Trivy, CodeQL. Their absence is stated, not papered over.

## Repository Baseline

| Item | Value |
| --- | --- |
| Branch audited | `feature/multiformat-preview` |
| HEAD | `5d9e110` (working tree clean) |
| History | Local repository, no remote, on `main` + feature branches |
| Tracked files | 160+ (source, tests, docs, icons, lock files) |
| Toolchain | rustc 1.100.1, Node 26.15.1, npm 11.21.3, WebView2 159.0.4402.55 |
| Tests | 155 Rust + 13 Vitest (all passing at baseline) |

## Code Quality Findings

### Rust

| ID | Severity | Location | Finding | Evidence |
| --- | --- | --- | --- | --- |
| CQ-01 | Low | `src/preview/media.rs:23` | Unused import `std::path::Path` | clippy |
| CQ-02 | Low | `src/database/migrations.rs:57` | Collapsible `if` | clippy |
| CQ-03 | Low | `src/file_manager/handle_ops.rs:494` | Collapsible `if` | clippy |
| CQ-04 | Low | `src/file_manager/quarantine.rs:96` | `contains_key` followed by `insert` | clippy |
| CQ-05 | Low | `src/models/hash.rs:100` | `chunks_exact` with a constant size | clippy |
| CQ-06 | Low | `src/scanner/runner.rs:304` | Function with 8 arguments | clippy |
| CQ-07 | Low | `src/scanner/runner.rs:736, 874` | Collapsible `if` | clippy |
| CQ-08 | Low | `src/state.rs:76` | Collapsible `if` | clippy |
| CQ-09 | Informational | `src/lib.rs:49,62,124` | `expect` on infallible static response builders and on the Tauri run | source review |
| CQ-10 | Informational | `src/file_manager/quarantine.rs` | `expect("filtered to hashed files")` relies on an earlier filter | source review |
| CQ-11 | Informational | 8 `unsafe` blocks in `handle_ops.rs`, 2 in `identity.rs`, 3 in `drives.rs` | All are Win32 FFI calls with SAFETY comments; reviewed during Phases 3F-3G | source review |
| CQ-12 | Low | `scanner/runner.rs` (~900 lines), `file_manager/quarantine.rs` (~600 lines) | Large modules with mixed responsibilities (traversal, hashing orchestration, persistence, recovery) | source review |

No memory-safety issue was found in safe Rust; the `unsafe` surface is small,
Windows-only and documented.

### TypeScript / React

| ID | Severity | Location | Finding |
| --- | --- | --- | --- |
| CQ-13 | Low | `src/components/MediaViewer.tsx:17`, `src/components/PdfViewer.tsx:37` | Unchecked `as` casts of `preview.content`; the dialog already dispatches on `kind`, so a narrowing check would be safer |
| CQ-14 | Low | `src/main.tsx:6` | `getElementById("root") as HTMLElement` (null would throw later) |
| CQ-15 | Informational | `src/pages/ResultsPage.tsx:279,293` | Controlled `as` casts from `<select>` values |
| CQ-16 | Low | `src/components/MediaViewer.tsx` | Cleanup reads `mediaRef.current`, but React nulls callback refs before passive-effect cleanup runs, so the explicit `pause/remove src/load` may not execute; the DOM removal still stops playback |
| CQ-17 | Low | `src/components/PdfViewer.tsx` | `void loadingTask.destroy()` without a `.catch`: a rejection would be an unhandled promise rejection |
| CQ-18 | Informational | `src/types/*.ts` vs `src-tauri/src/models` | Types are mirrored manually (no codegen); a Rust field change could drift silently |

Positive checks: no `any` in the frontend (grep), `strict: true`, no
unhandled state-management library, all `useEffect` dependencies of the main
pages reviewed without a reproduced stale-closure bug, logical CSS properties
used throughout for RTL.

## Dead Code Findings

| Item | Status | Confidence |
| --- | --- | --- |
| Rust dead code | None reported by the compiler or clippy | High |
| Unused TS modules | None - `src/i18n/index.tsx` appeared "unused" only because it is imported as a directory (`../i18n`) | High |
| Unused dependencies | None found: every npm and cargo direct dependency is referenced in source | High |
| `src-tauri/src/scheduler/mod.rs` | Empty on purpose (reserved, documented) - retained | High |
| `public/` | Empty directory (no assets needed) - retained | High |
| TODO / FIXME / HACK | None in `src/` or `src-tauri/src/` | High |
| Temporary or generated files tracked | None (verified in the Git validation) | High |
| Encoding damage | None (no U+FFFD in sources/docs) | High |

## External Connections Inventory

| Reference | Class | Where |
| --- | --- | --- |
| `http://dhpmedia.localhost/{file_id}` | **Runtime, local only** (our own custom protocol origin) | `preview/mod.rs`, tests |
| `http://ipc.localhost`, `ipc:` | Runtime, local (Tauri IPC) | CSP |
| `http://localhost:1420` | Build/dev only (Vite dev server) | `tauri.conf.json` devUrl |
| `https://schema.tauri.app/config/2` | Schema/documentation only | `tauri.conf.json` |
| `https://doc.rust-lang.org`, `https://github.com/rust-lang/cargo/issues/8519`, `https://tauri.app/...`, `https://vite.dev/config/` | Documentation comments only | `Cargo.toml`, `vite.config.ts` |
| crates.io / npm registry | Build-time dependency download | Cargo / npm |

Searched and **not found** in the codebase: `fetch(`, `XMLHttpRequest`,
`WebSocket`, `EventSource`, `sendBeacon`, CDN URLs, Google Fonts, remote images
or fonts (the CSS only imports the local Tailwind package), auto-update
endpoints, telemetry/analytics/crash reporting, DNS lookups, or runtime HTTP
clients in Rust (no `reqwest`/`hyper` client use in our code - hyper appears only
transitively under Tauri).

**Conclusion: Duplicate Hunter Pro does not connect to the internet during
normal use.** The one runtime origin it talks to is its own bounded local
protocol. `pdfjs-dist` could fetch a remote URL only if given one; the viewer
passes the local protocol URL.

## Security Findings

| ID | Severity | Status | Finding |
| --- | --- | --- | --- |
| SEC-01 | High | **Fixed** (Phase 3F) | Path-swap TOCTOU between verification and move/delete → operations now go through one open handle; verified by path-swap tests |
| SEC-02 | High | **Fixed** (Phase 3J) | Rename target corruption from unaligned struct writes + missing NUL terminator → fixed; 15/15 and 3/3 suite runs |
| SEC-03 | High | **Fixed** (Phase B review) | Media streaming did not compare the opened handle's identity with the scan record → 403 on mismatch |
| SEC-04 | Medium | **Fixed** | Restore accepted a source outside the quarantine folder (forged row) → handle-based containment |
| SEC-05 | Medium | **Fixed** | Purge/restore could race with a swapped file → handle-based operations |
| SEC-06 | Medium | **Fixed** | Recovery could mistake a replacement file for the completed copy → hash check |
| SEC-07 | Low | **Open** | `export_scan_report` writes to any destination string the frontend passes (the native save dialog authorizes it, but a compromised frontend could overwrite arbitrary files with user privileges). Mitigation: strict CSP, no remote content. Recommendation: re-validate the destination or derive it only from the dialog |
| SEC-08 | Low | **Open** | Single-instance assumption: crash recovery could reconcile another running instance's session |
| SEC-09 | Low | **Open** | Real power loss never tested (recovery by simulation only) |
| SEC-10 | Low | **Open (by design)** | No secure erase on SSD; documented, never marketed |
| SEC-11 | Informational | Accepted | `style-src 'unsafe-inline'` is required by the styling approach; scripts remain `'self'` |
| SEC-12 | Informational | Open | WebView2-specific behavior (PDF worker, media codecs) unverified |

Checked and found sound: SQL injection (all statements parameterized; the only
dynamic SQL is a fixed ORDER BY whitelist and `IN` placeholders generated from
a count), command injection (no shell execution in production code), XSS (no
`dangerouslySetInnerHTML`; HTML export escapes all fields), CSP (no remote
origins), Tauri capabilities (only `core:default`, `dialog:allow-open`,
`dialog:allow-save`), IPC validation (typed commands; page sizes validated),
ZIP/XML extraction (not implemented - Office excluded), temporary files (none
in preview exports; atomic rename for reports), secrets (none in the repo).

## Dependency Findings

| Dependency | Type | Used | Runtime | Notes |
| --- | --- | --- | --- | --- |
| tauri 2 / tauri-build | Rust | Yes | Yes / build | Framework |
| serde, serde_json | Rust | Yes | Yes | Models / settings / export |
| rusqlite (bundled) | Rust | Yes | Yes | SQLite |
| thiserror | Rust | Yes | Yes | Error types |
| tauri-plugin-dialog | Rust/npm | Yes | Yes | Native dialogs |
| walkdir | Rust | Yes | Yes | Traversal |
| blake3 | Rust | Yes | Yes | Hashing |
| windows-sys | Rust | Yes | Yes | Win32 FFI |
| image | Rust | Yes | Yes | Image preview |
| tempfile | Rust | Yes (dev) | No | Tests only |
| react, react-dom | npm | Yes | Yes | UI |
| @tauri-apps/api, plugin-dialog | npm | Yes | Yes | IPC / dialogs |
| tailwindcss, @tailwindcss/vite | npm | Yes | Build | Styling |
| vite, @vitejs/plugin-react, typescript | npm | Yes | Build/dev | Tooling |
| vitest | npm | Yes | Dev | Tests |
| pdfjs-dist 6.5.438 | npm | Yes | Yes | PDF rendering (large) |

- `cargo audit`: **0 vulnerabilities** (401 crates, RustSec DB).
- `npm audit`: **0 vulnerabilities**.
- `npm outdated`: only `typescript` 6.0.3 → 7.1.2 (major version; **not updated** as instructed).
- `cargo outdated` is not installed: Rust version currency was not checked.
- No unnecessary dependency was identified.

## Architecture Findings

The pipeline (scanner → hashing engine → SQLite repository → quarantine/
restore/purge → preview/reports → Tauri IPC → React) is coherent, and its
invariants are enforced at several layers (typed models, CHECK constraints,
single guarded writer, transactions, handle-based file operations, audit rows
that are never deleted).

| ID | Severity | Finding |
| --- | --- | --- |
| ARC-01 | Medium | The single guarded SQLite connection serializes long scans with UI reads; measured acceptable so far, worth revisiting at 1M+ files |
| ARC-02 | Low | Manual Rust↔TS type mirroring (CQ-18) |
| ARC-03 | Low | Large modules (CQ-12) mix orchestration and persistence |
| ARC-04 | Informational | Test helper duplication (`insert_file`, `TestContext`) across five test files |

Data-integrity checks: transactions around every multi-row write; recovery is
idempotent and preserves audit rows; backup/restore verified; no data loss was
observed in any test; the 100k-file scan produced complete, consistent results.

## Testing Quality Assessment

- Tests call production functions (verified in the Phase B review).
- 155 Rust tests + 13 Vitest tests; heavy tests (benchmarks, >4 GiB hashing,
  media fixtures) are `#[ignore]` and documented.
- Environment-dependent tests exist (ACL tests may skip when not reproducible;
  cross-volume tests need a second drive) - they declare that.
- Real flaky tests were found and fixed during the project (locked-file wait,
  shared scratch directory, rename corruption). Flakiness is possible in
  principle under heavy load; two consecutive full-suite runs are used as the
  stability bar.
- No coverage measurement (`cargo-llvm-cov` unavailable).
- GUI behavior has no automated coverage: this is the main testing gap.
- Simulated crash recovery (reopen) is not a real power-loss test.
- Some assertions are environmental by nature (working set, timing).

## Performance Findings

Fresh measurements (release, this audit):

```
load 20 groups   (50k members): per-group 5.77 ms → batched 3.95 ms
load 200 groups  (50k members): per-group 41.58 ms → batched 19.47 ms
export at 50k members: csv 143 ms · json 127 ms · html 87 ms
huge group: 5,000 members loaded in 4.73 ms (DOM was the bottleneck)
```

Previously measured in this project: 10k mixed files 14 s; 100k files 141 s
(mixed dataset) and 161 s (pathological same-size dataset after the grouping
fix); 100k before the fix 3082 s; process working set 8–10 MiB; a 5.7 MB PNG
preview in 32 ms. The pathological 100k scan (~32 files/s in the oldest run)
remains a documented weak spot. No numbers here are estimates.

## Risk Matrix

| ID | Risk | Severity | Verified? |
| --- | --- | --- | --- |
| SEC-01/02/03 | Prior High file-operation flaws | High | Fixed, verified by tests |
| SEC-07 | Export destination trust | Low | Verified by code review |
| SEC-08 | Single instance | Low | Verified by design review |
| SEC-09 | Real power loss | Low | Unverified (simulation only) |
| CQ-16 | Media cleanup may not run | Low | Suspected (React ref timing) |
| CQ-17 | Unhandled destroy rejection | Low | Suspected |
| ARC-01 | DB writer serialization | Medium | Verified by design |
| PERF-01 | 100k pathological scan slowness | Medium | Verified by measurement |
| GUI-01 | No GUI verification | Medium | Unverified (owner step) |
| DEP-01 | pdfjs-dist bundle size | Low | Verified |

## Recommended Remediation Plan

1. **Before distribution (High impact, small effort)**
   - Rebuild the Beta installer from the latest commit (the last validation
     installer predates the Phase B/C code).
   - Owner: run the GUI checklist (scan → results → preview → PDF).
2. **Medium**
   - Validate/report the export destination (SEC-07).
   - Document or enforce a single-instance policy (SEC-08).
   - Fix the MediaViewer cleanup (CQ-16) and the unhandled destroy rejection
     (CQ-17).
3. **Low**
   - Clean the 9 clippy warnings and the test-only warnings.
   - Narrow the unchecked `as` casts (CQ-13, CQ-14).
   - Split the two largest modules when touched next.
4. **Process**
   - Install cargo-deny / llvm-cov / ESLint / Gitleaks if you want those gates.
   - Consider codegen for the Rust↔TS types.

## Final Classification

| Area | Rating |
| --- | --- |
| Critical Security Issues | None open (3 High fixed earlier) |
| High Security Issues | None open |
| Functional Defects | None reproduced at the backend level; GUI unverified |
| Data Integrity Risks | Low - strong transactional and recovery design, power loss untested |
| Code Quality | Good, with 25 clippy warnings and two large modules |
| Dead Code | None found |
| External Connectivity | None at runtime |
| Performance | Good at normal scale; pathological 100k case is slow |
| Maintainability | Good; manual type mirroring is the main drift risk |

This is **not** a "Production Ready" verdict: the GUI acceptance items are
still pending with the owner, and the documented Medium risks remain open.
