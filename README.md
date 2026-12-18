# Duplicate Hunter Pro

Local-first Windows desktop application for detecting and safely managing
duplicate files. Built with **Tauri 2 · Rust · React · TypeScript · SQLite ·
BLAKE3 · Tailwind CSS**.

Nothing is uploaded anywhere: scanning, hashing and storage happen on your
machine.

> **Status: Phase 0 (foundation).** The application shell, module structure,
> i18n and documentation exist. The scanner engine, database layer and file
> management are not implemented yet. No placeholder ever shows simulated
> results.

## Prerequisites (Windows 11)

| Tool | Purpose | Check |
| ---- | ------- | ----- |
| Rust (stable ≥ 1.85) via [rustup](https://rustup.rs) | Backend | `rustc --version` |
| MSVC Build Tools + Windows SDK | Rust linker on Windows | `link.exe` available after install |
| Node.js 20+ and npm | Frontend | `node --version` |
| WebView2 runtime | Tauri window (preinstalled on Windows 11) | — |
| Git | Version control | `git --version` |

## Getting started

```bash
npm install        # frontend dependencies
npm run tauri dev  # run the desktop app (requires Rust + MSVC)
```

Frontend-only preview (no backend):

```bash
npm run dev
```

## Scripts

| Script | Description |
| ------ | ----------- |
| `npm run dev` | Vite dev server on port 1420 |
| `npm run build` | TypeScript check + production frontend build |
| `npm run typecheck` | `tsc --noEmit` |
| `npm run tauri` | Tauri CLI (`tauri dev`, `tauri build`, …) |

## Project structure

```
src/                 React + TypeScript frontend
  app/               Root composition and window shell
  components/        Reusable UI components
  pages/             One component per main page
  services/          Typed Tauri IPC wrappers
  hooks/             Stateful React helpers
  store/             Cross-page client state
  types/             TypeScript mirrors of Rust models
  i18n/              English/Arabic dictionaries, RTL support
  utils/             Pure helpers
src-tauri/           Rust backend (Tauri 2)
  src/
    commands/        Tauri command bridge
    models/          Domain models (serde, camelCase)
    scanner/         Filesystem discovery       (Phase 2)
    engine/          Hashing and detection      (Phase 2)
    database/        SQLite persistence         (Phase 2)
    file_manager/    Quarantine and restore     (Phase 4)
    scheduler/       Tasks and cancellation     (Phase 2)
docs/                Engineering documentation
```

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Security model](docs/SECURITY.md)
- [Database design](docs/DATABASE.md)
- [Algorithms](docs/ALGORITHMS.md)
- [Roadmap](docs/ROADMAP.md)
- Project planning material: `Duplicate Hunter Pro 1.md`,
  `MASTER PROMPT - Duplicate Hunter Pro.md`

## Engineering principles

1. Accuracy before anything else: a duplicate is proven, not guessed.
2. Safety: no deletion without verification, confirmation and a way back.
3. Speed and low resource usage, measured by real benchmarks.
4. No fake data, no simulated success, ever.
