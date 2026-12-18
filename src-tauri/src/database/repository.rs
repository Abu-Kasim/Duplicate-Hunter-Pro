//! Typed repository functions over the SQLite schema.
//!
//! Every query is parameterized. Multi-row writes run inside transactions
//! (`unchecked_transaction` is safe here because the connection is guarded by
//! a single mutex and never has a nested transaction).

use std::collections::HashMap;
use std::str::FromStr;

use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::models::hash::Blake3Hash;
use crate::models::operations::{
    FileOperation, NewQuarantineItem, OperationStatus, OperationType, QuarantineItem,
    QuarantineStatus,
};
use crate::models::scan::{
    DuplicateGroup, DuplicateGroupMember, DuplicateGroupOrder, DuplicateSummary, FileEntry,
    FileScanStatus, NewFileEntry, NewScanError, ScanConfig, ScanError, ScanSession, ScanStatus,
    UnixTimestamp,
};
use crate::models::settings::ApplicationSettings;

use super::error::{DatabaseError, DbResult};

/// Default rows per insert transaction.
pub const DEFAULT_BATCH_SIZE: usize = 1_000;

const INSERT_FILE_SQL: &str = "
    INSERT INTO files
        (scan_id, path, name, extension, size, modified_at, created_at,
         blake3_hash, file_identity, scan_status)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)";

/// Validated pagination request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageRequest {
    /// 1-based page number.
    pub page: u32,
    pub page_size: u32,
}

impl PageRequest {
    /// Hard upper bound for page size, protecting memory and the UI.
    pub const MAX_PAGE_SIZE: u32 = 500;

    /// Validates a pagination request.
    pub fn new(page: u32, page_size: u32) -> DbResult<Self> {
        if page == 0 || page_size == 0 || page_size > Self::MAX_PAGE_SIZE {
            return Err(DatabaseError::InvalidPagination { page, page_size });
        }
        Ok(Self { page, page_size })
    }

    fn limit(&self) -> i64 {
        i64::from(self.page_size)
    }

    fn offset(&self) -> i64 {
        i64::from(self.page.saturating_sub(1)) * i64::from(self.page_size)
    }
}

impl Default for PageRequest {
    fn default() -> Self {
        Self {
            page: 1,
            page_size: 50,
        }
    }
}

/// One page of results plus the total row count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub items: Vec<T>,
    pub page: u32,
    pub page_size: u32,
    pub total_items: u64,
}

/// A hash/status update for one file row, applied in one transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileHashUpdate {
    pub file_id: i64,
    /// `Some` only when the file was hashed successfully.
    pub hash: Option<Blake3Hash>,
    pub status: FileScanStatus,
}

/// Setting keys used by `ApplicationSettings`.
pub mod setting_keys {
    pub const LANGUAGE: &str = "language";
    pub const THEME: &str = "theme";
    pub const MAX_SCAN_THREADS: &str = "max_scan_threads";
    pub const HASH_CACHE_ENABLED: &str = "hash_cache_enabled";
    pub const BATCH_SIZE: &str = "batch_size";
    pub const HASH_REUSE_POLICY: &str = "hash_reuse_policy";
    pub const HASH_WORKERS: &str = "hash_workers";
}

const UPSERT_SETTING_SQL: &str = "
    INSERT INTO settings (setting_key, setting_value, updated_at)
    VALUES (?1, ?2, ?3)
    ON CONFLICT(setting_key) DO UPDATE SET
        setting_value = excluded.setting_value,
        updated_at    = excluded.updated_at";

/// Optional filters and ordering for duplicate group listings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DuplicateGroupFilter {
    /// Only groups whose files are at least this large (bytes).
    pub min_file_size: Option<u64>,
    /// Only groups with at least this many copies.
    pub min_files: Option<u32>,
    pub order: DuplicateGroupOrder,
}

/// Borrowed repository over an open connection.
pub struct Repository<'a> {
    connection: &'a Connection,
}

impl<'a> Repository<'a> {
    pub fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    // -----------------------------------------------------------------
    // Scan sessions
    // -----------------------------------------------------------------

    /// Creates a pending scan session and returns the persisted row.
    pub fn create_scan_session(
        &self,
        configuration: &ScanConfig,
        started_at: UnixTimestamp,
    ) -> DbResult<ScanSession> {
        let root_paths_json = serde_json::to_string(&configuration.roots)?;
        let configuration_json = serde_json::to_string(configuration)?;

        self.connection.execute(
            "INSERT INTO scan_sessions
                (started_at, completed_at, status, root_paths, files_scanned, errors_count, total_bytes, configuration)
             VALUES (?1, NULL, ?2, ?3, 0, 0, 0, ?4)",
            params![
                started_at,
                ScanStatus::Pending.as_str(),
                root_paths_json,
                configuration_json
            ],
        )?;
        let id = self.connection.last_insert_rowid();
        self.get_scan_session(id)?.ok_or(DatabaseError::MissingRow {
            table: "scan_sessions",
            id,
        })
    }

    /// Reads one session, or `None` when the id does not exist.
    pub fn get_scan_session(&self, id: i64) -> DbResult<Option<ScanSession>> {
        self.connection
            .query_row(
                "SELECT id, started_at, completed_at, status, root_paths, files_scanned,
                        errors_count, total_bytes, configuration
                 FROM scan_sessions WHERE id = ?1",
                params![id],
                map_scan_session,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    /// Updates mutable session fields (status, counters, configuration).
    /// `started_at` is immutable.
    pub fn update_scan_session(&self, session: &ScanSession) -> DbResult<()> {
        let root_paths_json = serde_json::to_string(&session.root_paths)?;
        let configuration_json = serde_json::to_string(&session.configuration)?;

        let changed = self.connection.execute(
            "UPDATE scan_sessions
             SET completed_at = ?1, status = ?2, root_paths = ?3, files_scanned = ?4,
                 errors_count = ?5, total_bytes = ?6, configuration = ?7
             WHERE id = ?8",
            params![
                session.completed_at,
                session.status.as_str(),
                root_paths_json,
                write_size(session.files_scanned, "files_scanned")?,
                write_size(session.errors_count, "errors_count")?,
                write_size(session.total_bytes, "total_bytes")?,
                configuration_json,
                session.id
            ],
        )?;

        if changed == 0 {
            return Err(DatabaseError::MissingRow {
                table: "scan_sessions",
                id: session.id,
            });
        }
        Ok(())
    }

    /// Lists sessions, newest first.
    pub fn list_scan_sessions(&self, request: PageRequest) -> DbResult<Page<ScanSession>> {
        let total = count_rows(self.connection, "SELECT COUNT(*) FROM scan_sessions", [])?;

        let mut statement = self.connection.prepare(
            "SELECT id, started_at, completed_at, status, root_paths, files_scanned,
                    errors_count, total_bytes, configuration
             FROM scan_sessions
             ORDER BY started_at DESC, id DESC
             LIMIT ?1 OFFSET ?2",
        )?;
        let items = statement
            .query_map(params![request.limit(), request.offset()], map_scan_session)?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Page {
            items,
            page: request.page,
            page_size: request.page_size,
            total_items: total,
        })
    }

    /// Updates the persisted counters of a scan session (progress durability).
    pub fn update_scan_counters(
        &self,
        scan_id: i64,
        files_scanned: u64,
        errors_count: u64,
        total_bytes: u64,
    ) -> DbResult<()> {
        let changed = self.connection.execute(
            "UPDATE scan_sessions
             SET files_scanned = ?1, errors_count = ?2, total_bytes = ?3
             WHERE id = ?4",
            params![
                write_size(files_scanned, "files_scanned")?,
                write_size(errors_count, "errors_count")?,
                write_size(total_bytes, "total_bytes")?,
                scan_id
            ],
        )?;
        if changed == 0 {
            return Err(DatabaseError::MissingRow {
                table: "scan_sessions",
                id: scan_id,
            });
        }
        Ok(())
    }

    /// Sets the lifecycle status of a scan session and its completion time.
    pub fn set_scan_status(
        &self,
        scan_id: i64,
        status: ScanStatus,
        completed_at: Option<UnixTimestamp>,
    ) -> DbResult<()> {
        let changed = self.connection.execute(
            "UPDATE scan_sessions SET status = ?1, completed_at = ?2 WHERE id = ?3",
            params![status.as_str(), completed_at, scan_id],
        )?;
        if changed == 0 {
            return Err(DatabaseError::MissingRow {
                table: "scan_sessions",
                id: scan_id,
            });
        }
        Ok(())
    }

    /// Marks every session left in `pending`, `running` or `paused` as
    /// `failed` (an application crash or forced close abandons them), records
    /// a `scan_interrupted` error row per session, and keeps all committed
    /// files, hashes and duplicate groups untouched.
    ///
    /// Idempotent: a second call finds nothing to recover. Returns how many
    /// sessions were recovered.
    pub fn fail_interrupted_scans(&self, interrupted_at: UnixTimestamp) -> DbResult<u64> {
        let transaction = self.connection.unchecked_transaction()?;
        let interrupted_ids: Vec<i64> = {
            let mut statement = transaction.prepare(
                "SELECT id FROM scan_sessions
                 WHERE status IN ('pending', 'running', 'paused')
                 ORDER BY id",
            )?;
            statement
                .query_map([], |row| row.get(0))?
                .collect::<Result<Vec<_>, _>>()?
        };
        if interrupted_ids.is_empty() {
            return Ok(0);
        }
        {
            let mut update = transaction.prepare(
                "UPDATE scan_sessions SET status = 'failed', completed_at = ?1 WHERE id = ?2",
            )?;
            let mut insert_error = transaction.prepare(
                "INSERT INTO scan_errors
                    (scan_id, path, error_code, error_message, occurred_at)
                 VALUES (?1, '<scan>', 'scan_interrupted', ?2, ?3)",
            )?;
            for id in &interrupted_ids {
                update.execute(params![interrupted_at, id])?;
                insert_error.execute(params![
                    id,
                    "the application was closed while the scan was running",
                    interrupted_at
                ])?;
            }
        }
        transaction.commit()?;
        Ok(u64::try_from(interrupted_ids.len()).unwrap_or(0))
    }

    // -----------------------------------------------------------------
    // Files
    // -----------------------------------------------------------------

    /// Inserts one file and returns its id.
    pub fn insert_file(&self, scan_id: i64, file: &NewFileEntry) -> DbResult<i64> {
        let mut statement = self.connection.prepare(INSERT_FILE_SQL)?;
        execute_file_insert(&mut statement, scan_id, file)?;
        Ok(self.connection.last_insert_rowid())
    }

    /// Inserts files in chunks; each chunk is one transaction. If any row in a
    /// chunk fails, that whole chunk is rolled back. Returns rows inserted.
    pub fn insert_files_batch(
        &self,
        scan_id: i64,
        files: &[NewFileEntry],
        batch_size: usize,
    ) -> DbResult<usize> {
        if batch_size == 0 {
            return Err(DatabaseError::InvalidBatchSize(batch_size));
        }

        let mut inserted = 0usize;
        for chunk in files.chunks(batch_size) {
            let transaction = self.connection.unchecked_transaction()?;
            {
                let mut statement = transaction.prepare(INSERT_FILE_SQL)?;
                for file in chunk {
                    execute_file_insert(&mut statement, scan_id, file)?;
                }
            }
            transaction.commit()?;
            inserted += chunk.len();
        }
        Ok(inserted)
    }

    /// Files of one scan with an exact size, ordered by path.
    pub fn query_files_by_size(
        &self,
        scan_id: i64,
        size: u64,
        request: PageRequest,
    ) -> DbResult<Page<FileEntry>> {
        let size = write_size(size, "size")?;
        let total = count_rows(
            self.connection,
            "SELECT COUNT(*) FROM files WHERE scan_id = ?1 AND size = ?2",
            params![scan_id, size],
        )?;

        let mut statement = self.connection.prepare(
            "SELECT id, scan_id, path, name, extension, size, modified_at, created_at,
                    blake3_hash, file_identity, scan_status
             FROM files
             WHERE scan_id = ?1 AND size = ?2
             ORDER BY path, id
             LIMIT ?3 OFFSET ?4",
        )?;
        let items = statement
            .query_map(
                params![scan_id, size, request.limit(), request.offset()],
                map_file_entry,
            )?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Page {
            items,
            page: request.page,
            page_size: request.page_size,
            total_items: total,
        })
    }

    /// Files of one scan with an exact content hash, ordered by path.
    pub fn query_files_by_hash(
        &self,
        scan_id: i64,
        hash: Blake3Hash,
        request: PageRequest,
    ) -> DbResult<Page<FileEntry>> {
        let hash_bytes: &[u8] = hash.as_bytes();
        let total = count_rows(
            self.connection,
            "SELECT COUNT(*) FROM files WHERE scan_id = ?1 AND blake3_hash = ?2",
            params![scan_id, hash_bytes],
        )?;

        let mut statement = self.connection.prepare(
            "SELECT id, scan_id, path, name, extension, size, modified_at, created_at,
                    blake3_hash, file_identity, scan_status
             FROM files
             WHERE scan_id = ?1 AND blake3_hash = ?2
             ORDER BY path, id
             LIMIT ?3 OFFSET ?4",
        )?;
        let items = statement
            .query_map(
                params![scan_id, hash_bytes, request.limit(), request.offset()],
                map_file_entry,
            )?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Page {
            items,
            page: request.page,
            page_size: request.page_size,
            total_items: total,
        })
    }

    /// Updates hash and status for many files in one transaction.
    pub fn update_file_hashes(&self, updates: &[FileHashUpdate]) -> DbResult<usize> {
        if updates.is_empty() {
            return Ok(0);
        }
        let transaction = self.connection.unchecked_transaction()?;
        let mut updated = 0usize;
        {
            let mut statement = transaction
                .prepare("UPDATE files SET blake3_hash = ?1, scan_status = ?2 WHERE id = ?3")?;
            for update in updates {
                let hash: Option<&[u8]> =
                    update.hash.as_ref().map(|hash| hash.as_bytes() as &[u8]);
                updated +=
                    statement.execute(params![hash, update.status.as_str(), update.file_id])?;
            }
        }
        transaction.commit()?;
        Ok(updated)
    }

    /// Sizes whose pending files contain at least two distinct file
    /// identities. Hardlinks (same identity) never form a candidate group on
    /// their own.
    pub fn list_candidate_size_groups(&self, scan_id: i64) -> DbResult<Vec<u64>> {
        let mut statement = self.connection.prepare(
            "SELECT size FROM files
             WHERE scan_id = ?1 AND scan_status = 'pending'
             GROUP BY size
             HAVING COUNT(DISTINCT COALESCE(file_identity, 'path:' || path)) >= 2
             ORDER BY size",
        )?;
        let sizes = statement
            .query_map(params![scan_id], |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(sizes
            .into_iter()
            .map(|size| u64::try_from(size).unwrap_or(0))
            .collect())
    }

    /// Pending files of one size after a cursor, ordered by id.
    ///
    /// Cursor pagination stays correct while processed rows change status
    /// (offset pagination would shift and skip rows).
    pub fn list_pending_files_by_size(
        &self,
        scan_id: i64,
        size: u64,
        after_id: i64,
        limit: u32,
    ) -> DbResult<Vec<FileEntry>> {
        let size = write_size(size, "size")?;
        let mut statement = self.connection.prepare(
            "SELECT id, scan_id, path, name, extension, size, modified_at, created_at,
                    blake3_hash, file_identity, scan_status
             FROM files
             WHERE scan_id = ?1 AND size = ?2 AND scan_status = 'pending' AND id > ?3
             ORDER BY id
             LIMIT ?4",
        )?;
        let files = statement
            .query_map(params![scan_id, size, after_id, limit], map_file_entry)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(files)
    }

    /// Marks every path after the first one of each file identity in a size
    /// group as `skipped`. Hardlink aliases point to the same physical file
    /// and must never be hashed or counted as recoverable duplicates.
    ///
    /// Uses an indexed `EXISTS` probe (an earlier `MIN(id)` subquery cost
    /// ~0.5 ms per row in the breakdown benchmark).
    /// Returns the number of aliases marked.
    pub fn mark_hardlink_aliases_skipped(&self, scan_id: i64, size: u64) -> DbResult<u64> {
        let size = write_size(size, "size")?;
        let changed = self.connection.execute(
            "UPDATE files AS f SET scan_status = 'skipped'
             WHERE f.scan_id = ?1
               AND f.size = ?2
               AND f.scan_status = 'pending'
               AND f.file_identity IS NOT NULL
               AND EXISTS (
                   SELECT 1 FROM files f2
                   WHERE f2.scan_id = f.scan_id
                     AND f2.file_identity = f.file_identity
                     AND f2.id < f.id
               )",
            params![scan_id, size],
        )?;
        Ok(u64::try_from(changed).unwrap_or(0))
    }

    /// Hashes with at least two stable, hashed files: `(hash, size, count)`.
    /// Grouping happens in SQLite so memory does not grow with the file count.
    pub fn list_duplicate_hashes(&self, scan_id: i64) -> DbResult<Vec<(Blake3Hash, u64, u64)>> {
        let mut statement = self.connection.prepare(
            "SELECT blake3_hash, size, COUNT(*)
             FROM files
             WHERE scan_id = ?1 AND scan_status = 'hashed' AND blake3_hash IS NOT NULL
             GROUP BY blake3_hash, size
             HAVING COUNT(*) >= 2
             ORDER BY size, blake3_hash",
        )?;
        let rows = statement.query_map(params![scan_id], |row| {
            let hash_bytes: Vec<u8> = row.get(0)?;
            let hash = Blake3Hash::try_from(hash_bytes)
                .map_err(|error| conversion_error(0, Type::Blob, error))?;
            Ok((hash, read_size(row, 1)?, read_size(row, 2)?))
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Creates a duplicate group whose members are exactly the hashed files of
    /// `scan_id` with `hash`, in one transaction. Memory stays bounded: the
    /// members are selected inside SQLite.
    pub fn create_duplicate_group_from_hashed_files(
        &self,
        scan_id: i64,
        hash: Blake3Hash,
        file_size: u64,
        files_count: u64,
    ) -> DbResult<i64> {
        let transaction = self.connection.unchecked_transaction()?;
        let hash_bytes: &[u8] = hash.as_bytes();
        transaction.execute(
            "INSERT INTO duplicate_groups (scan_id, hash, file_size, files_count)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                scan_id,
                hash_bytes,
                write_size(file_size, "file_size")?,
                write_size(files_count, "files_count")?
            ],
        )?;
        let group_id = transaction.last_insert_rowid();
        transaction.execute(
            "INSERT INTO duplicate_group_members (group_id, file_id)
             SELECT ?1, id FROM files
             WHERE scan_id = ?2 AND blake3_hash = ?3 AND scan_status = 'hashed'",
            params![group_id, scan_id, hash_bytes],
        )?;
        transaction.commit()?;
        Ok(group_id)
    }

    /// Creates every duplicate group of a scan in a single transaction using
    /// two set-based statements: one INSERT ... SELECT for the groups and one
    /// for their members. The previous version executed a SELECT and two
    /// INSERTs per group, which dominated the 100k-file benchmark.
    ///
    /// Call at most once per scan: groups are unique per
    /// (scan_id, hash, file_size).
    pub fn create_all_duplicate_groups(&self, scan_id: i64) -> DbResult<u64> {
        let transaction = self.connection.unchecked_transaction()?;

        let created = transaction.execute(
            "INSERT INTO duplicate_groups (scan_id, hash, file_size, files_count)
             SELECT ?1, blake3_hash, size, COUNT(*)
             FROM files
             WHERE scan_id = ?1 AND scan_status = 'hashed' AND blake3_hash IS NOT NULL
             GROUP BY blake3_hash, size
             HAVING COUNT(*) >= 2",
            params![scan_id],
        )?;

        transaction.execute(
            "INSERT INTO duplicate_group_members (group_id, file_id)
             SELECT g.id, f.id
             FROM files f
             JOIN duplicate_groups g
               ON g.scan_id = f.scan_id
              AND g.hash = f.blake3_hash
              AND g.file_size = f.size
             WHERE f.scan_id = ?1 AND f.scan_status = 'hashed'",
            params![scan_id],
        )?;

        transaction.commit()?;
        Ok(u64::try_from(created).unwrap_or(0))
    }

    /// Looks up a previously stored hash for a file whose size, modification
    /// time and identity all match. Used only by the explicit fast reuse
    /// policy; metadata equality is not cryptographic proof of content.
    pub fn find_reusable_hash(
        &self,
        size: u64,
        modified_at: UnixTimestamp,
        file_identity: &str,
    ) -> DbResult<Option<Blake3Hash>> {
        let stored: Option<Vec<u8>> = self
            .connection
            .query_row(
                "SELECT blake3_hash FROM files
                 WHERE size = ?1 AND modified_at = ?2 AND file_identity = ?3
                   AND scan_status = 'hashed' AND blake3_hash IS NOT NULL
                 ORDER BY id DESC LIMIT 1",
                params![write_size(size, "size")?, modified_at, file_identity],
                |row| row.get(0),
            )
            .optional()?;
        match stored {
            None => Ok(None),
            Some(bytes) => Blake3Hash::try_from(bytes).map(Some).map_err(|error| {
                DatabaseError::InvalidStoredValue {
                    column: "files.blake3_hash",
                    value: error.to_string(),
                }
            }),
        }
    }

    // -----------------------------------------------------------------
    // Duplicate groups
    // -----------------------------------------------------------------
    /// Creates an empty duplicate group and returns its id.
    pub fn create_duplicate_group(
        &self,
        scan_id: i64,
        hash: Blake3Hash,
        file_size: u64,
    ) -> DbResult<i64> {
        let hash_bytes: &[u8] = hash.as_bytes();
        self.connection.execute(
            "INSERT INTO duplicate_groups (scan_id, hash, file_size, files_count)
             VALUES (?1, ?2, ?3, 0)",
            params![scan_id, hash_bytes, write_size(file_size, "file_size")?],
        )?;
        Ok(self.connection.last_insert_rowid())
    }

    /// Adds files to a group in one transaction and keeps `files_count` in
    /// sync. Returns the number of members added.
    pub fn add_duplicate_group_members(&self, group_id: i64, file_ids: &[i64]) -> DbResult<usize> {
        let transaction = self.connection.unchecked_transaction()?;
        let mut added = 0usize;
        {
            let mut statement = transaction.prepare(
                "INSERT INTO duplicate_group_members (group_id, file_id) VALUES (?1, ?2)",
            )?;
            for file_id in file_ids {
                statement.execute(params![group_id, file_id])?;
                added += 1;
            }
        }
        transaction.execute(
            "UPDATE duplicate_groups SET files_count = files_count + ?1 WHERE id = ?2",
            params![added as i64, group_id],
        )?;
        transaction.commit()?;
        Ok(added)
    }

    /// Lists duplicate groups of a scan.
    pub fn get_duplicate_groups(
        &self,
        scan_id: i64,
        request: PageRequest,
    ) -> DbResult<Page<DuplicateGroup>> {
        self.query_duplicate_groups(scan_id, DuplicateGroupFilter::default(), request)
    }

    /// Lists duplicate groups with optional filters and explicit ordering.
    /// The ORDER BY clause comes from a fixed whitelist, never from input.
    pub fn query_duplicate_groups(
        &self,
        scan_id: i64,
        filter: DuplicateGroupFilter,
        request: PageRequest,
    ) -> DbResult<Page<DuplicateGroup>> {
        let min_size = match filter.min_file_size {
            Some(size) => Some(write_size(size, "min_file_size")?),
            None => None,
        };
        let min_files = filter.min_files.map(i64::from);

        let total = count_rows(
            self.connection,
            "SELECT COUNT(*) FROM duplicate_groups
             WHERE scan_id = ?1
               AND (?2 IS NULL OR file_size >= ?2)
               AND (?3 IS NULL OR files_count >= ?3)",
            params![scan_id, min_size, min_files],
        )?;

        let order_clause = match filter.order {
            DuplicateGroupOrder::FileSizeDesc => "file_size DESC, id",
            DuplicateGroupOrder::FilesCountDesc => "files_count DESC, file_size DESC, id",
            DuplicateGroupOrder::RecoverableDesc => "(files_count - 1) * file_size DESC, id",
        };
        let sql = format!(
            "SELECT id, scan_id, hash, file_size, files_count
             FROM duplicate_groups
             WHERE scan_id = ?1
               AND (?2 IS NULL OR file_size >= ?2)
               AND (?3 IS NULL OR files_count >= ?3)
             ORDER BY {order_clause}
             LIMIT ?4 OFFSET ?5"
        );
        let mut statement = self.connection.prepare(&sql)?;
        let items = statement
            .query_map(
                params![
                    scan_id,
                    min_size,
                    min_files,
                    request.limit(),
                    request.offset()
                ],
                map_duplicate_group,
            )?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Page {
            items,
            page: request.page,
            page_size: request.page_size,
            total_items: total,
        })
    }

    /// Lists the members of one group (bounded by the group size).
    pub fn list_duplicate_group_members(
        &self,
        group_id: i64,
    ) -> DbResult<Vec<DuplicateGroupMember>> {
        let mut statement = self.connection.prepare(
            "SELECT id, group_id, file_id
             FROM duplicate_group_members
             WHERE group_id = ?1
             ORDER BY id",
        )?;
        let members = statement
            .query_map(params![group_id], |row| {
                Ok(DuplicateGroupMember {
                    id: row.get(0)?,
                    group_id: row.get(1)?,
                    file_id: row.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(members)
    }

    /// Creates a duplicate group and its members atomically.
    pub fn create_duplicate_group_with_members(
        &self,
        scan_id: i64,
        hash: Blake3Hash,
        file_size: u64,
        member_ids: &[i64],
    ) -> DbResult<i64> {
        let transaction = self.connection.unchecked_transaction()?;
        let hash_bytes: &[u8] = hash.as_bytes();
        let member_count = i64::try_from(member_ids.len()).unwrap_or(i64::MAX);
        transaction.execute(
            "INSERT INTO duplicate_groups (scan_id, hash, file_size, files_count)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                scan_id,
                hash_bytes,
                write_size(file_size, "file_size")?,
                member_count
            ],
        )?;
        let group_id = transaction.last_insert_rowid();
        {
            let mut statement = transaction.prepare(
                "INSERT INTO duplicate_group_members (group_id, file_id) VALUES (?1, ?2)",
            )?;
            for file_id in member_ids {
                statement.execute(params![group_id, file_id])?;
            }
        }
        transaction.commit()?;
        Ok(group_id)
    }

    /// Aggregate counters over the duplicate groups of one scan.
    pub fn summarize_duplicate_groups(&self, scan_id: i64) -> DbResult<DuplicateSummary> {
        self.connection
            .query_row(
                "SELECT COUNT(*),
                        COALESCE(SUM(files_count), 0),
                        COALESCE(SUM(files_count * file_size), 0),
                        COALESCE(SUM(CASE WHEN files_count > 1
                                          THEN (files_count - 1) * file_size
                                          ELSE 0 END), 0)
                 FROM duplicate_groups WHERE scan_id = ?1",
                params![scan_id],
                |row| {
                    let groups: i64 = row.get(0)?;
                    let files: i64 = row.get(1)?;
                    let total: i64 = row.get(2)?;
                    let recoverable: i64 = row.get(3)?;
                    Ok(DuplicateSummary {
                        groups: u64::try_from(groups).unwrap_or(0),
                        duplicate_files: u64::try_from(files).unwrap_or(0),
                        total_bytes: u64::try_from(total).unwrap_or(0),
                        recoverable_bytes: u64::try_from(recoverable).unwrap_or(0),
                    })
                },
            )
            .map_err(DatabaseError::from)
    }

    /// Files that are members of one duplicate group.
    pub fn list_group_files(&self, group_id: i64) -> DbResult<Vec<FileEntry>> {
        let mut statement = self.connection.prepare(
            "SELECT f.id, f.scan_id, f.path, f.name, f.extension, f.size, f.modified_at,
                    f.created_at, f.blake3_hash, f.file_identity, f.scan_status
             FROM files f
             JOIN duplicate_group_members m ON m.file_id = f.id
             WHERE m.group_id = ?1
             ORDER BY f.path, f.id",
        )?;
        let files = statement
            .query_map(params![group_id], map_file_entry)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(files)
    }

    /// Members of one group, paginated (used when a group expands in the UI).
    pub fn list_group_files_page(
        &self,
        group_id: i64,
        request: PageRequest,
    ) -> DbResult<Page<FileEntry>> {
        let total = count_rows(
            self.connection,
            "SELECT COUNT(*) FROM duplicate_group_members WHERE group_id = ?1",
            params![group_id],
        )?;
        let mut statement = self.connection.prepare(
            "SELECT f.id, f.scan_id, f.path, f.name, f.extension, f.size, f.modified_at,
                    f.created_at, f.blake3_hash, f.file_identity, f.scan_status
             FROM files f
             JOIN duplicate_group_members m ON m.file_id = f.id
             WHERE m.group_id = ?1
             ORDER BY f.path, f.id
             LIMIT ?2 OFFSET ?3",
        )?;
        let items = statement
            .query_map(
                params![group_id, request.limit(), request.offset()],
                map_file_entry,
            )?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Page {
            items,
            page: request.page,
            page_size: request.page_size,
            total_items: total,
        })
    }

    /// Files of many groups in a single query (`group id -> files`).
    /// Replaces the N+1 pattern of loading each group separately.
    pub fn list_group_files_batched(
        &self,
        group_ids: &[i64],
    ) -> DbResult<HashMap<i64, Vec<FileEntry>>> {
        let mut result: HashMap<i64, Vec<FileEntry>> =
            group_ids.iter().map(|id| (*id, Vec::new())).collect();
        if group_ids.is_empty() {
            return Ok(result);
        }

        // Placeholders come from the length only; values stay parameterized.
        let placeholders = (1..=group_ids.len())
            .map(|index| format!("?{index}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT f.id, f.scan_id, f.path, f.name, f.extension, f.size, f.modified_at,
                    f.created_at, f.blake3_hash, f.file_identity, f.scan_status, m.group_id
             FROM duplicate_group_members m
             JOIN files f ON f.id = m.file_id
             WHERE m.group_id IN ({placeholders})
             ORDER BY m.group_id, f.path, f.id"
        );

        let parameters: Vec<&dyn rusqlite::ToSql> = group_ids
            .iter()
            .map(|id| id as &dyn rusqlite::ToSql)
            .collect();
        let mut statement = self.connection.prepare(&sql)?;
        let rows = statement.query_map(parameters.as_slice(), |row| {
            let file = map_file_entry(row)?;
            let group_id: i64 = row.get(11)?;
            Ok((group_id, file))
        })?;
        for row in rows {
            let (group_id, file) = row?;
            result.entry(group_id).or_default().push(file);
        }
        Ok(result)
    }

    // -----------------------------------------------------------------
    // Scan errors
    // -----------------------------------------------------------------

    /// Persists one non-fatal scan error and returns its id.
    pub fn record_scan_error(&self, error: &NewScanError) -> DbResult<i64> {
        self.connection.execute(
            "INSERT INTO scan_errors (scan_id, path, error_code, error_message, occurred_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                error.scan_id,
                error.path,
                error.error_code,
                error.error_message,
                error.occurred_at
            ],
        )?;
        Ok(self.connection.last_insert_rowid())
    }

    /// Lists errors of one scan, oldest first.
    pub fn list_scan_errors(
        &self,
        scan_id: i64,
        request: PageRequest,
    ) -> DbResult<Page<ScanError>> {
        let total = count_rows(
            self.connection,
            "SELECT COUNT(*) FROM scan_errors WHERE scan_id = ?1",
            params![scan_id],
        )?;

        let mut statement = self.connection.prepare(
            "SELECT id, scan_id, path, error_code, error_message, occurred_at
             FROM scan_errors
             WHERE scan_id = ?1
             ORDER BY occurred_at, id
             LIMIT ?2 OFFSET ?3",
        )?;
        let items = statement
            .query_map(
                params![scan_id, request.limit(), request.offset()],
                map_scan_error,
            )?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Page {
            items,
            page: request.page,
            page_size: request.page_size,
            total_items: total,
        })
    }

    // -----------------------------------------------------------------
    // Settings
    // -----------------------------------------------------------------

    /// Reads one raw setting value.
    pub fn get_setting(&self, key: &str) -> DbResult<Option<String>> {
        self.connection
            .query_row(
                "SELECT setting_value FROM settings WHERE setting_key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    /// Upserts one raw setting value.
    pub fn set_setting(&self, key: &str, value: &str, updated_at: UnixTimestamp) -> DbResult<()> {
        self.connection
            .execute(UPSERT_SETTING_SQL, params![key, value, updated_at])?;
        Ok(())
    }

    /// Loads typed settings, falling back to defaults for missing keys.
    /// A stored value that fails to parse is an explicit error, never a
    /// silent default.
    pub fn load_settings(&self) -> DbResult<ApplicationSettings> {
        let defaults = ApplicationSettings::default();
        Ok(ApplicationSettings {
            language: self.read_setting_or_default(setting_keys::LANGUAGE, &defaults.language)?,
            theme: self.read_setting_or_default(setting_keys::THEME, &defaults.theme)?,
            max_scan_threads: self.read_setting_or_default(
                setting_keys::MAX_SCAN_THREADS,
                &defaults.max_scan_threads,
            )?,
            hash_cache_enabled: self.read_setting_or_default(
                setting_keys::HASH_CACHE_ENABLED,
                &defaults.hash_cache_enabled,
            )?,
            batch_size: self
                .read_setting_or_default(setting_keys::BATCH_SIZE, &defaults.batch_size)?,
            hash_reuse_policy: self.read_setting_or_default(
                setting_keys::HASH_REUSE_POLICY,
                &defaults.hash_reuse_policy,
            )?,
            hash_workers: self
                .read_setting_or_default(setting_keys::HASH_WORKERS, &defaults.hash_workers)?,
        })
    }

    /// Saves typed settings atomically. Values that violate documented ranges
    /// are rejected instead of being silently adjusted.
    pub fn save_settings(
        &self,
        settings: &ApplicationSettings,
        updated_at: UnixTimestamp,
    ) -> DbResult<()> {
        let worker_max = u32::try_from(crate::scanner::runner::MAX_HASH_WORKERS).unwrap_or(8);
        if settings.hash_workers < 1 || settings.hash_workers > worker_max {
            return Err(DatabaseError::InvalidSetting {
                key: setting_keys::HASH_WORKERS.to_string(),
            });
        }

        let entries: [(&str, String); 7] = [
            (
                setting_keys::LANGUAGE,
                serde_json::to_string(&settings.language)?,
            ),
            (setting_keys::THEME, serde_json::to_string(&settings.theme)?),
            (
                setting_keys::MAX_SCAN_THREADS,
                serde_json::to_string(&settings.max_scan_threads)?,
            ),
            (
                setting_keys::HASH_CACHE_ENABLED,
                serde_json::to_string(&settings.hash_cache_enabled)?,
            ),
            (
                setting_keys::BATCH_SIZE,
                serde_json::to_string(&settings.batch_size)?,
            ),
            (
                setting_keys::HASH_REUSE_POLICY,
                serde_json::to_string(&settings.hash_reuse_policy)?,
            ),
            (
                setting_keys::HASH_WORKERS,
                serde_json::to_string(&settings.hash_workers)?,
            ),
        ];

        let transaction = self.connection.unchecked_transaction()?;
        {
            let mut statement = transaction.prepare(UPSERT_SETTING_SQL)?;
            for (key, value) in entries {
                statement.execute(params![key, value, updated_at])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    fn read_setting_or_default<T>(&self, key: &str, default: &T) -> DbResult<T>
    where
        T: serde::de::DeserializeOwned + Clone,
    {
        match self.get_setting(key)? {
            None => Ok(default.clone()),
            Some(raw) => serde_json::from_str(&raw).map_err(|_| DatabaseError::InvalidSetting {
                key: key.to_string(),
            }),
        }
    }

    // -----------------------------------------------------------------
    // Operations audit log and quarantine
    // -----------------------------------------------------------------

    /// Creates an audit-log operation.
    pub fn create_operation(
        &self,
        operation_type: OperationType,
        created_at: UnixTimestamp,
        details: Option<&str>,
    ) -> DbResult<FileOperation> {
        self.connection.execute(
            "INSERT INTO operations (operation_type, status, created_at, completed_at, details)
             VALUES (?1, ?2, ?3, NULL, ?4)",
            params![
                operation_type.as_str(),
                OperationStatus::Pending.as_str(),
                created_at,
                details
            ],
        )?;
        let id = self.connection.last_insert_rowid();
        self.get_operation(id)?.ok_or(DatabaseError::MissingRow {
            table: "operations",
            id,
        })
    }

    /// Reads one operation.
    pub fn get_operation(&self, id: i64) -> DbResult<Option<FileOperation>> {
        self.connection
            .query_row(
                "SELECT id, operation_type, status, created_at, completed_at, details
                 FROM operations WHERE id = ?1",
                params![id],
                map_operation,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    /// Finalizes an operation with a terminal status.
    pub fn complete_operation(
        &self,
        id: i64,
        status: OperationStatus,
        completed_at: UnixTimestamp,
    ) -> DbResult<()> {
        let changed = self.connection.execute(
            "UPDATE operations SET status = ?1, completed_at = ?2 WHERE id = ?3",
            params![status.as_str(), completed_at, id],
        )?;
        if changed == 0 {
            return Err(DatabaseError::MissingRow {
                table: "operations",
                id,
            });
        }
        Ok(())
    }

    /// Persists one quarantine record and returns it.
    pub fn create_quarantine_item(&self, item: &NewQuarantineItem) -> DbResult<QuarantineItem> {
        let hash_bytes: Option<&[u8]> =
            item.file_hash.as_ref().map(|hash| hash.as_bytes() as &[u8]);
        self.connection.execute(
            "INSERT INTO quarantine_items
                (operation_id, original_path, quarantine_path, file_hash, file_size,
                 quarantined_at, restored_at, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7)",
            params![
                item.operation_id,
                item.original_path,
                item.quarantine_path,
                hash_bytes,
                write_size(item.file_size, "file_size")?,
                item.quarantined_at,
                item.status.as_str()
            ],
        )?;
        let id = self.connection.last_insert_rowid();
        self.get_quarantine_item(id)?
            .ok_or(DatabaseError::MissingRow {
                table: "quarantine_items",
                id,
            })
    }

    /// Reads one quarantine record.
    pub fn get_quarantine_item(&self, id: i64) -> DbResult<Option<QuarantineItem>> {
        self.connection
            .query_row(
                "SELECT id, operation_id, original_path, quarantine_path, file_hash,
                        file_size, quarantined_at, restored_at, status
                 FROM quarantine_items WHERE id = ?1",
                params![id],
                map_quarantine_item,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    /// Lists quarantine records, newest first.
    pub fn list_quarantine_items(&self, request: PageRequest) -> DbResult<Page<QuarantineItem>> {
        let total = count_rows(self.connection, "SELECT COUNT(*) FROM quarantine_items", [])?;

        let mut statement = self.connection.prepare(
            "SELECT id, operation_id, original_path, quarantine_path, file_hash,
                    file_size, quarantined_at, restored_at, status
             FROM quarantine_items
             ORDER BY quarantined_at DESC, id DESC
             LIMIT ?1 OFFSET ?2",
        )?;
        let items = statement
            .query_map(
                params![request.limit(), request.offset()],
                map_quarantine_item,
            )?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Page {
            items,
            page: request.page,
            page_size: request.page_size,
            total_items: total,
        })
    }

    /// Reads one file row.
    pub fn get_file(&self, id: i64) -> DbResult<Option<FileEntry>> {
        self.connection
            .query_row(
                "SELECT id, scan_id, path, name, extension, size, modified_at, created_at,
                        blake3_hash, file_identity, scan_status
                 FROM files WHERE id = ?1",
                params![id],
                map_file_entry,
            )
            .optional()
            .map_err(DatabaseError::from)
    }

    /// Number of files of a scan sharing a hash (used to keep one copy).
    pub fn count_files_by_hash(&self, scan_id: i64, hash: Blake3Hash) -> DbResult<u64> {
        let hash_bytes: &[u8] = hash.as_bytes();
        count_rows(
            self.connection,
            "SELECT COUNT(*) FROM files WHERE scan_id = ?1 AND blake3_hash = ?2",
            params![scan_id, hash_bytes],
        )
    }

    /// Updates the status (and optional restore time) of one quarantine item.
    pub fn update_quarantine_item_status(
        &self,
        id: i64,
        status: QuarantineStatus,
        restored_at: Option<UnixTimestamp>,
    ) -> DbResult<()> {
        let changed = self.connection.execute(
            "UPDATE quarantine_items SET status = ?1, restored_at = ?2 WHERE id = ?3",
            params![status.as_str(), restored_at, id],
        )?;
        if changed == 0 {
            return Err(DatabaseError::MissingRow {
                table: "quarantine_items",
                id,
            });
        }
        Ok(())
    }

    /// All quarantine items of one operation, oldest first.
    pub fn list_quarantine_items_by_operation(
        &self,
        operation_id: i64,
    ) -> DbResult<Vec<QuarantineItem>> {
        let mut statement = self.connection.prepare(
            "SELECT id, operation_id, original_path, quarantine_path, file_hash,
                    file_size, quarantined_at, restored_at, status
             FROM quarantine_items
             WHERE operation_id = ?1
             ORDER BY id",
        )?;
        let items = statement
            .query_map(params![operation_id], map_quarantine_item)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(items)
    }

    /// Operations that were never finalized (crash recovery at startup).
    pub fn list_unfinished_operations(&self) -> DbResult<Vec<FileOperation>> {
        let mut statement = self.connection.prepare(
            "SELECT id, operation_type, status, created_at, completed_at, details
             FROM operations
             WHERE status IN ('pending', 'in_progress')
             ORDER BY id",
        )?;
        let operations = statement
            .query_map([], map_operation)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(operations)
    }
}

// -------------------------------------------------------------------------
// Statement helpers
// -------------------------------------------------------------------------

fn execute_file_insert(
    statement: &mut rusqlite::Statement<'_>,
    scan_id: i64,
    file: &NewFileEntry,
) -> DbResult<()> {
    let hash: Option<&[u8]> = file
        .blake3_hash
        .as_ref()
        .map(|hash| hash.as_bytes() as &[u8]);
    statement.execute(params![
        scan_id,
        file.path,
        file.name,
        file.extension,
        write_size(file.size, "size")?,
        file.modified_at,
        file.created_at,
        hash,
        file.file_identity,
        file.scan_status.as_str()
    ])?;
    Ok(())
}

fn count_rows(
    connection: &Connection,
    sql: &str,
    parameters: impl rusqlite::Params,
) -> DbResult<u64> {
    let count: i64 = connection.query_row(sql, parameters, |row| row.get(0))?;
    Ok(u64::try_from(count).unwrap_or(0))
}

// -------------------------------------------------------------------------
// Value conversions
// -------------------------------------------------------------------------

/// Converts a `u64` byte size for SQLite INTEGER storage after range
/// validation. SQLite integers are signed 64-bit.
fn write_size(value: u64, field: &'static str) -> DbResult<i64> {
    i64::try_from(value).map_err(|_| DatabaseError::ValueOutOfRange { field, value })
}

fn read_size(row: &Row<'_>, index: usize) -> rusqlite::Result<u64> {
    let value: i64 = row.get(index)?;
    u64::try_from(value).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(index, value))
}

fn read_hash(row: &Row<'_>, index: usize) -> rusqlite::Result<Option<Blake3Hash>> {
    let bytes: Option<Vec<u8>> = row.get(index)?;
    match bytes {
        None => Ok(None),
        Some(bytes) => Blake3Hash::try_from(bytes)
            .map(Some)
            .map_err(|error| conversion_error(index, Type::Blob, error)),
    }
}

fn conversion_error(
    index: usize,
    kind: Type,
    error: impl std::error::Error + Send + Sync + 'static,
) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(index, kind, Box::new(error))
}

// -------------------------------------------------------------------------
// Row mappers
// -------------------------------------------------------------------------

fn map_scan_session(row: &Row<'_>) -> rusqlite::Result<ScanSession> {
    let status_text: String = row.get(3)?;
    let status = ScanStatus::from_str(&status_text)
        .map_err(|error| conversion_error(3, Type::Text, error))?;

    let roots_json: String = row.get(4)?;
    let root_paths: Vec<String> = serde_json::from_str(&roots_json)
        .map_err(|error| conversion_error(4, Type::Text, error))?;

    let configuration_json: String = row.get(8)?;
    let configuration: ScanConfig = serde_json::from_str(&configuration_json)
        .map_err(|error| conversion_error(8, Type::Text, error))?;

    Ok(ScanSession {
        id: row.get(0)?,
        started_at: row.get(1)?,
        completed_at: row.get(2)?,
        status,
        root_paths,
        files_scanned: read_size(row, 5)?,
        errors_count: read_size(row, 6)?,
        total_bytes: read_size(row, 7)?,
        configuration,
    })
}

fn map_file_entry(row: &Row<'_>) -> rusqlite::Result<FileEntry> {
    let status_text: String = row.get(10)?;
    let scan_status = FileScanStatus::from_str(&status_text)
        .map_err(|error| conversion_error(10, Type::Text, error))?;

    Ok(FileEntry {
        id: row.get(0)?,
        scan_id: row.get(1)?,
        path: row.get(2)?,
        name: row.get(3)?,
        extension: row.get(4)?,
        size: read_size(row, 5)?,
        modified_at: row.get(6)?,
        created_at: row.get(7)?,
        blake3_hash: read_hash(row, 8)?,
        file_identity: row.get(9)?,
        scan_status,
    })
}

fn map_duplicate_group(row: &Row<'_>) -> rusqlite::Result<DuplicateGroup> {
    let hash_bytes: Vec<u8> = row.get(2)?;
    let hash =
        Blake3Hash::try_from(hash_bytes).map_err(|error| conversion_error(2, Type::Blob, error))?;

    Ok(DuplicateGroup {
        id: row.get(0)?,
        scan_id: row.get(1)?,
        hash,
        file_size: read_size(row, 3)?,
        files_count: read_size(row, 4)?,
    })
}

fn map_scan_error(row: &Row<'_>) -> rusqlite::Result<ScanError> {
    Ok(ScanError {
        id: row.get(0)?,
        scan_id: row.get(1)?,
        path: row.get(2)?,
        error_code: row.get(3)?,
        error_message: row.get(4)?,
        occurred_at: row.get(5)?,
    })
}

fn map_operation(row: &Row<'_>) -> rusqlite::Result<FileOperation> {
    let type_text: String = row.get(1)?;
    let operation_type = OperationType::from_str(&type_text)
        .map_err(|error| conversion_error(1, Type::Text, error))?;

    let status_text: String = row.get(2)?;
    let status = OperationStatus::from_str(&status_text)
        .map_err(|error| conversion_error(2, Type::Text, error))?;

    Ok(FileOperation {
        id: row.get(0)?,
        operation_type,
        status,
        created_at: row.get(3)?,
        completed_at: row.get(4)?,
        details: row.get(5)?,
    })
}

fn map_quarantine_item(row: &Row<'_>) -> rusqlite::Result<QuarantineItem> {
    let status_text: String = row.get(8)?;
    let status = QuarantineStatus::from_str(&status_text)
        .map_err(|error| conversion_error(8, Type::Text, error))?;

    Ok(QuarantineItem {
        id: row.get(0)?,
        operation_id: row.get(1)?,
        original_path: row.get(2)?,
        quarantine_path: row.get(3)?,
        file_hash: read_hash(row, 4)?,
        file_size: read_size(row, 5)?,
        quarantined_at: row.get(6)?,
        restored_at: row.get(7)?,
        status,
    })
}
