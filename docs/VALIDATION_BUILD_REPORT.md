# Validation Build Report

Date: 2026-12-18 · Purpose: owner-assisted GUI acceptance build

## Source verification

| Item | Value |
| --- | --- |
| Branch | `main` |
| HEAD (actual) | `de21f225d9c61d48a367778e972d3372897196af` |
| Working tree | clean (0 changes) |
| Icon configuration | `bundle.windows.nsis.installerIcon = icons/icon.ico`; `icons/icon.ico` in the bundle icon list |
| Preview functionality | included (`preview` module + `get_file_preview` command registered) |

Note: the request stated HEAD `9be6576`; the actual HEAD is `de21f22`
(one documentation commit later). The build uses the actual HEAD.

## Build record

| Item | Value |
| --- | --- |
| Source commit | `de21f225d9c61d48a367778e972d3372897196af` |
| Command | `npm run tauri build -- --bundles nsis` |
| Installer | `Duplicate Hunter Pro_0.1.0_x64-setup.exe` |
| Size | 2,803,031 bytes |
| SHA-256 | `928B0EBC6A8F189DA19737F1275E76C7A777AB3F0B1BFAC2D67168266A3AFA5D` |
| Signed | No (as instructed) |
| Uploaded/published | No |
| Build result | Success (NSIS bundle produced) |

Installer location: `src-tauri\target\release\bundle\nsis\`.

## Automated regression (actual results)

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

## Status classification

| Item | State |
| --- | --- |
| Validation installer reproducible from the commit | PASS |
| Automated regression | PASS |
| Desktop GUI acceptance | **NOT VERIFIED** - the owner performs it |
| Production release | Not claimed |

The installer is a validation artifact. Nothing was published or uploaded
and no production-ready claim is made. The owner runs the checklist in
`docs/OWNER_GUI_VALIDATION_GUIDE.md` and reports the observations; any defect
found will be investigated from its reproduction steps before any change.
