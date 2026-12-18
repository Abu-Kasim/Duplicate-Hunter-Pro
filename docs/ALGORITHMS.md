# Algorithms — Duplicate Hunter Pro

## 1. Exact duplicate detection pipeline

Files are filtered progressively, cheapest test first. A file only reaches a
more expensive stage if an earlier stage put it in a candidate group.

```
walk roots → metadata → group by size → full BLAKE3 hash → stability verify → duplicate groups
```

> Current implementation (Phase 2B): size grouping, full BLAKE3 hashing and
> stability verification are implemented. A partial-hash prefilter is a
> planned optimization (Phase 6), never a proof.

### Stage 0 — Discovery
- Recursive walk of selected roots; excluded paths skipped.
- Symlinks/junctions are not followed by default (cycle and escape protection).
- Permission errors are recorded per file and the walk continues.
- Hidden files are included; empty files (size 0) are skipped as duplicates.

### Stage 1 — Metadata
Collect path, name, extension, size, modified time. Group candidates by exact
file size: different sizes can never have identical content.

### Stage 2 — Partial hash (prefilter only)
For files above a threshold (e.g. 64 KiB), hash a bounded sample: the **first
chunk, the last chunk, and a middle chunk** (e.g. 3 × 4 KiB) with BLAKE3.
Sampling only the head would keep many false candidates alive (files sharing a
header). This stage is a filter, never proof.

### Stage 3 — Full hash
BLAKE3 over the whole file, streamed with a fixed buffer (e.g. 1 MiB) so memory
stays constant regardless of file size. BLAKE3 is fast (SIMD) and produces a
256-bit digest; the digest is stored as a 32-byte BLOB.

### Stage 4 — Verification
Before a file may be quarantined, the backend re-checks size and modified time
and performs a byte-for-byte comparison against the retained copy. Hash equality
alone is not the final gate for destructive actions.

### Stable-file guard
If a file's size or modified time changes between metadata collection and
hashing, its hash is discarded (the file is likely being written). It is
reported, not silently trusted.

### Hardlinks and file identity
Two paths may point to the same physical file (NTFS hardlinks). The scanner
records the file identity (volume serial + file index) so the UI can show them
as "same file, multiple names" instead of counting them as recoverable
duplicates. Deleting one hardlink frees no space.

## 2. Caching

- Hash reuse is controlled by `ApplicationSettings.hash_reuse_policy`:
  - `conservative` (default): every candidate is rehashed. Metadata equality
    is never treated as proof.
  - `fast`: a stored hash is reused only when **size, modification time and
    file identity** all match a previously hashed row. Renames reuse by
    identity; hardlink aliases are collapsed before hashing, so they never
    reuse a hash as a duplicate.
- Documented limitations of `fast`:
  - File timestamps are persisted with one-second resolution, so an edit
    within the same second as a previous scan is not detected.
  - An edit that deliberately preserves size, mtime and identity is not
    detected. Metadata equality is not cryptographic proof.
  - Files without an identity are never reused.
- Cache entries are invalidated implicitly: any metadata mismatch means the
  file is rehashed. Old rows are kept as scan history.

## 3. Crash recovery

At startup, sessions left in `pending`, `running` or `paused` by a previous
process are marked `failed` with `completed_at` set and one
`scan_interrupted` row in `scan_errors`. Files, hashes and duplicate groups
already committed are preserved, and the interrupted scan is never restarted
automatically. The operation is idempotent. Policy assumes a single running
application instance; concurrent instances are not supported.

## 4. Memory bounds

- Metadata buffer: bounded by `batch_size` rows **and** `batch_byte_limit`
  (default 64 MiB), whichever is reached first.
- Hashing buffer: `hash_buffer_size` (default 1 MiB, hard cap 64 MiB).
- Pending-file paging uses an id cursor; hardlink collapsing and duplicate
  grouping happen inside SQLite, so no per-size-group maps grow with the
  file count.
- One hash buffer and one update batch per scan; the measured process working
  set stayed around 8–10 MiB on all benchmark scenarios.

## 3. Image similarity (Phase 5)

- Decode with `image-rs`, apply EXIF orientation, convert to grayscale, resize
  to a fixed grid (8×8 for aHash/dHash, 32×32 + DCT for pHash).
- Hashes: aHash (average), dHash (gradient), pHash (DCT low frequencies).
- Comparison: Hamming distance on 64-bit hashes. Thresholds are configurable;
  defaults must be validated against a real sample set, not guessed.
- Large collections: exact pairwise comparison is O(n²). Candidates are
  narrowed with a BK-tree or LSH index over the hash space.
- **Similarity is advisory.** Two visually similar images are never presented
  as identical files or offered for automatic deletion.

## 4. Video analysis (Phase 5)

- Metadata via FFmpeg/ffprobe: duration, resolution, codecs, frame rate, bitrate.
- Exact duplicates are already covered by the content-hash pipeline.
- Similar videos: only candidates matching duration ± tolerance and resolution
  are compared; N frames at fixed timestamps are extracted, hashed with pHash,
  and the sequences are compared. This is the most expensive feature and is
  gated behind an explicit user action.

## 5. Parallelism and I/O

- Hashing defaults to one worker (`hash_workers = 1`). A bounded pipeline is
  available (1–8 workers): one producer pages SQLite, workers open and hash
  files with private buffers, and exactly one thread writes results to SQLite.
  Both queues are bounded (`workers × 4`), so backlog and memory are capped.
- Measured on warm caches (SSD, 256 B files): 20k files took 3.90 s with one
  worker, 2.84 s with 4 and 2.46 s with 8. The writer is busy 48–56% at 4–8
  workers, which limits further gains.
- Recommended policy: keep the default of 1; use 2–4 on SSDs for large scans;
  stay low on HDDs (random I/O). Each worker adds one hash buffer of memory.
- Cold-cache comparisons per worker count are not claimed: they would need a
  fresh dataset per run.
- Progress events are throttled (200 ms) to protect the UI.
- Cancellation is cooperative through an atomic token checked by the producer
  and every worker; queued jobs are discarded and the writer drains results.

## 6. Correctness rules

- No hash, partial hash or visual similarity may ever be presented as proof of
  identity on its own.
- All thresholds and performance numbers must be measured with a real
  benchmark before being documented as facts.

## 7. Benchmark methodology

- Reproducible benchmarks live in `src-tauri/tests/benchmarks.rs` and run in
  release mode: `cargo test --release --test benchmarks -- --ignored --nocapture`.
- Data is generated in temporary directories on the local NTFS SSD; every file
  is written for real (no sparse files as the only large-file input).
- Reported per scenario: wall time, files/s, hashing MiB/s, process working
  set before/after and CPU seconds. Working set and CPU include the test
  harness, not only the scanner.
- An HDD was not available on this machine; only SSD measurements exist.
- Debug-mode numbers are kept separate and never presented as release
  performance.
