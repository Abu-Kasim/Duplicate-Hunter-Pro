-- Migration 0001: initial schema (Phase 1).
--
-- Conventions:
--   * timestamps are UTC unix seconds stored as INTEGER
--   * sizes are bytes stored as INTEGER (u64 values are range-checked on write)
--   * BLAKE3 hashes are BLOB of exactly 32 bytes
--   * JSON payloads are stored as TEXT
--
-- Audit records (operations, quarantine items, errors) are protected with
-- ON DELETE RESTRICT: nothing is silently cascaded away.

-- Scan sessions -----------------------------------------------------------

CREATE TABLE scan_sessions (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    started_at    INTEGER NOT NULL,
    completed_at  INTEGER,
    status        TEXT    NOT NULL CHECK (status IN ('pending', 'running', 'paused', 'completed', 'cancelled', 'failed')),
    root_paths    TEXT    NOT NULL,                       -- JSON array of strings
    files_scanned INTEGER NOT NULL DEFAULT 0 CHECK (files_scanned >= 0),
    errors_count  INTEGER NOT NULL DEFAULT 0 CHECK (errors_count >= 0),
    total_bytes   INTEGER NOT NULL DEFAULT 0 CHECK (total_bytes >= 0),
    configuration TEXT    NOT NULL                       -- JSON object (ScanConfig)
);

CREATE INDEX idx_scan_sessions_started ON scan_sessions(started_at DESC);
CREATE INDEX idx_scan_sessions_status  ON scan_sessions(status);

-- Files -------------------------------------------------------------------

CREATE TABLE files (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    scan_id       INTEGER NOT NULL REFERENCES scan_sessions(id) ON DELETE RESTRICT,
    path          TEXT    NOT NULL,
    name          TEXT    NOT NULL,
    extension     TEXT,
    size          INTEGER NOT NULL CHECK (size >= 0),
    modified_at   INTEGER,
    created_at    INTEGER,
    blake3_hash   BLOB    CHECK (blake3_hash IS NULL OR length(blake3_hash) = 32),
    file_identity TEXT,
    scan_status   TEXT    NOT NULL DEFAULT 'pending' CHECK (scan_status IN ('pending', 'hashing', 'hashed', 'skipped', 'error')),
    UNIQUE (scan_id, path)
);

CREATE INDEX idx_files_scan_size   ON files(scan_id, size);
CREATE INDEX idx_files_scan_hash   ON files(scan_id, blake3_hash);
CREATE INDEX idx_files_scan_status ON files(scan_id, scan_status);

-- Duplicate groups --------------------------------------------------------

CREATE TABLE duplicate_groups (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    scan_id     INTEGER NOT NULL REFERENCES scan_sessions(id) ON DELETE RESTRICT,
    hash        BLOB    NOT NULL CHECK (length(hash) = 32),
    file_size   INTEGER NOT NULL CHECK (file_size >= 0),
    files_count INTEGER NOT NULL DEFAULT 0 CHECK (files_count >= 0),
    UNIQUE (scan_id, hash, file_size)
);

CREATE INDEX idx_duplicate_groups_scan ON duplicate_groups(scan_id);

CREATE TABLE duplicate_group_members (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    group_id INTEGER NOT NULL REFERENCES duplicate_groups(id) ON DELETE RESTRICT,
    file_id  INTEGER NOT NULL REFERENCES files(id) ON DELETE RESTRICT,
    UNIQUE (group_id, file_id)
);

CREATE INDEX idx_group_members_group ON duplicate_group_members(group_id);
CREATE INDEX idx_group_members_file  ON duplicate_group_members(file_id);

-- Scan errors -------------------------------------------------------------

CREATE TABLE scan_errors (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    scan_id       INTEGER NOT NULL REFERENCES scan_sessions(id) ON DELETE RESTRICT,
    path          TEXT    NOT NULL,
    error_code    TEXT    NOT NULL,
    error_message TEXT    NOT NULL,
    occurred_at   INTEGER NOT NULL
);

CREATE INDEX idx_scan_errors_scan ON scan_errors(scan_id);

-- Operations audit log ----------------------------------------------------

CREATE TABLE operations (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    operation_type TEXT    NOT NULL CHECK (operation_type IN ('quarantine', 'restore', 'delete', 'purge')),
    status         TEXT    NOT NULL CHECK (status IN ('pending', 'in_progress', 'completed', 'failed', 'rolled_back')),
    created_at     INTEGER NOT NULL,
    completed_at   INTEGER,
    details        TEXT                                   -- JSON text, optional
);

CREATE INDEX idx_operations_created ON operations(created_at DESC);

-- Quarantine --------------------------------------------------------------

CREATE TABLE quarantine_items (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    operation_id    INTEGER NOT NULL REFERENCES operations(id) ON DELETE RESTRICT,
    original_path   TEXT    NOT NULL,
    quarantine_path TEXT    NOT NULL UNIQUE,
    file_hash       BLOB    CHECK (file_hash IS NULL OR length(file_hash) = 32),
    file_size       INTEGER NOT NULL CHECK (file_size >= 0),
    quarantined_at  INTEGER NOT NULL,
    restored_at     INTEGER,
    status          TEXT    NOT NULL CHECK (status IN ('quarantined', 'restored', 'purged', 'failed'))
);

CREATE INDEX idx_quarantine_operation ON quarantine_items(operation_id);
CREATE INDEX idx_quarantine_status    ON quarantine_items(status);

-- Settings ----------------------------------------------------------------

CREATE TABLE settings (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    setting_key   TEXT    NOT NULL UNIQUE,
    setting_value TEXT    NOT NULL,
    updated_at    INTEGER NOT NULL
);
