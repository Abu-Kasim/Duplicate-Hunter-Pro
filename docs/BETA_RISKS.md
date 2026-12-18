# Beta Known Risks

Status of the open risks after the Phase 3G audit and Phase 3H/3I hardening.
Nothing here was closed by passing tests alone.

| # | Risk | Severity | Status | Evidence / notes |
| --- | --- | --- | --- | --- |
| 1 | Insufficient disk space or write failure during a transfer | Medium | **Open** | The code removes only the incomplete artifact and keeps the source, but no test can reliably simulate a full disk. |
| 2 | Real power loss | Medium | **Open** | Recovery is proven by simulation (forced close + database reopen), never by an actual power cut. |
| 3 | Concurrent application instances | Medium | **Open** | Crash recovery assumes one running instance; two instances could reconcile each other's running scan. |
| 4 | Source change during a cross-volume copy | Medium | **Open** | The guard (source snapshot + expected hash) exists, but a mid-copy change is not force-injected in a test. |
| 5 | No secure erase | Low (by design) | **Open (by design)** | Normal Windows deletion on SSD cannot guarantee physical erasure; the UI and docs say so. |
| 6 | TOCTOU at the initial path resolution | Low | **Mitigated** | After `CreateFileW` the operation uses only the handle; the open itself is inherent. |
| 7 | HDD performance | Low | **Open** | Only SSD measurements exist. |
| 8 | Very large scans are slow | Medium | **Open** | 100k files measured at ~32 files/s for one pathological dataset; correctness is unaffected. |
| 9 | Unsigned installer | Low | **Open** | SmartScreen warnings; checksum published in the release notes. |
| 10 | Arabic/English visual layout | Low | **Pending human review** | Automated UI inspection is not reliable in this environment; RTL mechanics and both dictionaries are code-verified. |
| 11 | Single-volume testing for some ACL/locking cases | Low | **Open** | Cross-volume transfers were tested on C: and D:. |

Policy: these are declared constraints, not blockers for Beta. They must be
addressed (or explicitly accepted) before any claim of production-grade
security.
