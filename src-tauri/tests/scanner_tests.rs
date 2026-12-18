//! Integration tests for the directory scanner.
//!
//! Every test builds its own temporary directory tree and a temporary SQLite
//! database; no real user file is touched or modified.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use duplicate_hunter_pro_lib::database::Database;
use duplicate_hunter_pro_lib::database::repository::{PageRequest, Repository};
use duplicate_hunter_pro_lib::models::scan::{ScanConfig, ScanProgress, ScanStatus};
use duplicate_hunter_pro_lib::scanner::runner::{ScanOptions, ScanOutcome, run_scan};
use tempfile::TempDir;

/// Owns the temporary database. Field order matters: the database is dropped
/// before the directory.
struct TestContext {
    database: Database,
    _directory: TempDir,
}

fn test_context() -> TestContext {
    let directory = tempfile::tempdir().expect("create temp directory");
    let database =
        Database::open(directory.path().join("scanner-test.sqlite3")).expect("open test database");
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

fn session_status(context: &TestContext, scan_id: i64) -> ScanStatus {
    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    repository
        .get_scan_session(scan_id)
        .expect("get session")
        .expect("session exists")
        .status
}

fn count_rows(context: &TestContext, table: &str, scan_id: i64) -> u64 {
    let connection = context.database.connection().expect("lock database");
    let sql = format!("SELECT COUNT(*) FROM {table} WHERE scan_id = ?1");
    let count: i64 = connection
        .query_row(&sql, [scan_id], |row| row.get(0))
        .expect("count rows");
    u64::try_from(count).expect("non-negative count")
}

fn run(
    context: &TestContext,
    scan_id: i64,
    config: &ScanConfig,
    cancel: &AtomicBool,
    batch_size: usize,
    on_progress: &mut dyn FnMut(&ScanProgress),
) -> ScanOutcome {
    let options = ScanOptions {
        batch_size,
        progress_throttle: Duration::ZERO,
        hash_buffer_size: 64 * 1024,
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
    .expect("scan must not fail")
}

// -------------------------------------------------------------------------
// Discovery
// -------------------------------------------------------------------------

#[test]
fn discovers_files_with_metadata() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    fs::write(scan_dir.path().join("alpha.txt"), b"hello").expect("write alpha");
    fs::write(scan_dir.path().join("beta.bin"), vec![0u8; 100]).expect("write beta");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let mut events = Vec::new();
    let outcome = run(
        &context,
        scan_id,
        &config,
        &AtomicBool::new(false),
        10,
        &mut |progress| {
            events.push(progress.clone());
        },
    );

    assert_eq!(outcome.files_discovered, 2);
    assert_eq!(outcome.files_saved, 2);
    assert_eq!(outcome.errors, 0);
    assert!(!outcome.cancelled);
    assert_eq!(count_rows(&context, "files", scan_id), 2);
    assert_eq!(session_status(&context, scan_id), ScanStatus::Completed);
    assert_eq!(
        events.first().expect("first event").status,
        ScanStatus::Running
    );
    assert_eq!(
        events.last().expect("last event").status,
        ScanStatus::Completed
    );

    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let page = repository
        .query_files_by_size(scan_id, 5, PageRequest::default())
        .expect("query by size");
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].name, "alpha.txt");
    assert_eq!(page.items[0].extension.as_deref(), Some("txt"));
    assert!(page.items[0].modified_at.is_some());
    assert!(page.items[0].created_at.is_some());
}

#[test]
fn walks_nested_directories() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let deep = scan_dir.path().join("a").join("b").join("c");
    fs::create_dir_all(&deep).expect("create nested");
    fs::write(scan_dir.path().join("root.txt"), b"1").expect("root file");
    fs::write(scan_dir.path().join("a").join("one.txt"), b"22").expect("level a");
    fs::write(scan_dir.path().join("a").join("b").join("two.txt"), b"333").expect("level b");
    fs::write(deep.join("three.txt"), b"4444").expect("level c");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run(
        &context,
        scan_id,
        &config,
        &AtomicBool::new(false),
        3,
        &mut |_| {},
    );

    assert_eq!(outcome.files_saved, 4);
    assert!(outcome.directories_visited >= 4, "root + a + b + c");
    assert_eq!(count_rows(&context, "files", scan_id), 4);
}

#[test]
fn scans_multiple_roots() {
    let context = test_context();
    let first = tempfile::tempdir().expect("first root");
    let second = tempfile::tempdir().expect("second root");
    fs::write(first.path().join("one.txt"), b"one").expect("first file");
    fs::write(second.path().join("two.txt"), b"two").expect("second file");

    let config = config_for(&[first.path().to_path_buf(), second.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run(
        &context,
        scan_id,
        &config,
        &AtomicBool::new(false),
        10,
        &mut |_| {},
    );

    assert_eq!(outcome.files_saved, 2);
    assert_eq!(count_rows(&context, "files", scan_id), 2);
}

#[test]
fn respects_include_subfolders_option() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let nested = scan_dir.path().join("nested");
    fs::create_dir_all(&nested).expect("create nested");
    fs::write(scan_dir.path().join("top.txt"), b"top").expect("top file");
    fs::write(nested.join("inner.txt"), b"inner").expect("inner file");

    let mut config = config_for(&[scan_dir.path().to_path_buf()]);
    config.include_subfolders = false;
    let scan_id = create_session(&context, &config);
    let outcome = run(
        &context,
        scan_id,
        &config,
        &AtomicBool::new(false),
        10,
        &mut |_| {},
    );

    assert_eq!(outcome.files_saved, 1);
    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let page = repository
        .query_files_by_size(scan_id, 3, PageRequest::default())
        .expect("query");
    assert_eq!(page.items[0].name, "top.txt");
}

#[test]
fn skips_excluded_directories() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let excluded = scan_dir.path().join("excluded");
    fs::create_dir_all(&excluded).expect("create excluded");
    fs::write(scan_dir.path().join("keep.txt"), b"keep").expect("keep file");
    fs::write(excluded.join("skip.txt"), b"skip").expect("skip file");

    let mut config = config_for(&[scan_dir.path().to_path_buf()]);
    config.excluded_paths = vec![excluded.display().to_string()];
    let scan_id = create_session(&context, &config);
    let outcome = run(
        &context,
        scan_id,
        &config,
        &AtomicBool::new(false),
        10,
        &mut |_| {},
    );

    assert_eq!(outcome.files_saved, 1);
    assert_eq!(count_rows(&context, "files", scan_id), 1);
}

#[test]
fn handles_unicode_names() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let unicode_dir = scan_dir.path().join("مجلد");
    fs::create_dir_all(&unicode_dir).expect("create unicode dir");
    fs::write(unicode_dir.join("ملف عربي.txt"), b"content").expect("unicode file");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run(
        &context,
        scan_id,
        &config,
        &AtomicBool::new(false),
        10,
        &mut |_| {},
    );

    assert_eq!(outcome.files_saved, 1);
    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let page = repository
        .query_files_by_size(scan_id, 7, PageRequest::default())
        .expect("query");
    assert!(
        page.items[0].path.contains("مجلد"),
        "path: {}",
        page.items[0].path
    );
    assert_eq!(page.items[0].name, "ملف عربي.txt");
}

#[test]
fn handles_empty_directories_and_empty_files() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    fs::create_dir_all(scan_dir.path().join("empty-one")).expect("empty dir 1");
    fs::create_dir_all(scan_dir.path().join("empty-two")).expect("empty dir 2");
    fs::write(scan_dir.path().join("zero.txt"), b"").expect("empty file");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run(
        &context,
        scan_id,
        &config,
        &AtomicBool::new(false),
        10,
        &mut |_| {},
    );

    assert_eq!(outcome.files_saved, 1, "the empty file is a real file");
    assert_eq!(outcome.errors, 0);
    assert!(outcome.directories_visited >= 3);
    assert_eq!(session_status(&context, scan_id), ScanStatus::Completed);
}

#[test]
fn applies_size_filters() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    fs::write(scan_dir.path().join("small.txt"), b"ab").expect("small");
    fs::write(scan_dir.path().join("large.txt"), vec![0u8; 50]).expect("large");

    let mut config = config_for(&[scan_dir.path().to_path_buf()]);
    config.min_file_size = Some(10);
    let scan_id = create_session(&context, &config);
    let outcome = run(
        &context,
        scan_id,
        &config,
        &AtomicBool::new(false),
        10,
        &mut |_| {},
    );

    assert_eq!(outcome.files_saved, 1);
    assert_eq!(outcome.files_skipped, 1);
}

// -------------------------------------------------------------------------
// Error resilience
// -------------------------------------------------------------------------

#[cfg(windows)]
#[test]
fn records_inaccessible_directories() {
    use std::process::Command;

    struct AclGuard {
        path: PathBuf,
        username: String,
    }
    impl Drop for AclGuard {
        fn drop(&mut self) {
            let _ = Command::new("icacls")
                .arg(&self.path)
                .arg("/remove:d")
                .arg(&self.username)
                .output();
        }
    }

    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let locked = scan_dir.path().join("locked");
    fs::create_dir_all(&locked).expect("create locked");
    fs::write(locked.join("secret.txt"), b"x").expect("write secret");

    let username = std::env::var("USERNAME").expect("username");
    let denied = Command::new("icacls")
        .arg(&locked)
        .arg("/deny")
        .arg(format!("{username}:(OI)(CI)F"))
        .output()
        .expect("run icacls");
    assert!(denied.status.success(), "icacls deny failed");
    let guard = AclGuard {
        path: locked.clone(),
        username,
    };

    let still_readable = fs::read_dir(&locked).is_ok();
    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run(
        &context,
        scan_id,
        &config,
        &AtomicBool::new(false),
        10,
        &mut |_| {},
    );
    drop(guard);

    if still_readable {
        // Deny ACE did not take effect (e.g. elevated process): not reproducible.
        return;
    }
    assert!(
        outcome.errors >= 1,
        "inaccessible directory must be reported"
    );
    assert_eq!(count_rows(&context, "scan_errors", scan_id), outcome.errors);
    assert_eq!(
        session_status(&context, scan_id),
        ScanStatus::Completed,
        "a permission error must not fail the whole scan"
    );
}

#[test]
fn completes_scan_when_files_are_deleted_mid_traversal() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    for index in 0..8 {
        fs::write(scan_dir.path().join(format!("file-{index}.txt")), b"data").expect("write file");
    }

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);

    let callbacks = std::cell::Cell::new(0u32);
    let dir = scan_dir.path().to_path_buf();
    let mut on_progress = |_progress: &ScanProgress| {
        let seen = callbacks.get() + 1;
        callbacks.set(seen);
        if seen == 2 {
            // Delete every file while the walker is still traversing.
            for index in 0..8 {
                let _ = fs::remove_file(dir.join(format!("file-{index}.txt")));
            }
        }
    };
    let outcome = run(
        &context,
        scan_id,
        &config,
        &AtomicBool::new(false),
        1,
        &mut on_progress,
    );

    // Deletion races with the walker's own metadata reads: depending on the
    // timing, vanished files are either reported as errors or never yielded.
    // What must always hold: the scan completes, nothing is corrupted, and
    // every recorded error is persisted. The error branch itself is covered
    // deterministically by `records_inaccessible_directories`.
    assert_eq!(
        session_status(&context, scan_id),
        ScanStatus::Completed,
        "vanished files must not fail the scan"
    );
    assert_eq!(count_rows(&context, "scan_errors", scan_id), outcome.errors);
    assert!(outcome.files_saved <= 8);
}

// -------------------------------------------------------------------------
// Cancellation and lifecycle
// -------------------------------------------------------------------------

#[test]
fn cancellation_stops_scan_and_keeps_saved_batches() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    for index in 0..50 {
        fs::write(
            scan_dir.path().join(format!("file-{index:02}.txt")),
            b"data",
        )
        .expect("write file");
    }

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let cancel = AtomicBool::new(false);
    let callbacks = std::cell::Cell::new(0u32);
    let mut on_progress = |_progress: &ScanProgress| {
        let seen = callbacks.get() + 1;
        callbacks.set(seen);
        if seen >= 3 {
            cancel.store(true, Ordering::SeqCst);
        }
    };
    let outcome = run(&context, scan_id, &config, &cancel, 1, &mut on_progress);

    assert!(outcome.cancelled);
    assert!(outcome.files_saved >= 1, "completed batches are kept");
    assert!(outcome.files_saved < 50);
    assert_eq!(
        session_status(&context, scan_id),
        ScanStatus::Cancelled,
        "a cancelled scan is never reported as completed"
    );
    assert_eq!(count_rows(&context, "files", scan_id), outcome.files_saved);
}

#[test]
fn persists_files_in_batches_with_session_counters() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    for index in 0..25 {
        fs::write(
            scan_dir.path().join(format!("batch-{index:02}.bin")),
            vec![7u8; 4],
        )
        .expect("write file");
    }

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run(
        &context,
        scan_id,
        &config,
        &AtomicBool::new(false),
        10,
        &mut |_| {},
    );

    assert_eq!(outcome.files_saved, 25);
    assert_eq!(count_rows(&context, "files", scan_id), 25);

    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let session = repository
        .get_scan_session(scan_id)
        .expect("get session")
        .expect("session exists");
    assert_eq!(session.files_scanned, 25);
    assert_eq!(session.total_bytes, 25 * 4);
    assert_eq!(session.errors_count, 0);
    assert!(session.completed_at.is_some());
}

// -------------------------------------------------------------------------
// Safety
// -------------------------------------------------------------------------

#[test]
fn does_not_modify_source_files() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let file = scan_dir.path().join("keep.txt");
    fs::write(&file, b"original content").expect("write file");
    let before_content = fs::read(&file).expect("read before");
    let before_modified = fs::metadata(&file)
        .expect("metadata before")
        .modified()
        .expect("mtime before");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let _outcome = run(
        &context,
        scan_id,
        &config,
        &AtomicBool::new(false),
        10,
        &mut |_| {},
    );

    assert_eq!(fs::read(&file).expect("read after"), before_content);
    assert_eq!(
        fs::metadata(&file)
            .expect("metadata after")
            .modified()
            .expect("mtime after"),
        before_modified
    );
}

// -------------------------------------------------------------------------
// Benchmark (manual)
// -------------------------------------------------------------------------

#[test]
#[ignore = "benchmark: run with `cargo test --test scanner_tests -- --ignored --nocapture`"]
fn benchmark_scan_throughput() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let mut created = 0usize;
    for directory in 0..20 {
        let path = scan_dir.path().join(format!("dir-{directory:02}"));
        fs::create_dir_all(&path).expect("create dir");
        for file in 0..100 {
            fs::write(path.join(format!("file-{file:03}.bin")), vec![0u8; 1024])
                .expect("write file");
            created += 1;
        }
    }

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let options = ScanOptions {
        batch_size: 1_000,
        progress_throttle: Duration::from_millis(200),
        hash_buffer_size: 1024 * 1024,
        ..ScanOptions::default()
    };
    let start = std::time::Instant::now();
    let outcome = run_scan(
        &context.database,
        scan_id,
        &config,
        &AtomicBool::new(false),
        &options,
        &mut |_| {},
    )
    .expect("benchmark scan");
    let elapsed = start.elapsed();

    println!(
        "benchmark: {} files in {:?} = {:.0} files/s",
        outcome.files_saved,
        elapsed,
        outcome.files_saved as f64 / elapsed.as_secs_f64()
    );
    assert_eq!(outcome.files_saved as usize, created);
}
