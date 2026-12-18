# Duplicate Hunter Pro — User Guide (English)

Version 0.1.0 Beta · Windows 11 x64

Duplicate Hunter Pro finds files that are byte-for-byte identical and lets you
review, quarantine and restore them safely. Everything runs locally: no file,
path or statistic leaves your computer.

## 1. Requirements

- Windows 11 (64-bit). The WebView2 runtime is preinstalled; older Windows
  versions need it installed.
- No administrator rights: the application installs for the current user.

## 2. Install and uninstall

Install: verify the SHA-256 of the installer (see the release notes), run
`Duplicate Hunter Pro_0.1.0_x64-setup.exe`, follow the wizard. The application
is installed in `%LOCALAPPDATA%\Duplicate Hunter Pro`.

Uninstall: Windows Settings → Apps → Duplicate Hunter Pro → Uninstall, or run
`%LOCALAPPDATA%\Duplicate Hunter Pro\uninstall.exe`.

Uninstalling **keeps your data** in `%APPDATA%\com.duplicatehunter.pro`
(database with history and audit log, plus the quarantine folder).

## 3. Your data and backup

| Data | Path |
| --- | --- |
| Database (scan history, audit log) | `%APPDATA%\com.duplicatehunter.pro\dhp.sqlite3` |
| Quarantined files | `%APPDATA%\com.duplicatehunter.pro\quarantine\` |

Backup (verified procedure): close the application, then copy the whole
`%APPDATA%\com.duplicatehunter.pro` folder somewhere safe.

Restore: close the application, replace the folder with your backup, and make
sure no `dhp.sqlite3-wal` / `dhp.sqlite3-shm` files from another moment remain
next to it. Start the application and check the Scan History page.

## 4. Scanning

1. Open **Scan Files**.
2. **Add Folder** or **Add Drive** to choose roots. Invalid, duplicate or
   overlapping paths are rejected with a reason; nothing is dropped silently.
3. Optionally add excluded folders and disable **Include subfolders**.
4. Press **Start Scan**.

Progress shows files discovered/saved/skipped, directories visited, hashed
files, reused hashes, duplicate groups, errors and bytes. Percentages are not
shown because the total file count is unknown up front. **Cancel Scan** stops
the scan cooperatively; everything already saved is kept.

Only files whose size matches another file are hashed; a hash match is verified
for file stability before it can join a duplicate group. Empty files are
handled like any other file.

## 5. Results

Open **Duplicate Results** and pick a scan session. Filter by minimum size,
minimum copies, or reorder by size / copies / recoverable space.

- Each group lists every copy with full path and size.
- Select the copy to **keep** (radio button), then **Quarantine other copies**.
- Recoverable space assumes one copy is kept; hardlinks are never counted.

## 6. Quarantine

**Quarantine** lists files that were moved aside. For each item:

- **Restore** moves it back to its original path. It never overwrites an
  existing file, and it verifies the content first.
- **Delete permanently** removes the quarantined copy after a confirmation
  dialog. This cannot be undone, and normal deletion does not guarantee
  physical erasure on SSDs.

## 7. History

**Scan History** lists every stored scan session with its status, date, files,
size and error count. **View results** opens that session's duplicate groups.

## 8. Settings

- **Language**: English / العربية (the layout switches between LTR and RTL).
- **Hash reuse policy**:
  - *Conservative* (default): every candidate is rehashed. Safest.
  - *Fast*: reuses a stored hash only when size, modification time and file
    identity all match. Faster, but an edit that preserves all three values
    is not detected.
- **Hashing workers** (1–8, default 1): more workers can overlap file access
  and speed up hashing, but increase disk activity and memory (each worker has
  its own buffer).

## 9. Safety rules

- Nothing is deleted without an explicit confirmation dialog.
- At least one copy of a duplicate group always stays.
- Files are verified (size, timestamps, identity, BLAKE3) right before being
  moved; changed files are refused.
- No file is modified, moved or deleted outside the operations you confirm.

## 10. Known limitations (Beta)

- Arabic/English visual layout needs a final human review on a real device.
- A real power cut is not tested; recovery after a forced close is.
- One instance of the application at a time.
- The installer is unsigned (SmartScreen may warn).
- Scans of very large datasets can be slow (100k files were measured at about
  32 files/s in one pathological benchmark).
