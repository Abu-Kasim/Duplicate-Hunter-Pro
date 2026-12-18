# Architecture — Duplicate Hunter Pro

## 1. Overview

Duplicate Hunter Pro is a local-first Windows desktop application for detecting
and safely managing duplicate files. It is built as a **Tauri 2** application:

- **Backend:** Rust (`src-tauri/`) owns filesystem access, hashing, persistence
  and all file operations.
- **Frontend:** React + TypeScript (`src/`) owns presentation only. It talks to
  Rust exclusively through Tauri IPC commands and events.

There is no network access at runtime. Files and file metadata never leave the
machine.

```
┌─────────────────────────────────────────────┐
│ React + TypeScript UI (src/)                │
│  app · components · pages · hooks · store    │
│  services (IPC wrappers) · types · i18n      │
└──────────────────────┬──────────────────────┘
                       │ Tauri IPC (commands / events)
┌──────────────────────┴──────────────────────┐
│ Rust backend (src-tauri/src/)               │
│  commands (thin bridge)                     │
│  scanner · engine · database                │
│  file_manager · scheduler · models          │
└─────────────────────────────────────────────┘
```

## 2. Technology stack

| Layer            | Technology      | Notes                                            |
| ---------------- | --------------- | ------------------------------------------------ |
| Backend          | Rust (edition 2024) | Requires stable Rust 1.85+                     |
| Desktop shell    | Tauri 2         | Windows WebView2 runtime                          |
| Frontend         | React 19        | Function components and hooks                     |
| Language         | TypeScript      | `strict: true`                                    |
| Bundler          | Vite            | Fixed dev port 1420 for Tauri                      |
| Styling          | Tailwind CSS 4  | Via `@tailwindcss/vite`, tokens in `src/styles.css` |
| Database         | SQLite          | Planned via `rusqlite` (bundled), see DATABASE.md  |
| Hashing          | BLAKE3          | Planned, see ALGORITHMS.md                         |

## 3. Backend modules (`src-tauri/src`)

| Module          | Responsibility                                                       | Phase |
| --------------- | -------------------------------------------------------------------- | ----- |
| `commands/`     | Tauri command handlers; the only Rust↔frontend bridge. Thin by design. | 0–1 |
| `models/`       | Domain structs serialized to the frontend (camelCase via serde).      | 1 |
| `scanner/`      | Directory walking, metadata collection, exclusions, progress.        | 2A |
| `engine/`       | BLAKE3 hashing, stability verification; grouping in runner.          | 2B |
| `database/`     | SQLite connection, migrations, repositories.                         | 1 |
| `file_manager/` | Quarantine, restore, purge, verified transfers, operation log. Nothing destructive bypasses it. | 3B–3D |
| `scheduler/`    | Scan queueing, cancellation tokens, pause/resume.                    | 2 |

Rules:

- Commands stay thin; business logic lives in the owning module.
- The backend never depends on React or on frontend state.
- Every module is testable in isolation.

## 4. Frontend structure (`src/`)

| Path          | Responsibility                                                        |
| ------------- | --------------------------------------------------------------------- |
| `app/`        | Root composition (`App.tsx`) and window shell (`Shell.tsx`).           |
| `components/` | Reusable presentational components (Sidebar, Panel, Badge, …).         |
| `pages/`      | One component per main navigation page.                                |
| `hooks/`      | Stateful React helpers (e.g. `useAppInfo`).                            |
| `services/`   | Typed IPC wrappers; the only place that calls `invoke`.                |
| `store/`      | Cross-page client state (currently navigation).                        |
| `types/`      | TypeScript mirrors of the Rust models in `models/`.                    |
| `i18n/`       | Dictionaries (en, ar), provider, RTL/LTR handling.                     |
| `utils/`      | Pure helpers (formatting).                                             |

## 5. IPC conventions

- Commands are named `snake_case` (`get_app_info`) and called through
  `src/services/*`, never directly from components.
- Rust structs use `#[serde(rename_all = "camelCase")]`; the TypeScript mirror
  types must stay in sync with `src-tauri/src/models`.
- Long-running work will report progress through Tauri events rather than
  blocking command calls (Phase 2).
- Failures surface as rejected promises with a readable message; the UI never
  fabricates a success result.

## 6. Key decisions

1. **Tauri 2 + Rust instead of Electron** — smaller footprint, native file I/O
   performance, explicit capability model.
2. **No routing library in Phase 0** — pages are switched in memory through
   `store/navigation.tsx`; a router can be introduced when URLs matter.
3. **No state-management dependency** — React context is sufficient for the
   foundation; revisit when scan state grows.
4. **Custom lightweight i18n** instead of a library — two languages, typed
   dictionaries, and `<html dir>` switching are enough for now.
5. **Tailwind design tokens** in `src/styles.css` — a dark theme is the default;
   a light theme is planned.
6. **Strict separation of concerns** between `services/` (IPC) and components.
7. **One guarded SQLite connection** (SQLite has a single writer) with blocking
   work moved off the UI thread through `spawn_blocking`; no connection pool.
8. **Bounded parallel hashing**: workers never touch SQLite; the scan thread is
   the only writer. Queue capacity is `workers × 4`, so backlog and memory are
   capped by configuration rather than by dataset size.
9. **Verified transfers for quarantine**: same-volume moves use `rename`
   (atomic on NTFS, refuses to overwrite); cross-volume moves copy with
   `CREATE_NEW`, flush, re-read and verify BLAKE3 before the source is touched.
   Quarantine rows are written before the move so a crash can be reconciled at
   startup, and restore never overwrites an existing file. Purge deletes only
   verified quarantine copies inside the quarantine folder and makes no
   secure-erase claim.

## 7. Phase 0 scope

Phase 0 delivers: the Tauri project, module skeletons, frontend page shell with
navigation, English/Arabic i18n with RTL support, engineering docs, and a
verified frontend build. It contains **no scanning engine, no SQLite code and no
file operations**.
