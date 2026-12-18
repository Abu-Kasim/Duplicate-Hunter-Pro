//! Sequential scan runner: traversal, metadata collection, batch
//! persistence, BLAKE3 hashing of size-group candidates, exact duplicate
//! detection and progress reporting.
//!
//! Rules:
//!   * only explicitly selected roots are scanned;
//!   * excluded directories are pruned and never entered;
//!   * symlinks and reparse points are not followed unless configured;
//!   * inaccessible or vanished paths are recorded, never silently ignored;
//!   * memory stays bounded: one metadata batch, one hash buffer and the
//!     identity/hash maps of one size group at a time;
//!   * this phase is strictly read-only: no file is modified, moved or
//!     deleted.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::ser::{Serialize, SerializeStruct, Serializer};
use walkdir::WalkDir;

use crate::database::repository::{DEFAULT_BATCH_SIZE, FileHashUpdate, PageRequest, Repository};
use crate::database::{Database, DatabaseError};
use crate::engine::hash_engine::{self, DEFAULT_HASH_BUFFER_SIZE, FileSnapshot, VerifiedHash};
use crate::models::hash::Blake3Hash;
use crate::models::scan::{
    FileEntry, FileScanStatus, NewFileEntry, NewScanError, ScanConfig, ScanProgress, ScanStatus,
    now_unix_timestamp, system_time_to_unix,
};
use crate::models::settings::HashReusePolicy;
use crate::scanner::identity::file_identity;
use crate::scanner::paths::{
    comparison_key, is_ancestor_or_same, strip_extended_length_prefix, to_extended_length_path,
};

/// Progress events are throttled to this interval in the desktop app.
pub const PROGRESS_THROTTLE: Duration = Duration::from_millis(200);

/// Upper bound for a single hashing buffer (memory safety valve).
pub const MAX_HASH_BUFFER_SIZE: usize = 64 * 1024 * 1024;

/// Bounds for the hashing worker count.
pub const MAX_HASH_WORKERS: usize = 8;

/// Default approximate byte budget for buffered file metadata.
pub const DEFAULT_BATCH_BYTE_LIMIT: usize = 64 * 1024 * 1024;

/// Tunable parameters for one scan run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanOptions {
    /// Maximum rows per insert/update transaction.
    pub batch_size: usize,
    /// Approximate byte budget for the metadata buffer; whichever limit
    /// (rows or bytes) is reached first triggers a flush.
    pub batch_byte_limit: usize,
    /// Minimum delay between progress events.
    pub progress_throttle: Duration,
    /// Read buffer used for hashing in bytes; bounds hashing memory.
    pub hash_buffer_size: usize,
    /// Whether hashes from previous scans may be reused.
    pub hash_reuse_policy: HashReusePolicy,
    /// Hashing worker threads (1 = sequential, the default). Each worker holds
    /// its own hash buffer, so memory grows with this value.
    pub hash_workers: usize,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            batch_size: DEFAULT_BATCH_SIZE,
            batch_byte_limit: DEFAULT_BATCH_BYTE_LIMIT,
            progress_throttle: PROGRESS_THROTTLE,
            hash_buffer_size: DEFAULT_HASH_BUFFER_SIZE,
            hash_reuse_policy: HashReusePolicy::Conservative,
            hash_workers: 1,
        }
    }
}

/// Wall-clock durations of the main scan phases (diagnostics and benchmarks).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanTimings {
    pub traversal_ms: u64,
    /// Includes hashing, hardlink collapsing and hash update persistence.
    pub hashing_ms: u64,
    /// Sub-measure of `hashing_ms`: hardlink alias collapsing only.
    pub hardlink_ms: u64,
    /// Sub-measure of `hashing_ms`: `hash_file_verified` calls only
    /// (sequential mode).
    pub hash_file_ms: u64,
    /// Sub-measure of `hashing_ms` (parallel mode): time the single writer
    /// spent applying results to SQLite.
    pub writer_busy_ms: u64,
    pub grouping_ms: u64,
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// Totals of one finished (or cancelled) scan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanOutcome {
    pub files_discovered: u64,
    pub files_saved: u64,
    pub files_skipped: u64,
    pub directories_visited: u64,
    pub bytes_discovered: u64,
    pub files_hashed: u64,
    pub bytes_hashed: u64,
    pub files_reused: u64,
    pub duplicate_groups: u64,
    pub errors: u64,
    pub hashing_errors: u64,
    pub cancelled: bool,
    pub timings: ScanTimings,
}

/// Errors that can prevent a scan from starting or running.
#[derive(Debug, thiserror::Error)]
pub enum ScanEngineError {
    #[error("a scan is already running (scan id {0})")]
    AlreadyRunning(i64),

    #[error("no running scan with id {0}")]
    NotRunning(i64),

    #[error("scan roots are invalid: {0}")]
    InvalidRoots(String),

    #[error("invalid scan options: {0}")]
    InvalidOptions(String),

    #[error(transparent)]
    Database(#[from] DatabaseError),

    #[error("scan lock poisoned")]
    LockPoisoned,

    #[error("could not start the scan task: {0}")]
    TaskStart(String),
}

impl ScanEngineError {
    /// Stable machine-readable code exposed to the frontend.
    pub fn code(&self) -> &'static str {
        match self {
            Self::AlreadyRunning(_) => "already_running",
            Self::NotRunning(_) => "not_running",
            Self::InvalidRoots(_) => "invalid_roots",
            Self::InvalidOptions(_) => "invalid_options",
            Self::Database(_) => "database",
            Self::LockPoisoned => "lock_poisoned",
            Self::TaskStart(_) => "task_start",
        }
    }
}

impl Serialize for ScanEngineError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("ScanEngineError", 2)?;
        state.serialize_field("code", self.code())?;
        state.serialize_field("message", &self.to_string())?;
        state.end()
    }
}

/// Runs one scan to completion and returns its totals.
///
/// The session transitions `running` → `completed` / `cancelled` / `failed`.
/// A cancelled or failed scan is never reported as completed. Progress is
/// reported through `on_progress`, throttled by `options.progress_throttle`.
pub fn run_scan(
    database: &Database,
    scan_id: i64,
    config: &ScanConfig,
    cancel: &AtomicBool,
    options: &ScanOptions,
    on_progress: &mut dyn FnMut(&ScanProgress),
) -> Result<ScanOutcome, ScanEngineError> {
    if options.batch_size == 0 {
        return Err(ScanEngineError::InvalidOptions(
            "batch size must be greater than zero".to_string(),
        ));
    }
    if options.batch_byte_limit == 0 {
        return Err(ScanEngineError::InvalidOptions(
            "batch byte limit must be greater than zero".to_string(),
        ));
    }
    if options.hash_buffer_size == 0 || options.hash_buffer_size > MAX_HASH_BUFFER_SIZE {
        return Err(ScanEngineError::InvalidOptions(format!(
            "hash buffer size must be between 1 and {MAX_HASH_BUFFER_SIZE} bytes"
        )));
    }
    if options.hash_workers == 0 || options.hash_workers > MAX_HASH_WORKERS {
        return Err(ScanEngineError::InvalidOptions(format!(
            "hash workers must be between 1 and {MAX_HASH_WORKERS}"
        )));
    }

    let mut progress = ScanProgress {
        scan_id,
        status: ScanStatus::Running,
        files_discovered: 0,
        files_saved: 0,
        files_skipped: 0,
        directories_visited: 0,
        bytes_discovered: 0,
        errors: 0,
        files_hashed: 0,
        hashing_errors: 0,
        duplicate_groups: 0,
        bytes_hashed: 0,
        files_reused: 0,
        current_path: None,
    };
    let mut reporter = ProgressReporter {
        on_progress,
        throttle: options.progress_throttle,
        last_emit: None,
    };

    set_status(database, scan_id, ScanStatus::Running, None)?;
    reporter.report(&progress, None, true);

    let mut timings = ScanTimings::default();
    let traversal_started = Instant::now();
    let traversal = scan_roots(
        database,
        scan_id,
        config,
        cancel,
        options.batch_size,
        options.batch_byte_limit,
        &mut progress,
        &mut reporter,
    );
    timings.traversal_ms = millis(traversal_started.elapsed());

    let hashing = if traversal.is_ok() && !cancel.load(Ordering::Relaxed) {
        hash_candidates(
            database,
            scan_id,
            cancel,
            options,
            &mut progress,
            &mut reporter,
            &mut timings,
        )
    } else {
        Ok(())
    };

    let cancelled = cancel.load(Ordering::Relaxed);
    let failed = traversal.is_err() || hashing.is_err();
    let final_status = if failed {
        ScanStatus::Failed
    } else if cancelled {
        ScanStatus::Cancelled
    } else {
        ScanStatus::Completed
    };
    progress.status = final_status;

    // Final persistence is best effort: the original error (if any) wins.
    let _ = persist_counters(database, scan_id, &progress);
    let _ = set_status(database, scan_id, final_status, Some(now_unix_timestamp()));
    reporter.report(&progress, None, true);

    match (traversal, hashing) {
        (Err(error), _) | (Ok(()), Err(error)) => {
            let _ = record_error(
                database,
                scan_id,
                "<scan>",
                "scan_failed",
                &error.to_string(),
            );
            Err(error)
        }
        (Ok(()), Ok(())) => Ok(ScanOutcome {
            files_discovered: progress.files_discovered,
            files_saved: progress.files_saved,
            files_skipped: progress.files_skipped,
            directories_visited: progress.directories_visited,
            bytes_discovered: progress.bytes_discovered,
            files_hashed: progress.files_hashed,
            bytes_hashed: progress.bytes_hashed,
            files_reused: progress.files_reused,
            duplicate_groups: progress.duplicate_groups,
            errors: progress.errors,
            hashing_errors: progress.hashing_errors,
            cancelled,
            timings,
        }),
    }
}

// -------------------------------------------------------------------------
// Traversal
// -------------------------------------------------------------------------

fn scan_roots(
    database: &Database,
    scan_id: i64,
    config: &ScanConfig,
    cancel: &AtomicBool,
    batch_size: usize,
    batch_byte_limit: usize,
    progress: &mut ScanProgress,
    reporter: &mut ProgressReporter<'_>,
) -> Result<(), ScanEngineError> {
    let excluded_keys: Vec<String> = config
        .excluded_paths
        .iter()
        .map(|path| comparison_key(path))
        .collect();
    let mut buffer: Vec<NewFileEntry> = Vec::with_capacity(batch_size.min(100_000));
    let mut buffered_bytes = 0usize;

    'roots: for root in &config.roots {
        let extended_root = to_extended_length_path(Path::new(root));
        let mut builder = WalkDir::new(&extended_root).follow_links(config.follow_symlinks);
        if !config.include_subfolders {
            builder = builder.max_depth(1);
        }

        let walker = builder
            .into_iter()
            .filter_entry(|entry| !is_excluded(entry.path(), &excluded_keys));

        for entry in walker {
            if cancel.load(Ordering::Relaxed) {
                break 'roots;
            }

            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    progress.errors += 1;
                    let path = error
                        .path()
                        .map(|path| {
                            strip_extended_length_prefix(path)
                                .to_string_lossy()
                                .to_string()
                        })
                        .unwrap_or_else(|| root.clone());
                    let code = error
                        .io_error()
                        .map(io_error_code)
                        .unwrap_or_else(|| "walk_error".to_string());
                    record_error(database, scan_id, &path, &code, &error.to_string())?;
                    reporter.report(progress, error.path(), false);
                    continue;
                }
            };

            let file_type = entry.file_type();

            if file_type.is_dir() {
                progress.directories_visited += 1;
                reporter.report(progress, Some(entry.path()), false);
                continue;
            }

            if file_type.is_symlink() {
                // Reparse points are not followed by default; they are not
                // regular files and are not persisted.
                progress.files_skipped += 1;
                continue;
            }

            if !file_type.is_file() {
                progress.files_skipped += 1;
                continue;
            }

            progress.files_discovered += 1;

            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(error) => {
                    // The file vanished or became unreadable mid-scan.
                    progress.files_skipped += 1;
                    progress.errors += 1;
                    let path = strip_extended_length_prefix(entry.path())
                        .to_string_lossy()
                        .to_string();
                    let code = match error.io_error() {
                        Some(io) if io.kind() == std::io::ErrorKind::NotFound => {
                            "file_disappeared".to_string()
                        }
                        Some(io) => io_error_code(io),
                        None => "walk_error".to_string(),
                    };
                    record_error(database, scan_id, &path, &code, &error.to_string())?;
                    reporter.report(progress, Some(entry.path()), false);
                    continue;
                }
            };

            let size = metadata.len();
            if config.min_file_size.is_some_and(|min| size < min)
                || config.max_file_size.is_some_and(|max| size > max)
            {
                progress.files_skipped += 1;
                continue;
            }

            let display_path = strip_extended_length_prefix(entry.path());
            let path_text = match display_path.to_str() {
                Some(text) => text.to_string(),
                None => {
                    // Non-UTF-8 Windows paths cannot be represented safely.
                    progress.files_skipped += 1;
                    progress.errors += 1;
                    let lossy = display_path.to_string_lossy().to_string();
                    record_error(
                        database,
                        scan_id,
                        &lossy,
                        "non_utf8_path",
                        "path is not valid UTF-8",
                    )?;
                    continue;
                }
            };

            let name = entry
                .file_name()
                .to_str()
                .map(str::to_string)
                .unwrap_or_else(|| path_text.clone());
            let extension = entry
                .path()
                .extension()
                .and_then(|extension| extension.to_str())
                .map(str::to_string);

            progress.bytes_discovered += size;
            let identity = file_identity(entry.path());
            buffered_bytes += approximate_entry_bytes(
                &path_text,
                &name,
                extension.as_deref(),
                identity.as_deref(),
            );
            buffer.push(NewFileEntry {
                path: path_text,
                name,
                extension,
                size,
                modified_at: metadata.modified().ok().and_then(system_time_to_unix),
                created_at: metadata.created().ok().and_then(system_time_to_unix),
                blake3_hash: None,
                file_identity: identity,
                scan_status: FileScanStatus::Pending,
            });

            if buffer.len() >= batch_size || buffered_bytes >= batch_byte_limit {
                flush_batch(database, scan_id, &mut buffer, progress)?;
                buffered_bytes = 0;
                persist_counters(database, scan_id, progress)?;
                reporter.report(progress, Some(entry.path()), false);
            }
        }
    }

    // Persist the partial batch too, including after cancellation.
    if !buffer.is_empty() {
        flush_batch(database, scan_id, &mut buffer, progress)?;
    }
    persist_counters(database, scan_id, progress)?;
    Ok(())
}

// -------------------------------------------------------------------------
// Hashing and exact duplicate detection
// -------------------------------------------------------------------------

/// Hashes only files from size groups with at least two distinct file
/// identities, verifies stability, reuses hashes under the configured policy,
/// and creates exact duplicate groups entirely inside SQLite.
///
/// Memory is bounded: pending files are paged with a cursor, hardlink
/// collapsing and hash grouping are SQL queries, and only one hash buffer plus
/// one update batch are held in memory.
fn hash_candidates(
    database: &Database,
    scan_id: i64,
    cancel: &AtomicBool,
    options: &ScanOptions,
    progress: &mut ScanProgress,
    reporter: &mut ProgressReporter<'_>,
    timings: &mut ScanTimings,
) -> Result<(), ScanEngineError> {
    let sizes = {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        repository.list_candidate_size_groups(scan_id)?
    };

    let hashing_started = Instant::now();
    let mut hash_buffer = vec![0u8; options.hash_buffer_size];
    let mut updates: Vec<FileHashUpdate> = Vec::with_capacity(options.batch_size.min(10_000));

    for size in sizes {
        if cancel.load(Ordering::Relaxed) {
            break;
        }

        // Collapse hardlink aliases in SQLite: only distinct physical files
        // are hashed, and memory does not grow with the group size.
        let hardlink_started = Instant::now();
        {
            let connection = database.connection()?;
            let repository = Repository::new(&connection);
            let aliases = repository.mark_hardlink_aliases_skipped(scan_id, size)?;
            drop(connection);
            progress.files_skipped += aliases;
        }
        timings.hardlink_ms += millis(hardlink_started.elapsed());

        let cancelled = if options.hash_workers <= 1 {
            hash_group_sequential(
                database,
                scan_id,
                size,
                cancel,
                options,
                progress,
                reporter,
                &mut updates,
                &mut hash_buffer,
                timings,
            )?
        } else {
            hash_group_parallel(
                database,
                scan_id,
                size,
                cancel,
                options,
                progress,
                reporter,
                &mut updates,
                timings,
            )?;
            cancel.load(Ordering::Relaxed)
        };

        if cancelled {
            break;
        }
    }

    flush_hash_updates(database, &mut updates)?;
    timings.hashing_ms = millis(hashing_started.elapsed());

    // A cancelled scan keeps its verified hashes but creates no groups:
    // grouping a partially hashed set would misrepresent duplicates.
    if cancel.load(Ordering::Relaxed) {
        return Ok(());
    }

    // Group by hash in SQLite: memory stays bounded no matter how many files
    // share a size or a hash. Only stable, verified hashes are grouped, and
    // all groups are inserted in one transaction.
    let grouping_started = Instant::now();
    let created = {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        repository.create_all_duplicate_groups(scan_id)?
    };
    progress.duplicate_groups += created;
    reporter.report(progress, None, false);
    timings.grouping_ms = millis(grouping_started.elapsed());

    Ok(())
}

/// One file queued for a worker: the row plus the stability baseline.
struct HashJob {
    entry: FileEntry,
    expected: FileSnapshot,
}

/// Result produced by a worker or the producer (reuse), consumed only by the
/// single writer thread.
enum HashResult {
    Hashed {
        file_id: i64,
        path: String,
        hash: Blake3Hash,
        bytes_hashed: u64,
        reused: bool,
    },
    Unstable {
        file_id: i64,
        path: String,
        reason: String,
    },
    Failed {
        file_id: i64,
        path: String,
        message: String,
    },
}

impl HashResult {
    fn path(&self) -> &str {
        match self {
            Self::Hashed { path, .. } | Self::Unstable { path, .. } | Self::Failed { path, .. } => {
                path
            }
        }
    }
}

/// Applies one result to the progress counters and the pending update batch.
/// Only the writer thread calls this; workers never touch SQLite.
fn apply_hash_result(
    database: &Database,
    scan_id: i64,
    result: HashResult,
    progress: &mut ScanProgress,
    updates: &mut Vec<FileHashUpdate>,
    batch_size: usize,
) -> Result<(), ScanEngineError> {
    match result {
        HashResult::Hashed {
            file_id,
            hash,
            bytes_hashed,
            reused,
            ..
        } => {
            if reused {
                progress.files_reused += 1;
            } else {
                progress.files_hashed += 1;
                progress.bytes_hashed += bytes_hashed;
            }
            updates.push(FileHashUpdate {
                file_id,
                hash: Some(hash),
                status: FileScanStatus::Hashed,
            });
        }
        HashResult::Unstable {
            file_id,
            path,
            reason,
        } => {
            progress.files_skipped += 1;
            progress.hashing_errors += 1;
            progress.errors += 1;
            updates.push(FileHashUpdate {
                file_id,
                hash: None,
                status: FileScanStatus::Error,
            });
            record_error(
                database,
                scan_id,
                &path,
                "file_changed_during_hashing",
                &reason,
            )?;
        }
        HashResult::Failed {
            file_id,
            path,
            message,
        } => {
            progress.files_skipped += 1;
            progress.hashing_errors += 1;
            progress.errors += 1;
            updates.push(FileHashUpdate {
                file_id,
                hash: None,
                status: FileScanStatus::Error,
            });
            record_error(database, scan_id, &path, "hashing_failed", &message)?;
        }
    }

    if updates.len() >= batch_size {
        flush_hash_updates(database, updates)?;
    }
    Ok(())
}

/// Sequential hashing of one size group. Returns `true` when cancelled.
#[allow(clippy::too_many_arguments)]
fn hash_group_sequential(
    database: &Database,
    scan_id: i64,
    size: u64,
    cancel: &AtomicBool,
    options: &ScanOptions,
    progress: &mut ScanProgress,
    reporter: &mut ProgressReporter<'_>,
    updates: &mut Vec<FileHashUpdate>,
    hash_buffer: &mut [u8],
    timings: &mut ScanTimings,
) -> Result<bool, ScanEngineError> {
    let reuse_enabled = options.hash_reuse_policy == HashReusePolicy::Fast;
    let mut after_id = 0i64;
    let mut hash_file_duration = Duration::ZERO;

    loop {
        let entries = {
            let connection = database.connection()?;
            let repository = Repository::new(&connection);
            repository.list_pending_files_by_size(
                scan_id,
                size,
                after_id,
                PageRequest::MAX_PAGE_SIZE,
            )?
        };
        if entries.is_empty() {
            break;
        }

        for entry in &entries {
            if cancel.load(Ordering::Relaxed) {
                timings.hash_file_ms += millis(hash_file_duration);
                return Ok(true);
            }
            after_id = entry.id;

            if reuse_enabled {
                if let (Some(identity), Some(modified_at)) =
                    (entry.file_identity.as_deref(), entry.modified_at)
                {
                    let cached = {
                        let connection = database.connection()?;
                        let repository = Repository::new(&connection);
                        repository.find_reusable_hash(entry.size, modified_at, identity)?
                    };
                    if let Some(hash) = cached {
                        apply_hash_result(
                            database,
                            scan_id,
                            HashResult::Hashed {
                                file_id: entry.id,
                                path: entry.path.clone(),
                                hash,
                                bytes_hashed: 0,
                                reused: true,
                            },
                            progress,
                            updates,
                            options.batch_size,
                        )?;
                        reporter.report(progress, Some(Path::new(&entry.path)), false);
                        continue;
                    }
                }
            }

            let expected = FileSnapshot::from_entry(entry);
            let hash_started = Instant::now();
            let outcome =
                hash_engine::hash_file_verified(Path::new(&entry.path), &expected, hash_buffer);
            hash_file_duration += hash_started.elapsed();

            let result = match outcome {
                Ok(VerifiedHash::Hashed { hash, bytes_hashed }) => HashResult::Hashed {
                    file_id: entry.id,
                    path: entry.path.clone(),
                    hash,
                    bytes_hashed,
                    reused: false,
                },
                Ok(VerifiedHash::Unstable { reason }) => HashResult::Unstable {
                    file_id: entry.id,
                    path: entry.path.clone(),
                    reason,
                },
                Err(error) => HashResult::Failed {
                    file_id: entry.id,
                    path: entry.path.clone(),
                    message: error.to_string(),
                },
            };
            apply_hash_result(
                database,
                scan_id,
                result,
                progress,
                updates,
                options.batch_size,
            )?;
            reporter.report(progress, Some(Path::new(&entry.path)), false);
        }
    }

    timings.hash_file_ms += millis(hash_file_duration);
    Ok(false)
}

/// Bounded parallel hashing of one size group.
///
/// One producer pages the database, `hash_workers` workers open and hash files
/// (each with its own buffer), and **this thread is the only SQLite writer**.
/// Both queues are bounded (`workers * 4`), so memory and backlog are capped.
/// On cancellation workers discard queued jobs and exit when the queue closes.
#[allow(clippy::too_many_arguments)]
fn hash_group_parallel(
    database: &Database,
    scan_id: i64,
    size: u64,
    cancel: &AtomicBool,
    options: &ScanOptions,
    progress: &mut ScanProgress,
    reporter: &mut ProgressReporter<'_>,
    updates: &mut Vec<FileHashUpdate>,
    timings: &mut ScanTimings,
) -> Result<(), ScanEngineError> {
    let workers = options.hash_workers.clamp(1, MAX_HASH_WORKERS);
    let capacity = workers * 4;
    let (job_tx, job_rx) = std::sync::mpsc::sync_channel::<HashJob>(capacity);
    let (result_tx, result_rx) = std::sync::mpsc::sync_channel::<HashResult>(capacity);
    let job_rx = std::sync::Mutex::new(job_rx);
    let abort = AtomicBool::new(false);
    let reuse_enabled = options.hash_reuse_policy == HashReusePolicy::Fast;
    let producer_error: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

    std::thread::scope(|scope| -> Result<(), ScanEngineError> {
        // Producer: the only database reader of this group.
        {
            let result_tx = result_tx.clone();
            let producer_error = &producer_error;
            let abort = &abort;
            scope.spawn(move || {
                let mut after_id = 0i64;
                'produce: loop {
                    if cancel.load(Ordering::Relaxed) || abort.load(Ordering::Relaxed) {
                        break;
                    }
                    let entries = match (|| -> Result<Vec<FileEntry>, ScanEngineError> {
                        let connection = database.connection()?;
                        let repository = Repository::new(&connection);
                        Ok(repository.list_pending_files_by_size(
                            scan_id,
                            size,
                            after_id,
                            PageRequest::MAX_PAGE_SIZE,
                        )?)
                    })() {
                        Ok(entries) => entries,
                        Err(error) => {
                            if let Ok(mut slot) = producer_error.lock() {
                                *slot = Some(error.to_string());
                            }
                            break;
                        }
                    };
                    if entries.is_empty() {
                        break;
                    }

                    for entry in entries {
                        if cancel.load(Ordering::Relaxed) || abort.load(Ordering::Relaxed) {
                            break 'produce;
                        }
                        after_id = entry.id;

                        if reuse_enabled {
                            if let (Some(identity), Some(modified_at)) =
                                (entry.file_identity.as_deref(), entry.modified_at)
                            {
                                let cached = (|| -> Result<Option<Blake3Hash>, ScanEngineError> {
                                    let connection = database.connection()?;
                                    let repository = Repository::new(&connection);
                                    Ok(repository.find_reusable_hash(
                                        entry.size,
                                        modified_at,
                                        identity,
                                    )?)
                                })();
                                match cached {
                                    Ok(Some(hash)) => {
                                        let result = HashResult::Hashed {
                                            file_id: entry.id,
                                            path: entry.path,
                                            hash,
                                            bytes_hashed: 0,
                                            reused: true,
                                        };
                                        if result_tx.send(result).is_err() {
                                            break 'produce;
                                        }
                                        continue;
                                    }
                                    Ok(None) => {}
                                    Err(error) => {
                                        if let Ok(mut slot) = producer_error.lock() {
                                            *slot = Some(error.to_string());
                                        }
                                        break 'produce;
                                    }
                                }
                            }
                        }

                        let expected = FileSnapshot::from_entry(&entry);
                        if job_tx.send(HashJob { entry, expected }).is_err() {
                            break 'produce;
                        }
                    }
                }
                drop(job_tx);
            });
        }

        // Workers: hash only, never touch SQLite.
        for _ in 0..workers {
            let job_rx = &job_rx;
            let result_tx = result_tx.clone();
            let abort = &abort;
            let buffer_size = options.hash_buffer_size;
            scope.spawn(move || {
                let mut buffer = vec![0u8; buffer_size];
                loop {
                    let job = {
                        let receiver = match job_rx.lock() {
                            Ok(receiver) => receiver,
                            Err(_) => break,
                        };
                        receiver.recv()
                    };
                    let Ok(job) = job else {
                        break;
                    };
                    if abort.load(Ordering::Relaxed) {
                        continue;
                    }

                    let result = match hash_engine::hash_file_verified(
                        Path::new(&job.entry.path),
                        &job.expected,
                        &mut buffer,
                    ) {
                        Ok(VerifiedHash::Hashed { hash, bytes_hashed }) => HashResult::Hashed {
                            file_id: job.entry.id,
                            path: job.entry.path,
                            hash,
                            bytes_hashed,
                            reused: false,
                        },
                        Ok(VerifiedHash::Unstable { reason }) => HashResult::Unstable {
                            file_id: job.entry.id,
                            path: job.entry.path,
                            reason,
                        },
                        Err(error) => HashResult::Failed {
                            file_id: job.entry.id,
                            path: job.entry.path,
                            message: error.to_string(),
                        },
                    };
                    if result_tx.send(result).is_err() {
                        break;
                    }
                }
            });
        }
        drop(result_tx);

        // Single writer: persists every result in batches.
        let mut apply_error: Option<ScanEngineError> = None;
        let mut writer_busy = Duration::ZERO;
        for result in result_rx {
            let path = result.path().to_string();
            if apply_error.is_none() {
                let started = Instant::now();
                let applied = apply_hash_result(
                    database,
                    scan_id,
                    result,
                    progress,
                    updates,
                    options.batch_size,
                );
                writer_busy += started.elapsed();
                if let Err(error) = applied {
                    // Stop producing but keep draining so no thread blocks.
                    abort.store(true, Ordering::Relaxed);
                    apply_error = Some(error);
                }
            }
            reporter.report(progress, Some(Path::new(&path)), false);
        }
        timings.writer_busy_ms += millis(writer_busy);

        match apply_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    })?;

    if let Some(message) = producer_error.lock().ok().and_then(|mut slot| slot.take()) {
        return Err(ScanEngineError::TaskStart(format!(
            "hashing producer failed: {message}"
        )));
    }
    Ok(())
}

fn flush_hash_updates(
    database: &Database,
    updates: &mut Vec<FileHashUpdate>,
) -> Result<(), ScanEngineError> {
    if updates.is_empty() {
        return Ok(());
    }
    let connection = database.connection()?;
    let repository = Repository::new(&connection);
    repository.update_file_hashes(updates)?;
    drop(connection);
    updates.clear();
    Ok(())
}

// -------------------------------------------------------------------------
// Persistence helpers
// -------------------------------------------------------------------------

fn flush_batch(
    database: &Database,
    scan_id: i64,
    buffer: &mut Vec<NewFileEntry>,
    progress: &mut ScanProgress,
) -> Result<(), ScanEngineError> {
    if buffer.is_empty() {
        return Ok(());
    }
    let connection = database.connection()?;
    let repository = Repository::new(&connection);
    let inserted = repository.insert_files_batch(scan_id, buffer, buffer.len())?;
    drop(connection);

    progress.files_saved += inserted as u64;
    buffer.clear();
    Ok(())
}

fn persist_counters(
    database: &Database,
    scan_id: i64,
    progress: &ScanProgress,
) -> Result<(), ScanEngineError> {
    let connection = database.connection()?;
    let repository = Repository::new(&connection);
    repository.update_scan_counters(
        scan_id,
        progress.files_saved,
        progress.errors,
        progress.bytes_discovered,
    )?;
    Ok(())
}

fn set_status(
    database: &Database,
    scan_id: i64,
    status: ScanStatus,
    completed_at: Option<i64>,
) -> Result<(), ScanEngineError> {
    let connection = database.connection()?;
    let repository = Repository::new(&connection);
    repository.set_scan_status(scan_id, status, completed_at)?;
    Ok(())
}

fn record_error(
    database: &Database,
    scan_id: i64,
    path: &str,
    code: &str,
    message: &str,
) -> Result<(), ScanEngineError> {
    let connection = database.connection()?;
    let repository = Repository::new(&connection);
    repository.record_scan_error(&NewScanError {
        scan_id,
        path: path.to_string(),
        error_code: code.to_string(),
        error_message: message.to_string(),
        occurred_at: now_unix_timestamp(),
    })?;
    Ok(())
}

// -------------------------------------------------------------------------
// Small helpers
// -------------------------------------------------------------------------

fn is_excluded(path: &Path, excluded_keys: &[String]) -> bool {
    if excluded_keys.is_empty() {
        return false;
    }
    let key = comparison_key(&path.to_string_lossy());
    excluded_keys
        .iter()
        .any(|excluded| is_ancestor_or_same(excluded, &key))
}

fn io_error_code(error: &std::io::Error) -> String {
    match error.raw_os_error() {
        Some(code) => format!("os_error_{code}"),
        None => format!("io_{:?}", error.kind()).to_lowercase(),
    }
}

/// Approximate heap footprint of one buffered metadata row. Used only to bound
/// the buffer; exact allocator sizes are not needed.
fn approximate_entry_bytes(
    path: &str,
    name: &str,
    extension: Option<&str>,
    identity: Option<&str>,
) -> usize {
    std::mem::size_of::<NewFileEntry>()
        + path.len()
        + name.len()
        + extension.map(str::len).unwrap_or(0)
        + identity.map(str::len).unwrap_or(0)
}

struct ProgressReporter<'a> {
    on_progress: &'a mut dyn FnMut(&ScanProgress),
    throttle: Duration,
    last_emit: Option<Instant>,
}

impl ProgressReporter<'_> {
    /// Emits a snapshot when `force` is set or the throttle window elapsed.
    /// The current path is copied only when an event is actually emitted.
    fn report(&mut self, progress: &ScanProgress, current_path: Option<&Path>, force: bool) {
        let due = match self.last_emit {
            None => true,
            Some(last) => last.elapsed() >= self.throttle,
        };
        if !force && !due {
            return;
        }
        let mut snapshot = progress.clone();
        snapshot.current_path = current_path.map(|path| {
            strip_extended_length_prefix(path)
                .to_string_lossy()
                .to_string()
        });
        (self.on_progress)(&snapshot);
        self.last_emit = Some(Instant::now());
    }
}
