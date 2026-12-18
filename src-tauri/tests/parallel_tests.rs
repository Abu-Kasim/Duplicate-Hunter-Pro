//! Phase 2D concurrency tests for the bounded parallel hashing pipeline.
//!
//! Every test uses temporary directories and a temporary SQLite database.
//! A test finishing at all is also a no-deadlock assertion: every run must
//! return and every worker must terminate.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use duplicate_hunter_pro_lib::database::Database;
use duplicate_hunter_pro_lib::database::repository::{PageRequest, Repository};
use duplicate_hunter_pro_lib::models::scan::{ScanConfig, ScanProgress, ScanStatus};
use duplicate_hunter_pro_lib::scanner::runner::{
    ScanEngineError, ScanOptions, ScanOutcome, run_scan,
};
use tempfile::TempDir;

struct TestContext {
    database: Database,
    _directory: TempDir,
}

fn test_context() -> TestContext {
    let directory = tempfile::tempdir().expect("create temp directory");
    let database =
        Database::open(directory.path().join("parallel-test.sqlite3")).expect("open database");
    TestContext {
        database,
        _directory: directory,
    }
}

fn config_for(roots: &[PathBuf]) -> ScanConfig {
    ScanConfig {
        roots: roots
            .iter()
            .map(|path| path.display().to_string())
            .collect(),
        excluded_paths: Vec::new(),
        min_file_size: None,
        max_file_size: None,
        follow_symlinks: false,
        include_subfolders: true,
    }
}

fn create_session(context: &TestContext, config: &ScanConfig) -> i64 {
    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    repository
        .create_scan_session(config, 1_700_000_000)
        .expect("create session")
        .id
}

fn with_repository<T>(context: &TestContext, action: impl FnOnce(&Repository<'_>) -> T) -> T {
    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    action(&repository)
}

fn run_workers(
    context: &TestContext,
    scan_id: i64,
    config: &ScanConfig,
    workers: usize,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(&ScanProgress),
) -> Result<ScanOutcome, ScanEngineError> {
    let options = ScanOptions {
        batch_size: 10,
        progress_throttle: Duration::ZERO,
        hash_buffer_size: 8192,
        hash_workers: workers,
        ..ScanOptions::default()
    };
    run_scan(
        &context.database,
        scan_id,
        config,
        cancel,
        &options,
        on_progress,
    )
}

fn run_workers_ok(
    context: &TestContext,
    scan_id: i64,
    config: &ScanConfig,
    workers: usize,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(&ScanProgress),
) -> ScanOutcome {
    run_workers(context, scan_id, config, workers, cancel, on_progress).expect("scan must not fail")
}

fn session_status(context: &TestContext, scan_id: i64) -> ScanStatus {
    with_repository(context, |repository| {
        repository
            .get_scan_session(scan_id)
            .expect("get session")
            .expect("session exists")
            .status
    })
}

fn count_rows(context: &TestContext, table: &str, scan_id: i64) -> u64 {
    let connection = context.database.connection().expect("lock database");
    let sql = format!("SELECT COUNT(*) FROM {table} WHERE scan_id = ?1");
    let count: i64 = connection
        .query_row(&sql, [scan_id], |row| row.get(0))
        .expect("count");
    u64::try_from(count).expect("non-negative")
}

/// Hash -> sorted member paths, for comparing two scans of the same tree.
fn group_signature(context: &TestContext, scan_id: i64) -> Vec<(String, Vec<String>)> {
    with_repository(context, |repository| {
        let groups = repository
            .get_duplicate_groups(scan_id, PageRequest::new(1, 100).expect("valid"))
            .expect("list groups");
        let mut signature = Vec::new();
        for group in groups.items {
            let mut files: Vec<String> = repository
                .list_group_files(group.id)
                .expect("group files")
                .into_iter()
                .map(|file| file.path)
                .collect();
            files.sort();
            signature.push((group.hash.to_hex(), files));
        }
        signature.sort();
        signature
    })
}

// -------------------------------------------------------------------------
// Correctness
// -------------------------------------------------------------------------

#[test]
fn parallel_scan_matches_sequential_results() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content_a = vec![1u8; 500];
    let content_b = vec![2u8; 500];
    fs::write(scan_dir.path().join("a1.bin"), &content_a).expect("a1");
    fs::write(scan_dir.path().join("a2.bin"), &content_a).expect("a2");
    fs::write(scan_dir.path().join("b1.bin"), &content_b).expect("b1");
    fs::write(scan_dir.path().join("b2.bin"), &content_b).expect("b2");
    fs::write(scan_dir.path().join("b3.bin"), &content_b).expect("b3");
    let config = config_for(&[scan_dir.path().to_path_buf()]);

    let sequential_session = create_session(&context, &config);
    let sequential = run_workers_ok(
        &context,
        sequential_session,
        &config,
        1,
        &AtomicBool::new(false),
        &mut |_| {},
    );

    let parallel_session = create_session(&context, &config);
    let parallel = run_workers_ok(
        &context,
        parallel_session,
        &config,
        4,
        &AtomicBool::new(false),
        &mut |_| {},
    );

    assert_eq!(sequential.files_hashed, parallel.files_hashed);
    assert_eq!(sequential.duplicate_groups, parallel.duplicate_groups);
    assert_eq!(
        group_signature(&context, sequential_session),
        group_signature(&context, parallel_session)
    );
    assert_eq!(
        session_status(&context, parallel_session),
        ScanStatus::Completed
    );
}

#[test]
fn hardlink_aliases_are_collapsed_with_parallel_workers() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let original = scan_dir.path().join("original.bin");
    let alias = scan_dir.path().join("alias.bin");
    let copy = scan_dir.path().join("copy.bin");
    let content = vec![8u8; 1024];
    fs::write(&original, &content).expect("original");
    fs::hard_link(&original, &alias).expect("hardlink");
    fs::write(&copy, &content).expect("copy");
    let config = config_for(&[scan_dir.path().to_path_buf()]);

    let scan_id = create_session(&context, &config);
    let outcome = run_workers_ok(
        &context,
        scan_id,
        &config,
        4,
        &AtomicBool::new(false),
        &mut |_| {},
    );

    assert_eq!(outcome.files_skipped, 1);
    assert_eq!(outcome.duplicate_groups, 1);
    let summary = with_repository(&context, |repository| {
        repository
            .summarize_duplicate_groups(scan_id)
            .expect("summary")
    });
    assert_eq!(summary.duplicate_files, 2);
    assert_eq!(summary.recoverable_bytes, content.len() as u64);
}

// -------------------------------------------------------------------------
// Cancellation
// -------------------------------------------------------------------------

#[test]
fn cancellation_stops_workers_and_writer() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    for index in 0..40 {
        fs::write(
            scan_dir.path().join(format!("file-{index:02}.bin")),
            vec![7u8; 512 * 1024],
        )
        .expect("write");
    }
    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);

    let cancel = AtomicBool::new(false);
    let mut on_progress = |progress: &ScanProgress| {
        if progress.files_hashed >= 1 || progress.files_reused >= 1 {
            cancel.store(true, Ordering::SeqCst);
        }
    };
    let outcome = run_workers_ok(&context, scan_id, &config, 4, &cancel, &mut on_progress);

    assert!(outcome.cancelled);
    assert_eq!(session_status(&context, scan_id), ScanStatus::Cancelled);
    assert!(
        count_rows(&context, "duplicate_groups", scan_id) == 0,
        "no groups from incomplete processing"
    );
    let persisted: i64 = {
        let connection = context.database.connection().expect("lock database");
        connection
            .query_row(
                "SELECT COUNT(*) FROM files WHERE scan_id = ?1 AND blake3_hash IS NOT NULL",
                [scan_id],
                |row| row.get(0),
            )
            .expect("count persisted")
    };
    assert!(persisted >= 1, "completed hashes are persisted");
}

#[test]
fn cancellation_with_queued_jobs_terminates() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    for index in 0..80 {
        fs::write(
            scan_dir.path().join(format!("queued-{index:03}.bin")),
            vec![3u8; 256 * 1024],
        )
        .expect("write");
    }
    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);

    // Cancel on the very first hashing event: the queues are still full.
    let cancel = AtomicBool::new(false);
    let mut on_progress = |progress: &ScanProgress| {
        if progress.files_hashed >= 1 {
            cancel.store(true, Ordering::SeqCst);
        }
    };
    let outcome = run_workers_ok(&context, scan_id, &config, 8, &cancel, &mut on_progress);

    assert!(outcome.cancelled);
    assert_eq!(session_status(&context, scan_id), ScanStatus::Cancelled);
}

// -------------------------------------------------------------------------
// Worker-side failures
// -------------------------------------------------------------------------

#[test]
fn deleted_files_during_parallel_hashing_are_recorded() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let mut paths = Vec::new();
    for index in 0..40 {
        let path = scan_dir.path().join(format!("gone-{index:02}.bin"));
        fs::write(&path, vec![5u8; 512 * 1024]).expect("write");
        paths.push(path);
    }
    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);

    let deleted = std::cell::Cell::new(false);
    let mut on_progress = |progress: &ScanProgress| {
        if progress.files_hashed >= 1 && !deleted.get() {
            deleted.set(true);
            for path in &paths {
                let _ = fs::remove_file(path);
            }
        }
    };
    let outcome = run_workers_ok(
        &context,
        scan_id,
        &config,
        4,
        &AtomicBool::new(false),
        &mut on_progress,
    );

    assert_eq!(session_status(&context, scan_id), ScanStatus::Completed);
    assert!(outcome.hashing_errors >= 1, "vanished files are reported");
    assert_eq!(count_rows(&context, "scan_errors", scan_id), outcome.errors);
}

#[test]
fn modified_files_during_parallel_hashing_are_rejected() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let mut paths = Vec::new();
    // Large enough that workers are still busy when the first result is
    // applied, so the modification is observed deterministically.
    for index in 0..40 {
        let path = scan_dir.path().join(format!("changing-{index:02}.bin"));
        fs::write(&path, vec![9u8; 1024 * 1024]).expect("write");
        paths.push(path);
    }
    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);

    let modified = std::cell::Cell::new(false);
    let mut on_progress = |progress: &ScanProgress| {
        if progress.files_hashed >= 1 && !modified.get() {
            modified.set(true);
            for path in &paths {
                use std::io::Write;
                if let Ok(mut handle) = fs::OpenOptions::new().append(true).open(path) {
                    let _ = handle.write_all(b"changed");
                }
            }
        }
    };
    let outcome = run_workers_ok(
        &context,
        scan_id,
        &config,
        4,
        &AtomicBool::new(false),
        &mut on_progress,
    );

    assert!(outcome.hashing_errors >= 1, "changed files are rejected");
    let connection = context.database.connection().expect("lock database");
    let unstable: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM scan_errors WHERE scan_id = ?1 AND error_code = 'file_changed_during_hashing'",
            [scan_id],
            |row| row.get(0),
        )
        .expect("count unstable");
    assert!(unstable >= 1);
}

#[test]
fn database_write_failure_is_handled_without_deadlock() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    for index in 0..30 {
        fs::write(
            scan_dir.path().join(format!("db-{index:02}.bin")),
            vec![2u8; 4096],
        )
        .expect("write");
    }
    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);

    // Inject a write failure at the SQLite level.
    {
        let connection = context.database.connection().expect("lock database");
        connection
            .execute_batch(
                "CREATE TRIGGER fail_hash_update BEFORE UPDATE OF blake3_hash ON files
                 BEGIN SELECT RAISE(ABORT, 'injected write failure'); END;",
            )
            .expect("create trigger");
    }

    let result = run_workers(
        &context,
        scan_id,
        &config,
        4,
        &AtomicBool::new(false),
        &mut |_| {},
    );

    assert!(result.is_err(), "the write failure must surface");
    assert_eq!(session_status(&context, scan_id), ScanStatus::Failed);
}

#[test]
fn invalid_worker_counts_are_rejected() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    fs::write(scan_dir.path().join("x.bin"), b"x").expect("write");
    let config = config_for(&[scan_dir.path().to_path_buf()]);

    for workers in [0usize, 9] {
        let scan_id = create_session(&context, &config);
        let options = ScanOptions {
            hash_workers: workers,
            ..ScanOptions::default()
        };
        let result = run_scan(
            &context.database,
            scan_id,
            &config,
            &AtomicBool::new(false),
            &options,
            &mut |_| {},
        );
        assert!(
            matches!(result, Err(ScanEngineError::InvalidOptions(_))),
            "workers={workers} must be rejected"
        );
    }
}
