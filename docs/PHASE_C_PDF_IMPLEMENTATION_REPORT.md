# Phase C - PDF Preview Implementation Report

Branch: `feature/multiformat-preview` · Date: 2026-12-18
Status: **backend IMPLEMENTED + UNIT/INTEGRATION TESTED** · WebView2 rendering: NOT VERIFIED

## 1. What was implemented

- PDF files are streamed through the existing bounded `dhpmedia` protocol
  (never loaded into memory as a whole): `src-tauri/src/preview/media.rs`
  now has a PDF stream class (200 MiB limit) sharing one `serve_stream`
  core with video/audio (Range, HEAD, identity fail-closed, signature check
  `%PDF-`, 16 MiB per-response cap).
- `PreviewContent::Pdf { url, size }` classification in
  `src-tauri/src/preview/mod.rs` (missing, unreadable, too large, unsupported
  are distinct states).
- Frontend `src/components/PdfViewer.tsx` on **pdfjs-dist 6.5.438** (pinned):
  page navigation, zoom steps, page X / total, error states (password,
  corrupted, missing, unknown), single-page canvas rendering, document and
  render task destroyed on file switch and unmount.
- Unified `PreviewDialog` dispatches PDF to its own viewer.
- Error mapping (`src/utils/pdfError.ts`) is a pure, unit-tested helper.
- i18n: all new strings in English and Arabic.

## 2. Dependency decision

| Item | Value |
| --- | --- |
| Package | `pdfjs-dist` 6.5.438 (pinned, exact) |
| License | Apache-2.0 |
| Maintenance | Mozilla-maintained, active |
| Known vulnerabilities | `npm audit`: 0 |
| Size | Large (the build warns about the chunk size); future work: lazy-load `PdfViewer` |
| Why | Renders PDF to canvas locally, runs with PDF scripting disabled, and lets us forbid annotations (no link following). Alternatives: the WebView2 native viewer (`<embed>`, less control over scripting/external requests) and pdfium bindings (native binary to ship). |

## 3. Security posture (code-reviewed)

- Only a database `file_id` crosses the boundary; the path is resolved in the
  backend; identity must be recorded and match (Phase B rules).
- No annotation layer is created, so embedded links are not interactive.
- pdf.js scripting is not enabled (the default); no `isEvalSupported` option
  exists in v6 (removed from the API - verified in the installed types).
- No remote fonts, cmaps or standard-font data are configured: no external
  requests. Consequence: PDFs relying on non-embedded standard fonts may
  render with fallback metrics.
- HTTP Range served by our protocol; pdf.js fetches chunks lazily
  (`disableAutoFetch`, 256 KiB chunks).
- CSP was reviewed: the worker is bundled from `'self'`; no new origin is
  needed. If pdf.js uses `blob:` internally in a way CSP blocks, this would
  surface only in a real WebView2 run (NOT VERIFIED).

## 4. Tests and actual results

| Level | Result |
| --- | --- |
| IMPLEMENTED | Yes |
| UNIT TESTED | Yes - Rust: `pdf_is_classified_and_streamed_with_ranges`, `pdf_signature_mismatch_is_refused`, `pdf_named_as_media_is_refused`, `oversized_pdf_is_refused_without_reading` (4 passed). TS: `pdfErrorKind` mapping (2 passed). |
| INTEGRATION TESTED | Yes for the backend: real SQLite row + real PDF bytes + Range through `serve_stream` (206, `application/pdf`, exact bytes); sparse 200 MiB+ file refused with 413 before reading. |
| SECURITY TESTED | Partially - signature mismatch (415), extension/class mismatch (415), size limit (413), identity (Phase B tests), containment (Phase B tests). pdf.js runtime isolation is code-reviewed only. |
| WEBVIEW2 VERIFIED | **No** |
| OWNER GUI VERIFIED | **No** |

Full regression after the change: `cargo fmt --check` OK, `cargo check` OK,
`cargo test` **155 passed, 0 failed** (+16 ignored heavy), `npm run typecheck`
OK, `npm run build` OK, `npm test` **13 passed**.

## 5. Requested test list vs actual coverage

| Requested | Actual |
| --- | --- |
| Single-page PDF | Backend stream tested; viewer rendering NOT VERIFIED |
| Multi-page PDF | NOT VERIFIED (no real multi-page fixture generated; viewer unobserved) |
| Arabic PDF | NOT VERIFIED (needs an embedded-font fixture and GUI) |
| Large PDF | Backend limit tested (413); rendering a large PDF NOT VERIFIED |
| Corrupted PDF | Backend signature test (415); viewer error mapping unit tested; NOT GUI VERIFIED |
| Encrypted PDF | NOT VERIFIED with a real encrypted file; viewer mapping (`PasswordException`) unit tested |
| PDF with external links | By design no annotation layer; NOT visually VERIFIED |
| PDF with embedded JavaScript | Not executed by design (scripting off, no eval API); NOT verified with a malicious real file |
| PDF with images and fonts | NOT VERIFIED |
| Switching during load | Cleanup implemented (destroy loading task/document); NOT GUI VERIFIED |
| Closing during load | Same cleanup; NOT GUI VERIFIED |

## 6. Limitations and risks

- WebView2 rendering, zoom, page navigation and worker/CSP behavior are
  unverified until the owner runs it.
- No real-world PDF fixtures were created beyond a minimal valid PDF; the
  handcrafted PDF is valid but trivial.
- Standard fonts/cmaps are not shipped: some PDFs may look different.
- PDF chunk preload is lazy; a huge PDF may be slow on a slow disk.
- The pdf.js bundle increases the frontend size (warning only).

## 7. Constraints respected

Work done on `feature/multiformat-preview`; no merge to `main`; installer
untouched; Phases D and E not started; no broad cleanup; only one dependency
added (`pdfjs-dist`, pinned, justified above); no failing test hidden; no
WebView2 claim.
