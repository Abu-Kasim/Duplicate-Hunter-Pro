# Beta Release Checklist

Release: **Duplicate Hunter Pro 0.1.0 (Beta)**
Date: 2026-12-18 · Platform: Windows 11 x64

## Identity

- [x] Version `0.1.0` in `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`
- [x] Product name `Duplicate Hunter Pro` everywhere
- [x] Bundle identifier `com.duplicatehunter.pro` (also the data folder name)

## Build

- [x] `npm run build` (frontend) succeeds
- [x] `cargo build --release` succeeds with no warnings
- [x] NSIS installer built: `src-tauri/target/release/bundle/nsis/Duplicate Hunter Pro_0.1.0_x64-setup.exe`
- [x] SHA-256 recorded in `RELEASE_NOTES.md`

## Verification on Windows

- [x] Install without administrator rights (per-user)
- [x] Application launches after installation
- [x] Upgrade from 0.1.0 to a 0.1.1 build installs over (single entry)
- [x] Existing database opens with the installed build
- [x] Forced close and restart; interrupted sessions recovered on startup
- [x] Uninstall removes the program and its registry entry
- [x] Uninstall keeps user data (`%APPDATA%\com.duplicatehunter.pro`)
- [x] Database backup (`VACUUM INTO`) and restore verified by an automated test
- [x] Cross-volume transfers verified on two real volumes (C: NTFS, D: exFAT)
- [ ] **Visual review of the Arabic and English UI on a real device** (pending human)

## Quality gates

- [x] `cargo fmt --check`, `cargo check`, `cargo test` (118 passing)
- [x] `npm run typecheck`, `npm run build`, `npm test` (10 passing)
- [x] `cargo audit`: 0 vulnerabilities · `npm audit`: 0

## Documentation

- [x] Release notes (EN/AR) with checksum and warnings
- [x] User guide (English: `docs/USER_GUIDE.md`, Arabic: `docs/USER_GUIDE.ar.md`)
- [x] Known risks: `docs/BETA_RISKS.md`
- [x] Unsigned installer explained
- [x] Permanent deletion / no secure erase explained

## Pending before public distribution

- [ ] Human visual review (Arabic RTL and English) on a Windows device
- [ ] Code signing decision (SmartScreen warnings otherwise)
- [ ] Distribution channel decision
