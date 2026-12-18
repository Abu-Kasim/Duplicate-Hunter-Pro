# Deep Audit - Independent Findings Validation

Date: 2026-12-18 · Validates: `docs/DEEP_PROJECT_AUDIT_REPORT.md`
Branch: `audit/deep-project-audit` · HEAD `0f74bb4` · Working tree clean
Audited baseline claimed by the report: commit `5d9e110` - **confirmed** as the
direct parent of `0f74bb4` and as the state of the source when the audit ran.

Method: every claim was re-derived from the source, the filesystem or actual
runtime observation. No project code was modified. The audit report itself is
a document, not code.

## 1. External connections

### Runtime monitoring (actual observation, not text search)

The desktop application was launched (release build) and its whole process
tree sampled twice: 7 processes (1 x `duplicate-hunter-pro.exe` + 6 x
`msedgewebview2.exe`).

```
sample 1 (after 8 s):  no TCP connections · no UDP endpoints
sample 2 (after 16 s): no TCP connections · no UDP endpoints
```

Result: **confirmed** for startup and idle on the dashboard - the application
and its WebView2 processes open no network sockets. DNS was therefore not
used either (no connection followed).

### Inventory classification

| Reference | Class | Evidence |
| --- | --- | --- |
| `http://dhpmedia.localhost/{file_id}` | Local, in-app runtime | Source (`preview/mod.rs`); custom Tauri protocol |
| `http://ipc.localhost`, `ipc:` | Local, in-app runtime | CSP |
| `http://localhost:1420` | Build/dev only | `tauri.conf.json` devUrl |
| `https://schema.tauri.app/config/2` | Documentation/schema only | `tauri.conf.json` |
| rust-lang/tauri/vite doc links | Documentation only | `Cargo.toml`, `vite.config.ts` |
| crates.io / npm registry | Build time | Lock files |

Install time: the NSIS installer performs no network access (no update check
in the product; no updater plugin is installed - verified in `Cargo.toml` and
`capabilities`).

Search results re-confirmed: no `fetch(`, `XMLHttpRequest`, `WebSocket`,
`EventSource`, `sendBeacon`, CDN, Google Fonts, telemetry, analytics, crash
reporting, or auto-update endpoint anywhere in the product source.

**NOT VERIFIED**: connections while a PDF, video or audio is actually opened -
that requires driving the GUI, which this environment cannot do.

Confidence: High for the idle/runtime claim; High for the static inventory.

## 2. Preview lifecycle review

| ID | Classification | File / line | Evidence | Result | Confidence |
| --- | --- | --- | --- | --- | --- |
| LC-01 | Confirmed (design) | `PdfViewer.tsx:81,95` | `renderTaskRef.current?.cancel()` before each render and in cleanup | Previous render cancelled; document + loading task destroyed (`:84`) | High (code) |
| LC-02 | Confirmed | `PdfViewer.tsx:65,84` | `void loadingTask.destroy()` without `.catch` | If `destroy()` rejects, it is an unhandled rejection | High that the pattern exists; Medium that it ever rejects |
| LC-03 | Confirmed | `PreviewDialog.tsx:32-35` | `getFilePreview().then().catch()` | Preview request failures are handled | High |
| LC-04 | Confirmed | `MediaViewer.tsx` | React props only; no `addEventListener`, no object URLs anywhere in the components | Nothing else to detach; base64/data URLs need no revoke | High |
| LC-05 | Probable issue | `MediaViewer.tsx` cleanup | React detaches refs during commit, before passive-effect cleanup, so `mediaRef.current` is already `null` when cleanup runs | The explicit `pause/remove src/load` likely never executes; the element removal still stops playback | Medium (code reasoning, not runtime-observed) |
| LC-06 | Confirmed | `PdfViewer.tsx:88-115` | Cancelled flag + destroy on effect cleanup | Switching files while loading tears down the previous document | High (code) |
| LC-07 | NOT VERIFIED | - | Memory growth after repeatedly opening/closing previews | Needs a runtime measurement in the real app | Low |
| LC-08 | Confirmed | `media.rs` | File handle is dropped when the response is built; 200 concurrent Range requests passed | No handle leak in the protocol | High (tested) |

## 3. 100k-file performance (re-measured, reproducible)

Command: `DHP_VALIDATION_FILES=100000 cargo test --release --test benchmarks benchmark_large_scale_validation -- --ignored --nocapture`
Environment: Windows 11, SSD, release build. Dataset: 100,000 mixed files
(256 B - ~700 B, pairs/groups/unicode/empty), 1 repetition, 3 scans.

```
cold 1 worker : total=148.90s traversal=9307ms hashing=138758ms (hash_file=123913ms hardlink=83ms writer=0ms) grouping=739ms files=100000 hashed=100000 reused=0 groups=12001 errors=0 => 672 files/s cpu=40.86s (27%) peak_ws=13.9 MiB db=54.94 MiB
warm 4 workers: total=29.88s  traversal=9057ms hashing=20067ms  (writer=15422ms)                                        => 3346 files/s cpu=35.20s (118%) peak_ws=15.7 MiB
warm 1 worker : total=37.52s  traversal=9264ms hashing=27477ms  (hash_file=10824ms)                                     => 2665 files/s cpu=29.66s (79%)  peak_ws=15.7 MiB
```

| Phase | Cold share |
| --- | --- |
| File enumeration (traversal) | ~6% (9.3 s) |
| File reading + hashing | ~93% (138.8 s; first-open dominated, see Phase 2C.2) |
| Duplicate grouping (SQLite) | ~0.5% (0.74 s) |
| Memory | peak working set 13.9-15.7 MiB |
| UI rendering | **NOT VERIFIED** (no GUI measurement) |

All three scans passed the full database integrity checks. This confirms the
earlier mixed-dataset measurement (~141 s cold) and refines it.

The pathological same-size dataset figure (~161 s / 32 files/s in an older
run) was **not re-run** in this validation.

## 4. Clippy warnings - individual review

Actual enumeration this round: **18** warnings (the report said 25; the
difference is counting summary lines and run-to-run variance). Reviewed:

| # | File:line | Lint | Real problem? | Impact | Fixable without behavior change? |
| --- | --- | --- | --- | --- | --- |
| 1 | `preview/media.rs:23` | unused import `Path` | Hygiene only | None | Yes |
| 2 | `database/migrations.rs:57` | collapsible if | No | Readability | Yes |
| 3 | `file_manager/handle_ops.rs:494` | collapsible if (test) | No | Readability | Yes |
| 4 | `file_manager/quarantine.rs:96` | contains_key + insert | No (same map operation) | Minor | Yes |
| 5 | `models/hash.rs:100` | chunks_exact constant size | No | Clarity | Yes |
| 6 | `scanner/runner.rs:304` | 8 arguments | Slight design smell (`scan_roots`) | Maintainability | Yes (options struct) |
| 7-8 | `scanner/runner.rs:736,874` | collapsible if | No | Readability | Yes |
| 9 | `state.rs:76` | collapsible if | No | Readability | Yes |
| 10-11 | `scanner/validation.rs:245,259` | unnecessary clone (tests) | No | Test hygiene | Yes |
| 12 | `tests/hash_tests.rs:730` | redundant binding | No | Test hygiene | Yes |
| 13-14 | `tests/performance_tests.rs:9,13` | unused imports | No | Test hygiene | Yes |
| 15 | `tests/workflow_tests.rs:109` | unnecessary mut | No | Test hygiene | Yes |
| 16 | `tests/beta_acceptance_tests.rs:15` | unused import | No | Test hygiene | Yes |
| 17 | `tests/quarantine_tests.rs:1283` | unused variable | No | Test hygiene | Yes |
| 18 | `tests/quarantine_tests.rs:195` | spawned process never waited | Minor test-resource hygiene | Test only | Yes (`WaitForExit` / `wait`) |

No warning hides a defect; none was suppressed with `allow` except two documented
`#[allow(clippy::too_many_arguments)]` on the hashing functions.

## 5. Dead code - rechecked

| Candidate | Method | Evidence | Verdict |
| --- | --- | --- | --- |
| Rust dead code | `cargo clippy --all-targets` (includes dead_code) | No dead-code lint | None |
| TS unused files | Import graph check | Only `src/i18n/index.tsx` looked unreferenced; it is imported as the `../i18n` directory index | False positive |
| Direct dependencies | Manual reference check | Every npm/cargo direct dependency is imported somewhere | None unused |
| `scheduler/mod.rs` | Source + docs | Registered in `lib.rs`, documented as reserved | Intentionally empty |
| Tauri-registered modules | `lib.rs` | All commands/protocols referenced from `lib.rs` and `commands/mod.rs` | Registered |

Nothing was deleted.

## 6. Data security re-review (source level)

| Function | Failure paths checked | Status |
| --- | --- | --- |
| Scanner | Walk errors, vanished files, non-UTF-8 paths, cancel mid-run: each recorded, batches persisted before stop | Confirmed by tests |
| Hashing | Short read, changed size/mtime/identity, unreadable files: error states, never grouped | Confirmed by tests |
| Grouping | Only stable hashed rows; cancelled scans create no groups | Confirmed by tests |
| Quarantine | Row written before move; changed file refused; locked file refused; hardlink aliases skipped; handle-based move | Confirmed by tests |
| Restore | Containment on the handle's real path; no overwrite; post-move verification with handle-based rollback | Confirmed by tests (rollback via test-injection) |
| Purge | Handle containment + hash re-check + handle delete; partial results independent | Confirmed by tests |
| Preview | file_id boundary, identity fail-closed, signature checks, size caps | Confirmed by tests |
| Reports | Atomic temp + rename, CSV/HTML escaping, JSON via serde | Confirmed by tests |

Open failure-mode gaps (unchanged): real power loss, disk full, and the
pre-open TOCTOU window.

## 7. Test quality

- Tests call production functions (verified earlier by reading the call sites).
- 155 Rust + 13 Vitest passing at the baseline; 16 heavy tests ignored with documented reasons.
- Environment-dependent tests: ACL (may skip), cross-volume (needs a second drive).
- Duplicated helpers across test files (`insert_file`, contexts) - Low.
- Missing edge coverage: GUI behavior, real power loss, disk-full, codec playback.
- Coverage cannot be measured (`cargo-llvm-cov` not installed).
- Two real defects were previously caught by flaky full-suite runs; two consecutive green runs remain the stability bar.

## 8. Claims From Previous Audit That Could Not Be Independently Verified

| Claim | Why |
| --- | --- |
| That no network connection occurs while playing video/audio or opening a PDF | Cannot drive the GUI in this environment |
| WebView2-specific behavior (PDF worker, codecs, CSP) | No GUI observation |
| MediaViewer cleanup never runs | Code reasoning only; not observed at runtime |
| Memory does not accumulate across repeated preview open/close | No runtime instrumentation available |
| `pdfjs-dist` makes no hidden network call in all code paths | Static review only |
| Real power-loss recovery | Simulation only |
| HDD performance | No HDD available |
| The ~32 files/s pathological 100k number | Not re-run in this validation (the mixed 100k case was: 672 files/s cold) |
| Rust dependency currency | `cargo outdated` not installed |
| Full-project coverage | No coverage tool installed |

## 9. Validation verdict

The audit report's central claims hold: the repository baseline is correct,
there are no open High/Critical security findings, no dead code or unused
direct dependencies, no runtime network connections (observed), and the
documented performance and quality findings are reproducible. Its warning
count was slightly off (18 enumerated now vs 25 reported) and many
WebView2-level claims remain unverified by nature.

Confidence in the audit overall: **High** for source-level and measured
claims; **Low/Unverified** for GUI- and power-loss-dependent ones.

No issue was fixed, no branch merged, no installer touched. Awaiting the
owner's decision.
