# Runtime Reliability & Resource Lifecycle Report

Branch: `fix/runtime-reliability` (from `5d9e110`) · Date: 2026-12-18
No merge to `main`, no installer, no database change, no scanner/hash/quarantine behaviour change.

## 1. Baseline

- Source: `5d9e110` (the audited state; the audit reports live on the separate
  `audit/deep-project-audit` branch and were left untouched).
- 155 Rust + 13 Vitest tests passing before the phase.

## 2. Confirmed problems (reproduced before fixing)

| ID | Problem | Evidence |
| --- | --- | --- |
| RT-01 | `MediaViewer` does not release the media source on unmount | New test `MediaViewer.test.tsx` failed: *expected "pause" to be called at least once*. Cause: React detaches callback refs before passive-effect cleanup, so `mediaRef.current` is already `null` in the cleanup. |
| RT-02 | `PdfViewer` calls `loadingTask.destroy()` without handling a rejection | New test `PdfViewer.test.tsx` failed: the `catch` handler of the returned thenable was never attached. |
| RT-03 | Flaky parallel test under full-suite load | `modified_files_during_parallel_hashing_are_rejected` failed once in a full run: 20 small files were hashed before the first result was applied. |
| RT-04 | 18 clippy warnings | `cargo clippy --all-targets` |

## 3. Problems not confirmed

| ID | Suspected | Result |
| --- | --- | --- |
| RT-05 | Memory accumulation after repeated preview open/close | **NOT VERIFIED**: jsdom heap is not WebView2 memory; no real measurement was possible here. Object-count checks (DOM elements, destroy calls) were used instead. |
| RT-06 | Race when switching pages while a render is running | The existing `cancel()` before each render and the `cancelled` flag were verified by reading the source; the component test confirms `cancel()` is called on unmount. |

## 4. Fixes implemented (before/after)

| ID | Fix | Before | After |
| --- | --- | --- | --- |
| RT-01 | Capture the element inside the effect and release it in the cleanup (`MediaViewer.tsx`) | 1 of 2 tests failed | 2 of 2 pass |
| RT-02 | `loadingTask.destroy().catch(() => {})` in both teardown paths (`PdfViewer.tsx`) | 1 of 3 failed | 3 of 3 pass |
| RT-03 | Dataset enlarged to 40 x 1 MiB so workers are still busy when the first result is applied | intermittent failure | 5/5 isolated and 2/2 full-suite rounds pass |
| RT-04 | All 18 clippy warnings fixed without behaviour change (unused imports, let-chains, entry API, `as_chunks`, slice::from_ref, parameter grouping, test hygiene, `wait()` on a child process) | 18 warnings | **0 warnings** |

No `allow` was added to hide a warning.

## 5. Tests and actual results

New component tests (`src/components/`):

- `MediaViewer.test.tsx` (2): source released on unmount; previous source released on file switch.
- `PdfViewer.test.tsx` (3): loading task destroyed on unmount; render cancelled on unmount; a rejection of `destroy` is handled.
- `PreviewStress.test.tsx` (7): 50 image previews, 50 PDFs (destroy called 50 times), 50 videos (pause/load called 50 times), rapid switching (11 switches destroy the previous document each time), close during load (no state update, no console error), corrupted file switched while open (error shown, no crash), large text preview.

Full regression:

| Command | Result |
| --- | --- |
| `cargo fmt --check` | OK |
| `cargo check` | OK, no warnings |
| `cargo test` | **155 passed, 0 failed** (+16 ignored heavy tests), two consecutive full rounds |
| `cargo clippy --all-targets` | **0 warnings** |
| `npm run typecheck` | OK |
| `npm run build` | OK |
| `npm test` | **25 passed** (13 previous + 12 component) |

## 6. Resource measurements

| Metric | Result |
| --- | --- |
| Media elements left after 50 open/close cycles | 0 |
| PDF loading tasks destroyed after 50 cycles | 50 of 50 |
| Video sources released | 50 of 50 (pause + remove src + load) |
| Images left after 50 cycles | 0 |
| Render task cancelled on unmount | Confirmed by test |
| Memory before/after | **NOT VERIFIED** (jsdom is not WebView2; no leak claim is made) |

## 7. Runtime network monitoring

Observed in the previous validation at the same protocol code (the app plus
six WebView2 processes): **no TCP connections and no UDP endpoints** while
starting and idling. Nothing network-related changed in this phase.

| Activity | Status |
| --- | --- |
| Application start / idle | Verified (earlier observation, unchanged code) |
| Scan start / scan end | **NOT VERIFIED** (GUI cannot be driven) |
| Report export | **NOT VERIFIED** |
| Opening a PDF / playing video or audio | **NOT VERIFIED** |
| Quarantine / restore / purge | **NOT VERIFIED** |

The local `dhpmedia` protocol is not an internet connection.

## 8. Remaining risks

- WebView2-level behaviour (real playback, PDF rendering) still needs the owner.
- Real memory behaviour of repeated previews is unmeasured.
- The component tests use mocks for pdf.js; they verify lifecycle logic, not
  actual rendering.

## 9. Files changed

- `src/components/MediaViewer.tsx`, `src/components/PdfViewer.tsx`
- `src/components/MediaViewer.test.tsx`, `src/components/PdfViewer.test.tsx`,
  `src/components/PreviewStress.test.tsx` (new)
- `src-tauri/src/preview/media.rs`, `src-tauri/src/database/migrations.rs`,
  `src-tauri/src/file_manager/handle_ops.rs`,
  `src-tauri/src/file_manager/quarantine.rs`, `src-tauri/src/models/hash.rs`,
  `src-tauri/src/scanner/runner.rs`, `src-tauri/src/scanner/validation.rs`,
  `src-tauri/src/state.rs`
- `src-tauri/tests/hash_tests.rs`, `performance_tests.rs`,
  `beta_acceptance_tests.rs`, `quarantine_tests.rs`, `workflow_tests.rs`,
  `parallel_tests.rs`
- `package.json`, `package-lock.json` (dev-only: @testing-library/react,
  @testing-library/dom, jsdom)
- this report
