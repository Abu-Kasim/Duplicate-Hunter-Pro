# Phase B — Independent Acceptance Review

Date: 2026-12-18 · Branch `feature/multiformat-preview` · Commit `c73f6cf` · Clean tree

This is an independent review of the Phase B streaming work. Existing test
results were not copied; the implementation was re-read and re-tested with new
edge cases. Levels are kept separate: Protocol tested / Container identified /
Codec identified / WebView2 playback verified.

## 1. Source verification

- `git rev-parse HEAD` = `c73f6cf` on `feature/multiformat-preview`, working
  tree clean.
- Re-read `src-tauri/src/preview/media.rs`, the protocol closure in
  `src-tauri/src/lib.rs`, `tauri.conf.json` (CSP:
  `media-src 'self' http://dhpmedia.localhost`) and the frontend viewer.
- The tests call the production functions (`serve_media`, `preview_file`,
  `parse_range`); no test re-implements the protocol.

## 2. HTTP Range compatibility (actual results)

Real 10,000-byte file in a real database, through `serve_media`:

| Case | Observed |
| --- | --- |
| Initial request (no Range) | 200, full body |
| `bytes=0-` | 206, `Content-Range: bytes 0-9999/10000`, `Content-Length: 10000`, `Accept-Ranges: bytes`, `Content-Type: audio/mpeg` |
| `bytes=0-1023` | 206, exactly 1024 bytes |
| Suffix `bytes=-100` | 206, last 100 bytes |
| Open-ended `bytes=5000-` | 206, bytes 5000..end |
| Out of bounds `bytes=10000-` | 416, `Content-Range: bytes */10000` |
| Malformed `bytes=abc` | 416 |
| Multiple ranges `bytes=0-10,20-30` | 416 (explicitly refused) |
| Empty file, no Range | 200, empty body |
| Empty file, `bytes=0-` | 416, `bytes */0` |

Not verified: **HEAD** - `serve_media` has no method awareness; the Tauri HTTP
layer may strip the body but this was not observed. Recorded as an open item
(Low).

File modified during preview: a short read is now detected and answered with
500 instead of a body shorter than the promised range. This is code-verified,
not race-tested.

WebView2 compatibility is **not** claimed: these are protocol-level results.

## 3. Resource and concurrency safety

- Stress test: 8 threads x 25 requests = 200 concurrent Range requests on the
  same file with different ranges; every response was 206 with exactly the
  expected 100 bytes. Handles are RAII (`File` drops inside `serve_media`);
  no sharing violation or exhaustion appeared under the stress.
- Memory bound: at most one chunk (`MAX_CHUNK_BYTES` = 16 MiB) plus the file
  handle per in-flight request. Per the directive this is not a global memory
  limit: up to N concurrent requests can each hold a chunk (N is bounded in
  the app by the two-preview limit; the protocol itself has no global cap).
- File handles are closed when the response is built; the frontend releases
  the stream (pause, remove `src`, `load()`) on switch/unmount.

## 4. Security review findings

| # | Finding | Severity | Cause | Fix | Test | Result |
| --- | --- | --- | --- | --- | --- | --- |
| S1 | A file replaced (or swapped for a symlink) after the scan was served | **High** | No comparison between the opened handle's identity and the recorded scan identity | Compare `identity_from_handle` with `files.file_identity`; refuse with 403 | `replaced_file_is_refused`, `symlink_replacement_is_refused` | **FIXED** |
| S2 | A file shrinking during streaming could yield a body shorter than the promised `Content-Range` | Medium | Short read was silently truncated | Return 500 with no body when the read is short | Not race-tested (documented) | **FIXED** |
| S3 | Empty file produced a bogus 1-byte range (would now hit S2) | Medium | `file_size - 1` underflow handling | Explicit empty-file branch: 200 empty / 416 for any Range | `empty_file_is_served_without_content` | **FIXED** |
| S4 | HEAD requests are not distinguished | Low | No method awareness in `serve_media` | Proposed: check `request.method()` in the protocol closure | None | **OPEN** |
| S5 | Rows without a recorded identity are served without the S1 check | Low | Identity is optional in the schema | Documented; only rows scanned by this version have it | None | **OPEN (documented)** |
| S6 | MIME type derives from the extension | Low | Container sniffing not implemented | The element decides playback; magic detected in the audit | Fixture audit | **OPEN (documented)** |

Checked and found sound: the URL carries only `file_id`; the path comes from
the database; no path traversal is possible through the protocol; CSP only
allows media from the custom origin; extension allowlist enforced; size limits
enforced before reading; oversized or missing files are refused.

## 5. Real media fixtures

Fixtures generated locally with VLC from `C:\Windows\Media\Alarm01.wav`
(not committed to the repository), served through `serve_media` with
`bytes=0-1023`.

| Format | Protocol tested | Container identified | Codec identified | WebView2 playback verified |
| --- | --- | --- | --- | --- |
| WAV | 206, 1024 bytes | RIFF/WAVE | No | **No** |
| MP3 | 206, 1024 bytes | MPEG audio (ID3/sync) | No | **No** |
| MP4 | 206, 1024 bytes | ISO-BMFF (`ftyp`) | No | **No** |
| WebM | 206, 1024 bytes | EBML DocType `webm` | No | **No** |
| AVI | 206, 1024 bytes | RIFF/AVI | No | **No** |
| MKV | 206, 1024 bytes | Matroska (EBML) | No | **No** |
| MOV | **Not available** (no licensed fixture generated) | - | - | - |

No PASS is recorded for playback: nothing was played in the actual
application.

## 6. Regression (actual)

| Command | Result |
| --- | --- |
| `cargo fmt --check` | OK |
| `cargo check` | OK, no warnings |
| `cargo test` | **146 passed, 0 failed** + 16 ignored heavy tests |
| `npm run typecheck` | OK |
| `npm run build` | OK |
| `npm test` | 11 passed |

Duplicate detection, scan workflow, database, quarantine, restore, purge and
the existing image/text previews are untouched and still pass.

## 7. Tests added by this review

`src-tauri/src/preview/mod.rs`:
- `audit_tests::range_request_matrix`
- `audit_tests::empty_file_is_served_without_content`
- `audit_tests::concurrent_range_requests_are_independent`
- `audit_tests::replaced_file_is_refused`
- `audit_tests::symlink_replacement_is_refused`
- `fixture_tests::audit_real_media_fixtures` (ignored; needs local fixtures)

## 8. Unresolved risks

- WebView2 playback of any format is unverified (owner step).
- HEAD behavior, identity-less rows, extension-based MIME (S4-S6).
- The short-read guard (S2) has no race test.
- MOV has no fixture.
- Global memory is not capped at the protocol level (per-request cap only).

## Verdict

Backend-level Phase B: **ACCEPTED WITH FINDINGS CLOSED** - S1 (High) was
found and fixed with tests; S2-S6 are fixed and tested in the final hardening
round (below). Proceeding to Phase C is not claimed; awaiting owner approval,
and WebView2 playback remains owner-verified.

## Final hardening round (after the first review)

| Item | Evidence | Test | Result |
| --- | --- | --- | --- |
| **S4 HEAD** | `serve_media(..., include_body)`; `lib.rs` passes `request.method() != HEAD`; HEAD returns the GET status and headers with an empty body | `head_requests_keep_headers_and_drop_the_body` (no Range and Range; empty file) | **FIXED** |
| **S5 identity (fail closed)** | The opened handle's identity must be recorded AND match; missing identity is refused | `files_without_a_recorded_identity_are_refused` (403), `replaced_file_is_refused`, `symlink_replacement_is_refused` | **FIXED** |
| **S6 MIME/content** | `identify_container` from signatures; extension/container consistency enforced (415); MIME derived from the container; codec explicitly not identified | `containers_are_identified_from_signatures`, `misleading_extensions_are_refused` (WAV named .mp4, text named .mp3) | **FIXED** |
| **S2 short read** | `read_range` extracted and tested with a deterministic trickle reader; a short read yields 500 with no body | `short_reads_are_never_success` | **FIXED (unit tested)** |

Memory and concurrency: the 16 MiB cap is per request, never described as a
global limit. With K concurrent responses memory is about K x 16 MiB. Proposal
(not implemented, to avoid unjustified complexity): a global semaphore of 4
permits would cap the protocol at ~64 MiB; the frontend serializes previews,
so it is documented rather than built.

Final regression after the hardening: `cargo fmt --check` OK, `cargo check`
OK, `cargo test` **151 passed, 0 failed** (+16 ignored heavy tests),
`npm run typecheck` / `npm run build` OK, `npm test` 11 passed. Duplicate
detection, scanning, database, quarantine/restore/purge, exports and the
image/text previews are unaffected.
