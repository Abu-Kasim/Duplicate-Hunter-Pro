# Independent Runtime Reliability Verification Report

Date: 2026-12-18 · Verifies commit `630e3f7` on `fix/runtime-reliability`
Environment: Windows 11 x64, WebView2 159.0.4402.55, rustc 1.100.1, Node 26.15.1
Mode: verification only - no code, branch, installer or user database was changed.

## Test records

| ID | Test | Steps | Actual result | Raw evidence | Status |
| --- | --- | --- | --- | --- | --- |
| V-01 | Commit exists as reported | `git log`, `git show --stat` | Branch `fix/runtime-reliability`, HEAD `630e3f765c14cedf47f9ffabd9cbbf5fab944031`, clean tree | 22 files changed, 1090 insertions, 99 deletions | PASS |
| V-02 | Backend diff does not change behavior | Read `git diff 5d9e110..630e3f7 -- src-tauri/src` | Let-chain merges, entry API, `as_chunks`, `slice::from_ref`, unused-import removal, `scan_roots` now takes `&ScanOptions` (same values used) | Diff reviewed hunk by hunk | PASS |
| V-03 | Rust regression | `cargo fmt --check`, `cargo check`, `cargo test` | fmt OK, check OK, **155 passed, 0 failed** (+16 ignored heavy) | Test output | PASS |
| V-04 | Frontend unit tests | `npm test` | **25 passed** in 7 files | Test output | PASS |
| V-05 | TypeScript type check | `npm run typecheck` | **FAILED** | `src/components/MediaViewer.test.tsx(59,38): TS2322 ... 'url' does not exist in type '{ kind: "image"; ... }'` | **FAIL** |
| V-06 | Production frontend build | `npm run build` (`tsc && vite build`) | **FAILED**, exit code 2 | Same TS2322 error; vite build never runs | **FAIL** |
| V-07 | Clippy | `cargo clippy --all-targets` | 0 warnings | Output | PASS |
| V-08 | Network at startup/idle | Launch release build, sample TCP/UDP for the whole process tree (7 processes): 2 samples | No TCP connections, no UDP endpoints | `Get-NetTCPConnection`/`Get-NetUDPEndpoint` output | PASS (idle only) |
| V-09 | Network during scan / detection / export / image, video, audio and PDF preview / quarantine / restore / purge | Would require driving the GUI | Not executed | - | NOT VERIFIED |
| V-10 | Idle memory baseline | Same run, `Win32_PerfFormattedData_PerfProc_Process` after 12 s | App: WS 28.8 MiB, Private WS 3.1 MiB, Private Bytes 4.2 MiB. Whole tree: **Working Set 328.9 MiB, Private Working Set 76.1 MiB** | Per-process table (7 rows) | PASS (baseline measured; no leak conclusion) |
| V-11 | 100 x open/close image, video/audio, multi-page PDF with memory measurement | Would require clicking the GUI and reading WebView2 memory | Not executed | - | NOT VERIFIED |
| V-12 | Concurrency/lifecycle in real WebView2 (close during load, switch during load, rapid page navigation) | GUI required | Not executed | - | NOT VERIFIED |
| V-13 | Lifecycle logic at component level (mocks) | Re-ran `src/components/*.test.tsx` within `npm test` | Media source released on unmount/switch, PDF loading task destroyed and render cancelled, rejection handler attached, 50-cycle stress counts correct | 25 tests passed | PASS (mock level only) |
| V-14 | Data safety cycle (originals unchanged, quarantine/restore/purge) | `cargo test` - the acceptance and quarantine suites | Existing cycle tests pass (byte comparisons, audit rows kept) | Test output | PASS (existing suite, not newly authored: the task forbids code changes) |
| V-15 | Database integrity after normal and abnormal close | Recovery/backup tests in the existing suite (simulated forced close + reopen) | All pass | Test output | PASS (simulated crash only) |

## Memory analysis

- Only the idle baseline was measured (V-10). A 100-cycle leak test needs the
  GUI running and a human or reliable automation; neither is available here.
- The baseline distinguishes the WebView2 processes (the bulk of the Working
  Set) from the application process (28.8 MiB WS, 4.2 MiB private bytes).
- A single baseline proves nothing about leaks; no leak claim is made.

## Findings

| ID | Severity | Finding | Reproduction | Impact | Verified? |
| --- | --- | --- | --- | --- | --- |
| IV-01 | **High (release readiness)** | `npm run build` and `npm run typecheck` fail at `630e3f7` because `src/components/MediaViewer.test.tsx:59` spreads a union `PreviewContent` and adds `url`, which TypeScript rejects | `npm run build` in the repo root | The frontend cannot be rebuilt from this commit; the previous report's "typecheck OK" was true before this test file was added | Confirmed |

No other defect was found. The runtime fixes themselves are source-verified and test-verified at the component level.

## Independent judgments

| Area | Judgment |
| --- | --- |
| Resource lifecycle | **Likely sound, not GUI-verified.** Cleanup is now proven at the component level (media release, PDF destroy/cancel, rejection handling). Real WebView2 behavior is unobserved. |
| Memory leak | **NOT VERIFIED.** No real WebView2 measurement was possible; the idle baseline alone proves nothing. |
| WebView2 stability | **NOT VERIFIED** for the fixed paths. |
| Data safety | **No regression observed** in the existing suites (155 Rust tests), including the acceptance cycle and recovery tests; independent new data-safety tests were not authored because the task forbids code changes. |
| External connections | **None observed** at startup/idle (0 TCP, 0 UDP across 7 processes). All activity-dependent cases remain NOT VERIFIED. |
| Merge readiness | **NOT READY** until IV-01 is fixed (the build fails). After a one-line type fix and a green `npm run build`, the commit is otherwise ready for review. |

Recommended fix for IV-01 (not applied): in the test, narrow the content
before spreading, for example build the media preview explicitly instead of
spreading the union.

Stopped after this report awaiting the owner's decision.
