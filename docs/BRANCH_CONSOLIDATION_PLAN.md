# Branch Consolidation Plan

Date: 2026-12-18 · Review/planning only - **no merge, rebase or cherry-pick was executed**

## 1. Git graph (from `git log --all --graph`)

```
* 72697cd Final Windows product acceptance (fix/runtime-reliability)
* 7ba4dcf Independent post-repair verification of IV-01
* 512babb Document IV-01 repair
* 5797f37 Fix IV-01: media preview payload built explicitly
* d090c19 Independent runtime verification
* 630e3f7 Runtime reliability: media cleanup, PDF teardown, stress tests, 0 clippy
| * 5434647 Independent validation of the deep audit (audit/deep-project-audit)
| * 0f74bb4 Deep project audit report
|/
* 5d9e110 Document owner decision: Office preview excluded (feature/multiformat-preview)
* 9163df2 Phase C: PDF preview
* 2e4f49b Phase B final hardening (S4/S5/S6/S2)
* ad1a7b3 Phase B acceptance review (S1 fixes)
* c73f6cf Phase B: secure dhpmedia streaming
* 223e73b Phase A: audit and matrix
* 791bd3e Owner GUI validation guide (main)
* de21f22 ... earlier history ...
```

## 2. Commit inventory

| Branch | Tip | Commits since the common base `5d9e110` |
| --- | --- | --- |
| `main` | `791bd3e` | none - it is an ancestor of everything (merge-base with the fix branch is `791bd3e`) |
| `feature/multiformat-preview` | `5d9e110` | none - it *is* the base |
| `audit/deep-project-audit` | `5434647` | `0f74bb4` (audit report), `5434647` (validation report) |
| `fix/runtime-reliability` | `72697cd` | `630e3f7` (runtime fixes), `d090c19` (verification), `5797f37` (IV-01), `512babb`, `7ba4dcf`, `72697cd` (docs) |

Facts verified with `git merge-base --is-ancestor`:

- `feature/multiformat-preview` is an **ancestor** of `fix/runtime-reliability`.
- `main` is an ancestor of both.
- `audit/deep-project-audit` diverges from `5d9e110` (it is not an ancestor of the fix branch).

## 3. File conflict matrix

Files changed since `5d9e110`:

- audit branch: `docs/DEEP_PROJECT_AUDIT_REPORT.md`,
  `docs/DEEP_AUDIT_VALIDATION_REPORT.md`
- fix branch: the runtime/preview/test/doc files listed in
  `docs/RUNTIME_RELIABILITY_REPORT.md` plus the IV-01 test file and reports.

**Intersection: empty.** No file was modified by more than one branch, so no
merge conflict is possible for `audit` or `fix` into
`feature/multiformat-preview`. The `fix` merge is additionally a pure
fast-forward.

No earlier fix can be lost: `fix/runtime-reliability` contains the complete
history of `feature/multiformat-preview`.

## 4. Integration compatibility

All branches share `5d9e110`; the fix branch only *adds* commits on top. The
files of MediaViewer, PdfViewer, PreviewDialog, PreviewContent, previewKind,
the media protocol, PDF streaming, `tauri.conf.json` and the CSP exist in
exactly one version at the consolidation tip - there are no competing
versions to reconcile. The IV-01 repair and the lifecycle fixes are already
on top of the Phase C preview code, so they apply to the correct version.

## 5. Security preservation matrix (checked on the consolidated tip)

| Control | Present | Location |
| --- | --- | --- |
| File identity verification | Yes | `preview/media.rs` |
| Symlink / real-path containment | Yes | `handle_ops.rs`, `purge.rs`, `quarantine.rs` |
| Fail-closed identity | Yes | `preview/media.rs` |
| HTTP Range validation | Yes | `preview/media.rs` (`parse_range`) |
| HEAD handling | Yes | `lib.rs` (`Method::HEAD`) |
| Container signature verification | Yes | `preview/media.rs`, `preview/mod.rs` |
| PDF signature verification | Yes | `preview/media.rs`, `preview/mod.rs` (`%PDF-`) |
| Resource limits (chunk/PDF/member) | Yes | `media.rs`, `database.rs`, `preview/mod.rs` |
| CSP media origin restriction | Yes | `tauri.conf.json` (`media-src`) |
| Handle-based file operations | Yes | `handle_ops.rs` (`SetFileInformationByHandle`) |
| Short-read refusal (no partial body) | Yes | `preview/media.rs` |
| Quarantine path containment | Yes | `purge.rs`, `quarantine.rs` |

## 6. Proposed merge order (for the owner to approve - not executed)

1. Check out `feature/multiformat-preview` (the product-code base).
2. `git merge --ff-only fix/runtime-reliability` - fast-forward, no conflicts.
3. `git merge audit/deep-project-audit` - brings the two reports; no file overlap.
4. Optional, after review: fast-forward `main` to the consolidated tip
   (`main` is an ancestor, so this is also a fast-forward).
5. Rebuild the Windows installer from the consolidated tip (the current
   installer `928B0EBC…` is 12+ commits behind and must not be reused).

Risk notes: the only real risk is procedural (merging the wrong direction or
an unexpected dirty tree), since the graph makes content conflicts
impossible today. Future work on separate branches could change that.

## 7. Regression checklist after the merge

- `cargo fmt --check`, `cargo check`, `cargo clippy --all-targets` (expect 0)
- `cargo test` (expect 155 passed + heavy tests ignored)
- `cargo build --release`, `cargo audit`
- `npm ci`, `npm run typecheck`, `npm run build`, `npm test` (expect 25), `npm audit`
- Media protocol tests, PDF tests, lifecycle/stress tests are part of `cargo test` / `npm test`
- Rebuild and re-verify the installer (hash, install, launch, uninstall)

## 8. Rollback strategy

Before merging, record the tips (e.g. tag `pre-consolidation` on `5d9e110`).
On a failed merge: `git merge --abort`. After a committed merge:
`git reset --hard <recorded-tip>` on the local branch (no remote exists, so
nothing is force-pushed). The audit reports are plain docs and can be dropped
without affecting code.
