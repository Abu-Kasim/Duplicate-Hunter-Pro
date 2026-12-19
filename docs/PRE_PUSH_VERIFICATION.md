# Pre-Push Verification - Duplicate Hunter Pro

Date: 2026-12-19
Target repository: `github.com/Abu-Kasim/Duplicate-Hunter-Pro`
Nothing was pushed. No remote was added.

## 1. filter-branch remnants

- `git for-each-ref refs/original/` before: empty (the refs were already removed after the scrub).
- `git reflog expire --expire=now --all` and `git gc --prune=now --aggressive`: executed.
- The empty `.git/refs/original` directory was removed.
- `git for-each-ref refs/original/` after: **empty**; directory no longer exists.
- `git log --all -p -S "<local user path>"`: **0 commits** (the second scoped scrub removed the last occurrence; see section 8). The current tree is clean (`git grep` = 0).

## 2. Tags

```
$ git tag -l
pre-consolidation-audit
pre-consolidation-feature
pre-consolidation-fix
pre-consolidation-main

$ git show-ref --tags
9b21b37... refs/tags/pre-consolidation-audit
1a4ba43... refs/tags/pre-consolidation-feature
572f436... refs/tags/pre-consolidation-fix
41c485a... refs/tags/pre-consolidation-main
```

All four tags point to rewritten commits and all are reachable from `main`
(the new history). No tag points to a pre-scrub commit.
`v0.1.0` does not exist as a tag yet - the owner should create it on the release
commit when publishing (nothing was created here).

## 3. Tree and remotes

```
$ git status --short
(clean; 001/ and *.rar are ignored)

$ git log -1 --oneline
f97f69d Pre-publication: scrub local paths from history, ...

$ git log --oneline -5 main
f97f69d, ec6dbe7, f2f7028, 3620295, 4f32868

$ git remote -v
(no remotes)
```

`main` and `feature/multiformat-preview` were both at `f97f69d` before the
documentation commit that followed (fast-forward merge, no conflicts).

## 4. Documentation fingerprints

`E4F702A9...` (current installer) is present in:

| File | Occurrences |
| --- | --- |
| README.md | 1 |
| RELEASE_NOTES.md | 2 |
| docs/ROADMAP.md | 1 |
| docs/PHASE_F_ACCEPTANCE_REPORT.md | 1 (plus a top note pointing to it) |
| docs/PHASE_F_MANUAL_ACCEPTANCE_GUIDE.md | 2 |
| scripts/phase_f/OWNER_CHECKLIST.md | 1 |

Older hashes (`914B3FF7`, `37C05182`, `A0D76EAD`, `F4B98709`) remain only in the
cumulative acceptance report (dated addenda) and one "Supersedes" line in the
roadmap identity section - both explicitly marked as historical/superseded.

## 5. Screenshots and license

- All six files in `docs/assets/` are byte-identical to the captures from the
  current build: `scan-files.png`, `duplicate-results.png`, `preview-image.png`,
  `preview-pdf.png`, `quarantine.png`, `settings.png`.
- `settings.png` shows the About the Developer block and "Version: 0.1.0"; every
  screenshot shows the official icon in the sidebar.
- `LICENSE` exists (MIT, 2026, Abu Kasim); `package.json` has `"license": "MIT"`;
  `src-tauri/Cargo.toml` has `license = "MIT"`; the README has a License section.

## 6. Developer block

`src/i18n/ar.ts` contains the block literally:

```
👨‍💻 المطور والتواصل
تطوير: Abu Kasim
جيت هاب: github.com/Abu-Kasim
قناة التليجرام: t.me/programs_edditing
المدونة الرسمية: filefreesy.blogspot.com
كافة الروابط: linktr.ee/abukasim
للتواصل المباشر: @Abu_Kasim
```

The five links are buttons that call `openUrl` from `@tauri-apps/plugin-opener`
(opened in the default browser, never in-app). Test: `src/pages/SettingsPage.test.tsx`.

## 7. Public account name preserved

```
$ git grep -n "github.com/Abu-Kasim" -- .
README.md, docs/PHASE_F_ACCEPTANCE_REPORT.md, src/i18n/ar.ts, src/i18n/en.ts,
src/pages/SettingsPage.test.tsx, src/pages/SettingsPage.tsx

$ git grep -n "@Abu_Kasim" -- .
README.md, docs/PHASE_F_ACCEPTANCE_REPORT.md, src/i18n/ar.ts, src/i18n/en.ts,
src/pages/SettingsPage.test.tsx
```

## 8. Second scoped scrub - local path fully removed

The first scrub left one historical occurrence: the rewritten commit `f97f69d`
(ex-`bfc562f`) contained the local user path once, in Addendum 6 of the
acceptance report (the backup bundle location).

A second, owner-authorized scoped scrub was executed afterwards:

- Scope: only the two tip commits (`bfc562f^..main`); older commits and the four
  tags were not touched.
- Replacement: the local path forms were replaced with `<USERPROFILE>`.
- A new backup bundle was created **outside the repository** before the rewrite
  (kept alongside the first one; neither is written into any tracked file).
- Result: `git log --all -p -S "<local user path>"` = **0** for both forms;
  `refs/original` is empty; tags unchanged.
- New hashes: `bfc562f` -> `f97f69d`, `d5a9f59` -> `7001f2d`.
- The installer `E4F702A9...C6EA` (3,332,107 bytes) did not change: the rewrite
  touched documentation only, never the binary.

## 9. Owner checklist before pushing

1. Confirm the GitHub repository `Abu-Kasim/Duplicate-Hunter-Pro` exists (it was
   created by the owner).
2. Add the remote:
   `git remote add origin https://github.com/Abu-Kasim/Duplicate-Hunter-Pro.git`
3. Push `main` and the tags (the feature branch is optional):
   `git push -u origin main` then `git push origin --tags`
4. Create `v0.1.0` on the release commit if desired:
   `git tag v0.1.0 && git push origin v0.1.0`
5. Create a GitHub Release for `v0.1.0`, attach
   `Duplicate Hunter Pro_0.1.0_x64-setup.exe` (NOT committed to git), paste
   `RELEASE_NOTES.md`, and include:
   - SHA-256 `E4F702A958230444B234FA84CB06493DADCEFDEA3371D6DBF47E9ECF15F5C6EA`
   - verification: `Get-FileHash "Duplicate Hunter Pro_0.1.0_x64-setup.exe" -Algorithm SHA256`
6. Keep the backup bundle (in Documents, outside the repository) until the push
   and the first install from the Release succeed, then delete it.

## 10. Other notes

- `C:\DHP-Test-Data\images\sample.png` is still in quarantine from the GUI test
  (one file, restorable with one click from the Quarantine page). No data loss.
- No remote, release, tag or push was created by this verification.

---

## 11. Final sign-off

Date: 2026-12-19

- Verified pre-sign-off HEAD: `505bee3` (branch `main`, clean tree).
- Tag: `v0.1.0` (annotated, message "Duplicate Hunter Pro 0.1.0 (installer E4F702A9)"), created on the release commit that contains this section.
- Task-1 verification result: clean tree; no remotes; the four pre-consolidation tags unchanged; `refs/original` empty; local-path searches (both slash forms) = 0; public links preserved (10 + 7); installer `E4F702A958230444B234FA84CB06493DADCEFDEA3371D6DBF47E9ECF15F5C6EA`, 3,332,107 bytes.
- The references to `bfc562f` / `d5a9f59` in this file are a historical record only (they were rewritten to `f97f69d` / `7001f2d`); they are not current hashes.
- Local-only and ignored: `001/`, `*.rar`, `src-tauri/target/`, `node_modules/`, `dist/`, local databases and the quarantine folder.
- Manual steps for the owner: create the empty GitHub repository, add the remote, push `main` + tags + the feature branch, create the `v0.1.0` release with `docs/GITHUB_RELEASE_BODY.md`, attach the installer, then verify the published repository in a private window.
