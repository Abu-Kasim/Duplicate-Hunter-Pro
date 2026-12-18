# Git Repository Validation

Date: 2026-12-18 · Repository: local, branch `main`, no remote

## 1. Repository state

| Item | Value |
| --- | --- |
| Initialized | Yes (created during product stabilization) |
| Branch | `main` |
| Remotes | none (none authorized) |
| Working tree | clean |
| Tracked files | 155 |

Commit history (never rewritten):

```
c08648a Integrate official icon into NSIS installer and record verified release build
3ef15e3 Document product stabilization progress: previews, detection workflow evidence, git baseline
dd4e089 Baseline: Duplicate Hunter Pro 0.1.0 Beta (stabilization work: previews, exports, large-result performance)
```

## 2. Tracked content review

- Source: `src/` (React/TypeScript), `src-tauri/src` (Rust), migrations,
  capabilities, config, icon assets, tests, documentation and the original
  planning documents.
- No database, no user scan data, no build output and no credential file is
  tracked (`git ls-files` checked for `*.sqlite3`, `*.db`, `*.env`, `*.pem`,
  `*.key`, `dist/`, `node_modules/`, `src-tauri/target/`: none).
- A secret-pattern search over tracked text files only matched test fixture
  names (e.g. `outside-secret.bin`) and documentation wording.

## 3. Excluded files (`.gitignore`)

`dist/`, `src-tauri/target/`, `node_modules/`, `src-tauri/gen/`, `*.log`,
SQLite databases and side files, `*.tmp`/`*.incomplete`, `.env*` and other
credential patterns, editor/OS files. Verified with `git status --ignored`.

## 4. Build from a clean checkout

A full clone was created in a temporary directory and built there:

```
git clone "C:\DHP-Test-Data\Documents\Duplicate Hunter" %TEMP%\clean-clone
npm install      -> 0 vulnerabilities
npm run build    -> succeeded
npm test         -> 10 passed
cargo test       -> 137 passed, 0 failed (13 ignored heavy benchmarks)
```

The repository is self-contained: no absolute path, no file outside the
repository is required to build (icons, migrations, capabilities and both
lock files are committed).

## 5. Toolchain used

| Tool | Version |
| --- | --- |
| rustc / cargo | 1.100.1 |
| Node.js | 26.15.1 |
| npm | 11.21.3 |

Network access is needed only to fetch npm and crates.io dependencies
(standard); both lock files pin the resolved versions.

## 6. Notes

- Local Git identity is `Duplicate Hunter Pro <dev@duplicatehunter.local>`
  (set locally because no global identity existed). The owner can change it.
- The repository is not published anywhere.
