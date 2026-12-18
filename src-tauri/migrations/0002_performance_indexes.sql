-- Migration 0002: indexes for the Phase 2C performance paths.

-- Cursor paging of pending files inside one size group
-- (WHERE scan_id = ? AND size = ? AND scan_status = 'pending' AND id > ? ORDER BY id).
CREATE INDEX idx_files_scan_size_status_id ON files(scan_id, size, scan_status, id);

-- Hardlink alias collapsing uses a correlated MIN(id) subquery per identity.
CREATE INDEX idx_files_scan_identity ON files(scan_id, file_identity)
    WHERE file_identity IS NOT NULL;

-- Fast-mode hash reuse lookup: identity + size + modification time.
CREATE INDEX idx_files_reuse_lookup ON files(file_identity, size, modified_at)
    WHERE blake3_hash IS NOT NULL AND file_identity IS NOT NULL;
