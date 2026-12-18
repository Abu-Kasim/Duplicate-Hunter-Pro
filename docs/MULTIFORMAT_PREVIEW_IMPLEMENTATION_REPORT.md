# Multi-Format Preview Engine Implementation Report

Branch: `feature/multiformat-preview` (from commit `791bd3e`)
Date: 2026-12-18 · Status: **Phase A complete** · Phases B–F: not started

No format is marked SUPPORTED in this report. Per the acceptance rule, a
format is supported only after a representative real file was rendered or
played in the actual Windows Tauri application, and that observation is
performed by the owner (GUI observation is not possible in this session).

## Phase A.1 - Audit of the existing preview

Current implementation (`src-tauri/src/preview/mod.rs`, `commands/preview.rs`,
`src/components/PreviewDialog.tsx`, `src/services/previewService.ts`,
`src/types/preview.ts`):

- One command `get_file_preview(file_id)`; only database rows can be
  previewed (no arbitrary paths).
- Images: JPEG, PNG, WebP, BMP validated by magic then decoded with hard
  limits (20 MiB file, 8192 px, 128 MiB allocation); returned as base64.
- Text: extension allowlist, 64 KiB cap, binary rejection, UTF-8 boundary
  truncation.
- Errors are explicit states: unsupported, missing, access denied, too
  large, corrupted.
- Measured: a 5.7 MiB PNG previews in ~32 ms, base64 +33.3%, working set
  +7.5 MiB.
- Frontend: one modal with a single conditional body; no media streaming,
  no PDF, no Office.

WebView2 in this environment: 159.0.4402.55 (recent Chromium).

## Phase A.2 - Format and dependency matrix

Legend - Renderer: `native` (WebView element), `rust-extract` (Rust parses,
React renders structured data), `js-render` (frontend library).
Status: `existing` (implemented, unit tested), `planned`, `blocked`
(needs owner decision or cannot be done reliably).

### Images

| Format | Detection | Renderer | Dependency | Status |
| --- | --- | --- | --- | --- |
| JPEG, PNG, WebP, BMP | magic + decode | `<img>` (existing) | `image` (existing) | existing |
| GIF (incl. animation) | magic + decode | `<img>` animates natively | `image` + `gif` feature | planned |

### Video (codec-based, never extension-based)

| Container | Expected WebView2 support | Approach | Status |
| --- | --- | --- | --- |
| MP4 (H.264/AAC) | Yes (Chromium codecs) | custom protocol streaming with Range + `<video>` | planned |
| WebM (VP8/VP9/Opus) | Yes | same | planned |
| MOV | Only if the codecs inside are Chromium-supported | same; the `<video>` element decides, an error state is shown otherwise | planned - expected often unsupported |
| AVI | Generally no (divx/xvid/mjpeg not in Chromium) | detect + clear unsupported message | planned - expected unsupported |
| MKV | No (Matroska not supported by Chromium) | detect + clear unsupported message | planned - expected unsupported |

No transcoding is planned: it would require FFmpeg and change the product.
The element's own `error` event is the codec authority, not the extension.

### Audio

| Format | Expected WebView2 support | Renderer | Status |
| --- | --- | --- | --- |
| MP3, WAV, OGG, M4A (AAC), FLAC | Yes (Chromium) | `<audio controls>` over the same streaming protocol | planned |

### PDF

| Format | Renderer | Dependency | Status |
| --- | --- | --- | --- |
| PDF | pdf.js to canvas (page nav, zoom, page count) | `pdfjs-dist` (Mozilla, active, Apache-2.0) | planned |

Configured without PDF JavaScript execution (`isEvalSupported: false`,
scripting disabled), no external requests (all resources local), page-by-page
rendering with a canvas size cap.

### Office

| Format | Approach | Dependency | Status |
| --- | --- | --- | --- |
| DOCX | Rust extraction of `word/document.xml` into a block model (paragraphs, headings, tables, inline images) rendered by React | `zip` + `quick-xml` (both maintained) | planned |
| XLSX, XLS | Rust reading via calamine; React table with sheet tabs and bounded rows | `calamine` (maintained, MIT) | planned |
| PPTX | Rust extraction of `ppt/slides/slideN.xml` + relationships; slide navigation, text and images | `zip` + `quick-xml` | planned |
| PPT (legacy) | Not practical without Microsoft Office or LibreOffice conversion | - | **blocked - owner decision** |
| DOC (legacy) | Same | - | **blocked - owner decision** |

Decisions that shaped this matrix:
- No HTML rendering from Office documents (no `dangerouslySetInnerHTML`):
  documents are parsed into structured data and rendered as React elements.
- Macros, embedded scripts, external links and remote resources are never
  processed: only the XML parts needed for display are read.
- No LibreOffice or Office installation is required for DOCX/XLSX/XLS/PPTX.

### Text

| Format | Status |
| --- | --- |
| TXT, CSV, LOG (+ existing allowlist) | existing; Unicode/Arabic tested |

## Phase A.3 - Proposed architecture

```
src-tauri/src/preview/
  mod.rs          dispatch, allowlists, limits, file_id authorization
  images.rs       magic detection + bounded decode (image crate)
  text.rs         bounded text reading
  documents.rs    docx / xlsx / pptx structured extraction
  media.rs        custom protocol with Range (video/audio/pdf bytes)
src/components/preview/
  PreviewDialog.tsx   shell: name, size, navigation, loading, errors
  ImageViewer.tsx  TextViewer.tsx  MediaViewer.tsx
  PdfViewer.tsx    DocxViewer.tsx  SheetViewer.tsx  SlidesViewer.tsx
```

Streaming: a Tauri URI scheme (`register_uri_scheme_protocol`) serves bytes
only for authorized database `file_id`s whose format is on the preview
allowlist, with HTTP Range support for seeking. Large media never go through
base64.

## Phase A.4 - Resource limits (proposed)

| Limit | Value |
| --- | --- |
| Image | 20 MiB, 8192 px, 128 MiB decode (existing) |
| GIF | same byte limit; animation handled by the browser |
| Video | 8 GiB streamed, never loaded |
| Audio | 1 GiB streamed |
| PDF | 200 MiB, one page rendered at a time, canvas cap 4096 px |
| Office | 100 MiB, 10k table rows, 200 sheets, 200 slides, 64 MiB text |
| Concurrent previews | 2 (semaphore), one per dialog |

Resources are released on close, file switch, unmount and error; viewers
cancel pending requests with an epoch counter.

## Phase A.5 - Security plan

- The `file_id` database boundary is preserved; the protocol validates the id
  against the database and the format allowlist on every request.
- Strict magic-byte validation in addition to extensions.
- No execution of document content; no scripts, macros or remote resources.
- Temporary files: none planned (all parsing in memory or streamed).
- Every new dependency (pdfjs-dist, calamine, zip, quick-xml) goes through
  `cargo audit` / `npm audit` and a review of its parser surface.

## Phase A.6 - Testing plan per phase

| Phase | Evidence required |
| --- | --- |
| B (video/audio) | Rust tests for the protocol (authorization, Range requests, allowlist); owner playback check |
| C (PDF) | Rust tests for bounded serving; owner page/zoom check |
| D (Office) | Rust extraction tests with generated DOCX/XLSX/PPTX fixtures; owner rendering check |
| E (dialog) | Vitest for classification helpers; owner navigation check |
| F (security/perf) | corrupted/oversized fixtures, memory and latency measurements, full regression |

GUI rendering/playback of every format must be observed by the owner in the
installed Tauri application before any format is marked SUPPORTED.

## Phase A.7 - Decisions requested from the owner

1. Legacy DOC and PPT: accept "unsupported without Microsoft Office or
   LibreOffice" (documented), or authorize a LibreOffice conversion
   dependency?
2. Video: accept codec-based support (MP4/WebM expected; MOV/AVI/MKV only if
   WebView2 supports their codecs - no transcoding)?
3. Confirm the proposed limits (section A.4).
4. Confirm the dependency set (pdfjs-dist, calamine, zip, quick-xml, image/gif).

## Status summary

| Phase | State |
| --- | --- |
| A Audit and matrix | COMPLETE (this document) |
| B Video and audio | IMPLEMENTED · UNIT TESTED · INTEGRATION TESTED (backend) · WebView2 playback pending owner |
| C PDF | NOT STARTED |
| D Office | NOT STARTED |
| E Unified dialog | NOT STARTED |
| F Security, performance, regression | NOT STARTED |

## Phase B report - secure streaming protocol (appended after Phase A)

Delivered:

- `src-tauri/src/preview/media.rs`: the `dhpmedia` stream serving logic.
  - Only a database `file_id` is accepted; the path is resolved from the
    database (no frontend filesystem access).
  - Format allowlist (Video: mp4, webm, mov, avi, mkv; Audio: mp3, wav, flac,
    ogg, m4a); anything else is 403.
  - HTTP Range support (single range, suffix ranges, clamped), `206` with
    `Content-Range`, `416` for unsatisfiable ranges.
  - **Every response is capped at 16 MiB** (`MAX_CHUNK_BYTES`), so an 8 GiB
    video is never loaded into memory even if the player requests the whole
    file.
  - Byte limits: video 8 GiB, audio 1 GiB (owner-approved); oversized files
    are refused with 413 before reading.
  - The file handle is dropped when the response is built.
- `src-tauri/src/lib.rs`: `register_uri_scheme_protocol("dhpmedia", ...)`
  bridging requests to `serve_media` through `AppState`.
- `src-tauri/tauri.conf.json`: CSP `media-src 'self' http://dhpmedia.localhost`.
- `src-tauri/src/preview/mod.rs`: `PreviewContent::Media { mediaKind, mime,
  url, extension }` classification; `media_url(file_id)` per platform.
- Frontend: `src/components/MediaViewer.tsx` (`<video>`/`<audio controls>`
  with play/pause/seek/volume/fullscreen from the native controls, error
  state for unsupported codecs, and cleanup that pauses, removes `src` and
  reloads empty on file change or unmount), `src/utils/previewKind.ts`
  (+ Vitest).

Actual test results (commands executed):

- `cargo test --lib media_tests`: 2 passed - real 100 kB MP3-named file in a
  real SQLite database: classification, full body with `audio/mpeg`,
  `bytes=10-19` slice equality, open-ended range, 416, unknown id 404; plus
  allowlist refusal (`exe`), missing file 404 and a sparse file above the
  audio limit → 413.
- `cargo test --lib media`: 2 passed - range parsing/clamping/errors and the
  allowlist.
- `npm test`: 11 passed (new `viewerKindFor` mapping test).
- Full suite: `cargo test` → **141 passed, 0 failed**; `npm run typecheck`,
  `npm run build` OK; `cargo fmt --check` and `cargo check` clean.

Status per the strict rules:

| Level | State |
| --- | --- |
| Implemented | Yes |
| Unit Tested | Yes |
| Integration Tested | Yes (in-process protocol logic with a real database and real files) |
| WebView2 Verified | **No** - actual playback needs the owner |
| Owner GUI Verified | **No** |

Codec limitations: no transcoding. MP4 (H.264/AAC) and WebM are expected to
play in WebView2; MOV plays only if its codecs are supported; AVI and MKV are
expected to be refused by the element and then show the explicit message.
Extension recognition is not support - the media element decides.

Open issues:

1. Playback of a real video/audio in the WebView2 window is unverified.
2. Chromium may request a huge range first; the 16 MiB cap is served as a
   shorter 206. It should re-request, but this must be confirmed by actual
   playback.
3. No real AVI/MKV fixtures were committed; expected-unsupported formats are
   documented rather than pretended.

