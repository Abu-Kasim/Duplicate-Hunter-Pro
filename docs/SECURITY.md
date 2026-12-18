# Security Model — Duplicate Hunter Pro

## 1. Principles

1. **Local-first:** no network communication, no telemetry, no upload of files,
   file names or metadata.
2. **Least privilege:** the Tauri capability set allows only the core
   permissions the UI needs. No shell, fs, or opener plugin permissions.
3. **No unproven deletion:** a file is never deleted based on its name, size or
   a partial hash.
4. **Reversible by default:** removal happens through quarantine, with restore.
5. **Explicit failure:** errors are reported, never hidden or simulated.

## 2. Runtime isolation

- The application loads only bundled local assets (`frontendDist`).
- No remote content is loaded; there is no `<iframe>` or remote script.
- Content Security Policy (`src-tauri/tauri.conf.json`):

  ```
  default-src 'self';
  script-src 'self';
  style-src 'self' 'unsafe-inline';
  img-src 'self' data:;
  connect-src ipc: http://ipc.localhost
  ```

  `'unsafe-inline'` for styles is required by React/Tailwind style injection;
  scripts remain restricted to `'self'`.

- Tauri capabilities (`src-tauri/capabilities/default.json`) grant the main
  window only `core:default` plus `dialog:allow-open` (native folder picker).

## 3. Safe deletion model (Phase 4)

The only path to removing a file will be:

1. User selects files in a duplicate group.
2. The backend verifies at least one identical copy is retained.
3. The user sees the exact space to be freed and confirms.
4. Files are **moved** to quarantine (same-volume rename when possible) with the
   original path recorded.
5. The operation is written to the operation log.
6. Restore is available at any time.

Hard rules:

- Never delete system files or the last remaining copy.
- Never treat unreadable files as duplicates.
- Respect excluded directories.
- Do not follow symlinks/junctions destructively.
- Re-check the file (size, mtime, hash) immediately before moving it.

## 4. Path validation

Before any move or delete, the backend will canonicalize the path, verify it is
inside a scanned root, reject reparse-point traversal, and confirm the target
still matches the recorded identity.

## 5. Data protection

- The SQLite database lives in the application data directory and is written
  with parameterized statements inside transactions.
- Scan errors (e.g. permission denied) are recorded and reported, never
  silently skipped as "no duplicate".

## 6. Phase 0 status

Phase 0 contains **no destructive file operations** and no filesystem access
beyond what Tauri itself does at startup. `file_manager/` is an empty documented
module on purpose.

## 7. Reporting a vulnerability

Do not open a public issue for security problems. Contact the maintainers
privately with reproduction steps and affected versions.
