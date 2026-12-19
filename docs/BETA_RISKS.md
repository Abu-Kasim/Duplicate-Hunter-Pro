# Beta Known Risks

Status after the Phase 3G audit, Phase 3H/3I hardening and the Phase F closure
(2026-12-19). Nothing here was closed by passing tests alone.

Status vocabulary: **MITIGATED** (a concrete control exists), **ACCEPTED**
(residual risk accepted for Beta, documented), **DEFERRED** (owner decision or
missing environment; not reopened), **OUT_OF_SCOPE** (not part of this product).

| # | Risk | Severity | Status | Justification / evidence |
| --- | --- | --- | --- | --- |
| 1 | Insufficient disk space or write failure during a transfer | Medium | **ACCEPTED** | The code keeps the source and removes only the incomplete artifact. A full disk cannot be simulated reliably in the test environment, so the residual risk is accepted for Beta with the mitigation in place. |
| 2 | Real power loss | Medium | **DEFERRED** | Owner decision. Recovery is proven by simulation (forced close + database reopen), never by an actual power cut. Not reopened. |
| 3 | Concurrent application instances | Medium | **ACCEPTED** | Single-instance use is the documented assumption for Beta. Crash recovery could reconcile a running scan of a second instance; no second-instance guard exists yet. |
| 4 | Source change during a cross-volume copy | Medium | **ACCEPTED** | A guard exists (source snapshot + expected hash before removing the source). A forced mid-copy change is not injected in a test; residual risk accepted for Beta. |
| 5 | No secure erase | Low (by design) | **DEFERRED** | Owner decision. Normal Windows deletion on SSD cannot guarantee physical erasure; the UI and docs say so. Not reopened. |
| 6 | TOCTOU at the initial path resolution | Low | **MITIGATED** | After `CreateFileW` the operation uses only the handle; the open itself is inherent. |
| 7 | HDD performance | Low | **DEFERRED** | No HDD is available in this environment; only SSD measurements exist. Measurement deferred. |
| 8 | Very large scans are slow | Medium | **ACCEPTED** | 100k files measured at ~32 files/s for one pathological dataset; correctness is unaffected. Performance work continues after Beta. |
| 9 | Unsigned installer | Low | **DEFERRED** | Owner decision: the installer is not signed. SmartScreen warnings; the SHA-256 is published in the release notes. Not reopened. |
| 10 | Arabic/English visual layout | Low | **DEFERRED** | Automated UI inspection is not reliable here; RTL mechanics and both dictionaries are code-verified. The visual review needs the owner's GUI session (see `docs/PHASE_F_MANUAL_ACCEPTANCE_GUIDE.md`). |
| 11 | Single-volume testing for some ACL/locking cases | Low | **ACCEPTED** | Cross-volume transfers were tested on C: and D:. Remaining ACL/locking edge cases are accepted for Beta. |
| 12 | Distribution channel not decided | Low | **DEFERRED** | Owner decision. No publishing happens in Phase F. Not reopened. |
| 13 | Office document preview | - | **DEFERRED** | Owner decision: Office preview is excluded from the current product scope (`DOC/DOCX/XLS/XLSX/PPT/PPTX`). Not reopened. |

## Summary

| Status | Count | Items |
| --- | --- | --- |
| MITIGATED | 1 | 6 |
| ACCEPTED | 5 | 1, 3, 4, 8, 11 |
| DEFERRED | 7 | 2, 5, 7, 9, 10, 12, 13 |
| OUT_OF_SCOPE | 0 | - |
| **Total** | **13** | |

Owner decisions recorded as DEFERRED and not to be reopened: installer signing
(9), distribution channel (12), Office preview (13), Secure Erase on SSD (5),
real power-loss test (2).

Policy: these are declared constraints, not blockers for Beta. They must remain
visible in release notes and must be revisited before any claim of
production-grade security.
