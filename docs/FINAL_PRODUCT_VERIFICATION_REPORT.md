# Final Product Verification Report

Date: 2026-12-18 · Version 0.1.0 (Beta) · Windows 11 x64

Legend used strictly: **Implemented** · **Unit Tested** · **Integration
Tested** · **GUI Verified** · **Release Verified**. Nothing is called
verified without evidence.

## A. Duplicate detection end-to-end

| Level | Status |
| --- | --- |
| Implemented | Yes |
| Unit Tested | Yes |
| Integration Tested | Yes (`tests/workflow_tests.rs`, `tests/duplicate_detection_tests.rs`) |
| GUI Verified | **No** |

Evidence:

- `tests/duplicate_detection_tests.rs`: nine fixture categories; groups are
  verified independently of BLAKE3 by comparing file bytes (no false
  positives, no missed duplicates, unique files never grouped, results after
  reopening the database).
- `tests/workflow_tests.rs`: scan start → persistence (`completed`, counters)
  → filtered/ordered retrieval → batched members → 100-member UI cap → page 3
  → group expansion → byte equality → reopen.
- The reported "duplicates not detected" was **not reproduced** in any
  backend scenario. It remains **OPEN** pending GUI observation or the
  owner's reproduction steps.
- GUI interaction (select folder, click Start Scan, watch progress, open
  results) could not be performed: WebView automation is not reliable in this
  environment. The frontend data mapping is type-checked but was not observed
  rendering real data.

## B. Visual preview inside Tauri

| Level | Status |
| --- | --- |
| Implemented | Yes |
| Unit Tested | Yes (7 tests) |
| Integration Tested | Partially (command logic tested; the Tauri wrapper needs a running app) |
| GUI Verified | **No** |

- Supported: JPEG, PNG, WebP, BMP (by content), and whitelisted text files.
- Distinct states: unsupported, missing, access denied, too large, corrupted.
- Unicode/Arabic names tested; locked file tested (AccessDenied).
- Only a database `file_id` can be previewed; hard byte/dimension/allocation
  limits apply; handles are closed after each call.
- The preview was not opened inside the real Tauri window; no screenshot of
  the preview is claimed.

## C. Git integrity and clean-checkout build

- Repository local, branch `main`, 155 tracked files, no remote, clean tree.
- No secrets, databases, user scan data or build outputs tracked.
- A full clone in a temporary directory built and tested successfully:
  `npm install` (0 vulnerabilities), `npm run build`, `npm test` (10 passed),
  `cargo test` (**137 passed, 0 failed**) - see
  `docs/GIT_REPOSITORY_VALIDATION.md`.

## D. Files actually cleaned up

None were removed. Each candidate was verified first: the Rust compiler
reports no dead code, every npm/cargo dependency is referenced, `public/` is
empty (nothing to remove), and `src-tauri/src/scheduler/` is an intentionally
documented empty module. Cosmetic rewrites were avoided to prevent
regressions. Retained items are documented in
`docs/PRODUCT_STABILIZATION_AUDIT.md`.

## E. Preview memory and performance (measured)

```
large image: 5,739,255 B PNG -> preview in 32.35 ms
             base64 7,652,340 B (+33.3%)
             working set 14.9 -> 22.4 MiB
```

- Base64 overhead is +33% and transient; at the 20 MiB cap the worst case is
  bounded by the configured limits.
- No measurement justifies moving to an asset protocol, so the architecture
  stays as it is (documented decision).
- Worst-case memory is bounded by the limits (20 MiB file, 8192 px,
  128 MiB decode allocation).

## F. Regression results

| Command | Result |
| --- | --- |
| `cargo fmt --check` | OK |
| `cargo check` | OK, no warnings |
| `cargo test` | **137 passed, 0 failed** + 13 ignored heavy tests |
| `cargo build --release` | OK |
| `cargo audit` | 0 vulnerabilities |
| `npm run typecheck` | OK |
| `npm run build` | OK |
| `npm test` | 10 passed |
| `npm audit` | 0 vulnerabilities |

Toolchain: rustc 1.100.1, Node 26.15.1, npm 11.21.3.

## G. Remaining limitations

- GUI verification of detection, preview and the Arabic/English layout on
  the real WebView2 window is pending (no reliable automation in this
  environment; a human must look).
- The duplicate-detection complaint remains open until reproduced or
  observed working in the GUI.
- Real power loss, HDD performance, insufficient disk space and concurrent
  instances remain documented risks (`docs/BETA_RISKS.md`).
- The installer is unsigned.

## H. Items waiting for the owner

1. Observe the desktop app: scan a folder with duplicates, open Results,
   expand a group, preview an image; confirm or send reproduction steps.
2. Confirm the official icon: the project logo set in `src-tauri/icons` is
   already embedded in the executable and installer (visually verified), but
   the directive still lists the icon as blocked - formal approval or a new
   asset is required before calling it final.
3. Signing decision and distribution channel.
4. Clean-machine installation test.
