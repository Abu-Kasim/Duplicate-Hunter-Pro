# Phase D Consolidation Execution Report

Date: 2026-12-18 · Executed according to `docs/BRANCH_CONSOLIDATION_PLAN.md`
No rebase, no reset, no force operation, no branch deleted, no history rewritten.

## 1. Git graph

Before (from the plan):

```
* 72697cd ... (fix/runtime-reliability)
...
| * 5434647 ... (audit/deep-project-audit)
| * 0f74bb4 ...
|/
* 5d9e110 ... (feature/multiformat-preview)
...
* 791bd3e ... (main)
```

After:

```
*   aadf51d Merge deep audit reports (no code changes)   <- consolidated tip
|\
| * 5434647 Independent validation of the deep audit
| * 0f74bb4 Deep project audit report
* | 7dd08d3 Branch consolidation plan
* | 72697cd Final Windows product acceptance
* | 7ba4dcf Independent post-repair verification of IV-01
* | 512babb Document IV-01 repair
* | 5797f37 Fix IV-01
* | d090c19 Independent runtime verification
* | 630e3f7 Runtime reliability
|/
* 5d9e110 Office preview excluded
```

## 2. Final consolidated tip

`aadf51daee7982395037b6153864e97eb65cfc2b` (merge commit), on
`feature/multiformat-preview`. This report is committed after it.

## 3. Commits that entered the consolidation

- Fast-forward from `5d9e110` to `7dd08d3`: `630e3f7`, `d090c19`, `5797f37`,
  `512babb`, `7ba4dcf`, `72697cd`, `7dd08d3`.
- Merge of `audit/deep-project-audit`: `0f74bb4`, `5434647` (reports only).

## 4. Files added/modified

- Code/tests/docs from `5d9e110..7dd08d3` (22 files in the runtime commit plus
  the reports; no file was overwritten by the second merge).
- The two audit reports: `docs/DEEP_PROJECT_AUDIT_REPORT.md`,
  `docs/DEEP_AUDIT_VALIDATION_REPORT.md` (457 insertions, 0 deletions).

## 5. Test results from the consolidated tip (exit codes)

| Command | Exit | Result |
| --- | --- | --- |
| `cargo fmt --check` | 0 | OK |
| `cargo check` | 0 | OK, no warnings |
| `cargo clippy --all-targets` | 0 | 0 warnings |
| `cargo test` | 0 | **155 passed, 0 failed** (+16 ignored heavy tests) |
| `cargo audit` | 0 | 0 vulnerabilities |
| `npm ci` | 0 | 0 vulnerabilities |
| `npm run typecheck` | 0 | OK |
| `npm run build` | 0 | OK |
| `npm test` | 0 | **25 passed** |
| `npm audit` | 0 | 0 vulnerabilities |

(`cargo build --release` was not required by the approval list; the release
binary was built earlier in this branch's history.)

## 6. Security verification (re-checked on the consolidated tip)

All twelve controls are present in the source: file identity verification,
symlink/real-path containment, fail-closed identity, HTTP Range validation,
HEAD handling, container signature verification, PDF signature verification,
resource limits, CSP media origin, handle-based file operations, short-read
refusal and quarantine containment.

This is a source-level check; it does not replace the GUI acceptance items,
which remain unverified.

## 7. Deviations from the original plan

- The plan referenced the fix tip `7ba4dcf`; the actual tip at execution was
  `7dd08d3` (two more documentation commits were added during the review
  phases). The merge used the actual tip.
- The optional fast-forward of `main` (plan step 4) was **not** performed, as
  instructed.

## 8. Branch state after execution

| Branch | Tip |
| --- | --- |
| `feature/multiformat-preview` | `aadf51d` + this report commit |
| `fix/runtime-reliability` | `7dd08d3` |
| `audit/deep-project-audit` | `5434647` |
| `main` | `791bd3e` (untouched) |

Backup tags created before the merge: `pre-consolidation-main` (`791bd3e`),
`pre-consolidation-feature` (`5d9e110`), `pre-consolidation-audit`
(`5434647`), `pre-consolidation-fix` (`7dd08d3`).

No installer was rebuilt, nothing was published, and `main` was not modified.
