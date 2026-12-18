# Changelog

All notable changes to Duplicate Hunter Pro are documented here.
Format: [Keep a Changelog](https://keepachangelog.com/), versioning: SemVer.

## [0.1.0] - 2026-12-18

First Beta release candidate.

### Added
- Recursive folder/drive scanning with exclusions, subfolder option, multiple
  roots, Unicode and long Windows paths.
- Streaming BLAKE3 hashing with file stability verification; files that change
  while hashing are rejected and never grouped.
- Exact duplicate detection grouped in SQLite, hardlink-aware.
- Persistent scan history, crash recovery and an audit log
  (`operations`, `quarantine_items`).
- Results browser with filters, ordering, duplicate/recoverable summaries and
  paged group expansion.
- Safe quarantine (verified moves, no overwrite), restore and confirmed
  permanent deletion of quarantined copies only.
- CSV, JSON and HTML report exports.
- File previews for JPEG, PNG, WebP, BMP and text files with hard limits.
- English and Arabic interface with RTL support.
- NSIS Windows installer (per-user, no administrator rights required).

### Security
- Handle-based file operations: files are verified and moved/deleted through
  one open handle, closing path-swap (TOCTOU) races.
- Cross-volume transfers copy, verify the copy on disk, and only then remove
  the source.
- Quarantine and purge paths are confined to the quarantine folder (real path
  checked from the open handle).
- No network access: everything runs locally.

### Known limitations
- The visual review of the Arabic/English UI on the real WebView2 window is
  pending.
- A real power cut is not tested (recovery is verified by simulation).
- One application instance at a time.
- The installer is unsigned; normal deletion does not guarantee physical
  erasure on SSDs.
