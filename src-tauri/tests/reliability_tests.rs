//! Phase 2C tests: crash recovery and incremental scanning.
//!
//! Every test uses temporary directories and a temporary SQLite database.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use duplicate_hunter_pro_lib::database::Database;
use duplicate_hunter_pro_lib::database::repository::{PageRequest, Repository};
use duplicate_hunter_pro_lib::models::hash::Blake3Hash;
use duplicate_hunter_pro_lib::models::operations::{
    NewQuarantineItem, OperationType, QuarantineStatus,
};
use duplicate_hunter_pro_lib::models::scan::{
    FileScanStatus, NewFileEntry, NewScanError, ScanConfig, ScanProgress, ScanStatus,
};
use duplicate_hunter_pro_lib::models::settings::HashReusePolicy;
use duplicate_hunter_pro_lib::scanner::runner::{ScanOptions, ScanOutcome, run_scan};
use tempfile::TempDir;

const T0: i64 = 1_700_000_000;

struct TestContext {
    database: Database,
    _directory: TempDir,
}

fn test_context() -> TestContext {
    let directory = tempfile::tempdir().expect("create temp directory");
    let database =
        Database::open(directory.path().join("reliability-test.sqlite3")).expect("open database");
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
        .create_scan_session(config, T0)
        .expect("create session")
        .id
}

fn with_repository<T>(context: &TestContext, action: impl FnOnce(&Repository<'_>) -> T) -> T {
    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    action(&repository)
}

fn hashed_file(path: &str, size: u64) -> NewFileEntry {
    let name = path.rsplit('\\').next().unwrap_or(path).to_string();
    NewFileEntry {
        path: path.to_string(),
        name,
        extension: Some("bin".to_string()),
        size,
        modified_at: Some(T0),
        created_at: Some(T0),
        blake3_hash: Some(Blake3Hash::from_bytes([0x42; 32])),
        file_identity: Some("00000001:0000000000000001".to_string()),
        scan_status: FileScanStatus::Hashed,
    }
}

fn run_with(
    context: &TestContext,
    scan_id: i64,
    config: &ScanConfig,
    policy: HashReusePolicy,
    batch_byte_limit: usize,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(&ScanProgress),
) -> ScanOutcome {
    let options = ScanOptions {
        batch_size: 10,
        batch_byte_limit,
        progress_throttle: Duration::ZERO,
        hash_buffer_size: 4096,
        hash_reuse_policy: policy,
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

fn run_policy(
    context: &TestContext,
    scan_id: i64,
    config: &ScanConfig,
    policy: HashReusePolicy,
) -> ScanOutcome {
    run_with(
        context,
        scan_id,
        config,
        policy,
        ScanOptions::default().batch_byte_limit,
        &AtomicBool::new(false),
        &mut |_| {},
    )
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

fn count_files(context: &TestContext, scan_id: i64) -> u64 {
    let connection = context.database.connection().expect("lock database");
    let count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM files WHERE scan_id = ?1",
            [scan_id],
            |row| row.get(0),
        )
        .expect("count files");
    u64::try_from(count).expect("non-negative")
}

// -------------------------------------------------------------------------
// Crash recovery
// -------------------------------------------------------------------------

#[test]
fn interrupted_session_is_recovered_after_reopen() {
    let directory = tempfile::tempdir().expect("temp directory");
    let path = directory.path().join("crash.sqlite3");
    let scan_id;
    let hash = Blake3Hash::from_bytes([0x24; 32]);

    // Simulated application shutdown while a scan was running: the session
    // stays `running`, with committed files, hashes and a duplicate group.
    {
        let database = Database::open(&path).expect("open database");
        let connection = database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let session = repository
            .create_scan_session(&config_for(&[PathBuf::from(r"C:\data")]), T0)
            .expect("create session");
        scan_id = session.id;
        repository
            .set_scan_status(scan_id, ScanStatus::Running, None)
            .expect("mark running");
        let file_id = repository
            .insert_file(scan_id, &hashed_file(r"C:\data\a.bin", 8))
            .expect("insert file");
        repository
            .create_duplicate_group_with_members(scan_id, hash, 8, &[file_id])
            .expect("create group");
        repository
            .record_scan_error(&NewScanError {
                scan_id,
                path: r"C:\data\locked".to_string(),
                error_code: "permission_denied".to_string(),
                error_message: "access denied".to_string(),
                occurred_at: T0 + 5,
            })
            .expect("record error");
        // No final status is written: the process "died" here.
    }

    let reopened = Database::open(&path).expect("reopen database");
    let connection = reopened.connection().expect("lock database");
    let repository = Repository::new(&connection);

    let recovered = repository
        .fail_interrupted_scans(T0 + 100)
        .expect("recover interrupted scans");
    assert_eq!(recovered, 1);

    let session = repository
        .get_scan_session(scan_id)
        .expect("get session")
        .expect("session exists");
    assert_eq!(session.status, ScanStatus::Failed, "never completed");
    assert_eq!(session.completed_at, Some(T0 + 100));

    // Committed work is preserved.
    let files: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM files WHERE scan_id = ?1",
            [scan_id],
            |row| row.get(0),
        )
        .expect("count files");
    assert_eq!(files, 1);
    let groups: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM duplicate_groups WHERE scan_id = ?1",
            [scan_id],
            |row| row.get(0),
        )
        .expect("count groups");
    assert_eq!(groups, 1);
    let stored_hash: Vec<u8> = connection
        .query_row(
            "SELECT blake3_hash FROM files WHERE scan_id = ?1",
            [scan_id],
            |row| row.get(0),
        )
        .expect("hash kept");
    assert_eq!(stored_hash.len(), 32);

    let interruption_rows: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM scan_errors WHERE scan_id = ?1 AND error_code = 'scan_interrupted'",
            [scan_id],
            |row| row.get(0),
        )
        .expect("count interruption rows");
    assert_eq!(interruption_rows, 1);

    // Idempotent: a second recovery changes nothing.
    assert_eq!(
        repository
            .fail_interrupted_scans(T0 + 200)
            .expect("second recovery"),
        0
    );
    let errors_after: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM scan_errors WHERE scan_id = ?1",
            [scan_id],
            |row| row.get(0),
        )
        .expect("count errors");
    assert_eq!(errors_after, 2, "one permission error + one interruption");
}

#[test]
fn recovery_only_touches_unfinished_sessions() {
    let context = test_context();
    let config = config_for(&[PathBuf::from(r"C:\data")]);

    let completed = create_session(&context, &config);
    let pending = create_session(&context, &config);
    with_repository(&context, |repository| {
        repository
            .set_scan_status(completed, ScanStatus::Completed, Some(T0 + 10))
            .expect("complete");
    });

    let recovered = with_repository(&context, |repository| {
        repository
            .fail_interrupted_scans(T0 + 100)
            .expect("recover")
    });
    assert_eq!(recovered, 1);
    assert_eq!(session_status(&context, completed), ScanStatus::Completed);
    assert_eq!(session_status(&context, pending), ScanStatus::Failed);
}

// -------------------------------------------------------------------------
// Incremental scanning
// -------------------------------------------------------------------------

#[test]
fn fast_mode_reuses_hashes_of_unchanged_files() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![5u8; 1024];
    fs::write(scan_dir.path().join("one.bin"), &content).expect("one");
    fs::write(scan_dir.path().join("two.bin"), &content).expect("two");
    let config = config_for(&[scan_dir.path().to_path_buf()]);

    let first = create_session(&context, &config);
    let first_outcome = run_policy(&context, first, &config, HashReusePolicy::Conservative);
    assert_eq!(first_outcome.files_hashed, 2);
    assert_eq!(first_outcome.files_reused, 0);

    let second = create_session(&context, &config);
    let second_outcome = run_policy(&context, second, &config, HashReusePolicy::Fast);
    assert_eq!(second_outcome.files_reused, 2, "unchanged files are reused");
    assert_eq!(second_outcome.files_hashed, 0);
    assert_eq!(
        second_outcome.duplicate_groups, 1,
        "reused hashes still group"
    );

    // Conservative mode never reuses.
    let third = create_session(&context, &config);
    let third_outcome = run_policy(&context, third, &config, HashReusePolicy::Conservative);
    assert_eq!(third_outcome.files_reused, 0);
    assert_eq!(third_outcome.files_hashed, 2);
}

#[test]
fn modified_file_invalidates_cached_hash() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let one = scan_dir.path().join("one.bin");
    let two = scan_dir.path().join("two.bin");
    let three = scan_dir.path().join("three.bin");
    fs::write(&one, vec![1u8; 1024]).expect("one");
    fs::write(&two, vec![1u8; 1024]).expect("two");
    fs::write(&three, vec![1u8; 1024]).expect("three");
    let config = config_for(&[scan_dir.path().to_path_buf()]);

    let first = create_session(&context, &config);
    run_policy(&context, first, &config, HashReusePolicy::Conservative);

    // Modification timestamps are persisted with one-second resolution, so
    // wait for the next second before modifying (documented fast-mode
    // limitation: a change within the same second is not detected).
    std::thread::sleep(Duration::from_millis(1_100));
    // Same size, different content: only the modification time reveals it.
    fs::write(&one, vec![2u8; 1024]).expect("modify one");

    let second = create_session(&context, &config);
    let outcome = run_policy(&context, second, &config, HashReusePolicy::Fast);
    assert_eq!(outcome.files_reused, 2, "the untouched files are reused");
    assert_eq!(outcome.files_hashed, 1, "the changed file is rehashed");
}

#[test]
fn renamed_file_reuses_identity_in_fast_mode_only() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let one = scan_dir.path().join("one.bin");
    let two = scan_dir.path().join("two.bin");
    let renamed = scan_dir.path().join("renamed.bin");
    fs::write(&one, vec![9u8; 512]).expect("one");
    fs::write(&two, vec![9u8; 512]).expect("two");
    let config = config_for(&[scan_dir.path().to_path_buf()]);

    let first = create_session(&context, &config);
    run_policy(&context, first, &config, HashReusePolicy::Conservative);

    fs::rename(&two, &renamed).expect("rename");

    let fast = create_session(&context, &config);
    let fast_outcome = run_policy(&context, fast, &config, HashReusePolicy::Fast);
    assert_eq!(
        fast_outcome.files_reused, 2,
        "identity + size + mtime match after rename"
    );
    assert_eq!(fast_outcome.files_hashed, 0);

    let conservative = create_session(&context, &config);
    let conservative_outcome = run_policy(
        &context,
        conservative,
        &config,
        HashReusePolicy::Conservative,
    );
    assert_eq!(conservative_outcome.files_reused, 0);
    assert_eq!(conservative_outcome.files_hashed, 2);
}

#[test]
fn deleted_file_is_not_reused() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let one = scan_dir.path().join("one.bin");
    let two = scan_dir.path().join("two.bin");
    fs::write(&one, vec![3u8; 256]).expect("one");
    fs::write(&two, vec![3u8; 256]).expect("two");
    let config = config_for(&[scan_dir.path().to_path_buf()]);

    let first = create_session(&context, &config);
    run_policy(&context, first, &config, HashReusePolicy::Conservative);

    fs::remove_file(&two).expect("delete two");

    let second = create_session(&context, &config);
    let outcome = run_policy(&context, second, &config, HashReusePolicy::Fast);
    // A lone file is a singleton size group: nothing to hash or reuse.
    assert_eq!(outcome.files_reused, 0);
    assert_eq!(outcome.files_hashed, 0);
    assert_eq!(outcome.duplicate_groups, 0);
    assert_eq!(session_status(&context, second), ScanStatus::Completed);
}

#[test]
fn hardlink_alias_is_never_reused_as_a_duplicate() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let original = scan_dir.path().join("original.bin");
    let alias = scan_dir.path().join("alias.bin");
    let copy = scan_dir.path().join("copy.bin");
    let content = vec![6u8; 2048];
    fs::write(&original, &content).expect("original");
    fs::hard_link(&original, &alias).expect("hardlink");
    fs::write(&copy, &content).expect("copy");
    let config = config_for(&[scan_dir.path().to_path_buf()]);

    let first = create_session(&context, &config);
    let first_outcome = run_policy(&context, first, &config, HashReusePolicy::Conservative);
    assert_eq!(first_outcome.files_skipped, 1);

    let second = create_session(&context, &config);
    let second_outcome = run_policy(&context, second, &config, HashReusePolicy::Fast);
    assert_eq!(
        second_outcome.files_skipped, 1,
        "the alias is skipped again"
    );
    assert_eq!(
        second_outcome.files_reused, 2,
        "original and copy are reused"
    );

    let summary = with_repository(&context, |repository| {
        repository
            .summarize_duplicate_groups(second)
            .expect("summarize")
    });
    assert_eq!(summary.groups, 1);
    assert_eq!(
        summary.recoverable_bytes,
        content.len() as u64,
        "a hardlink never adds recoverable space"
    );
}

#[test]
fn cancellation_during_incremental_scan_keeps_reused_hashes() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    for index in 0..12 {
        fs::write(
            scan_dir.path().join(format!("file-{index:02}.bin")),
            vec![4u8; 512],
        )
        .expect("write");
    }
    let config = config_for(&[scan_dir.path().to_path_buf()]);

    let first = create_session(&context, &config);
    run_policy(&context, first, &config, HashReusePolicy::Conservative);

    let second = create_session(&context, &config);
    let cancel = AtomicBool::new(false);
    let mut on_progress = |progress: &ScanProgress| {
        if progress.files_reused >= 2 {
            cancel.store(true, Ordering::SeqCst);
        }
    };
    let outcome = run_with(
        &context,
        second,
        &config,
        HashReusePolicy::Fast,
        ScanOptions::default().batch_byte_limit,
        &cancel,
        &mut on_progress,
    );

    assert!(outcome.cancelled);
    assert_eq!(session_status(&context, second), ScanStatus::Cancelled);
    let persisted: i64 = {
        let connection = context.database.connection().expect("lock database");
        connection
            .query_row(
                "SELECT COUNT(*) FROM files WHERE scan_id = ?1 AND blake3_hash IS NOT NULL",
                [second],
                |row| row.get(0),
            )
            .expect("count persisted")
    };
    assert!(
        persisted >= 2,
        "reused hashes are persisted before cancellation"
    );
}

// -------------------------------------------------------------------------
// Memory bounds and large groups
// -------------------------------------------------------------------------

#[test]
fn tiny_byte_budget_still_persists_everything() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let long_name = "a".repeat(120);
    for index in 0..30 {
        fs::write(
            scan_dir.path().join(format!("{long_name}-{index:02}.bin")),
            b"x",
        )
        .expect("write");
    }
    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);

    // 512-byte budget with 120+ char paths forces a flush every few files.
    let outcome = run_with(
        &context,
        scan_id,
        &config,
        HashReusePolicy::Conservative,
        512,
        &AtomicBool::new(false),
        &mut |_| {},
    );

    assert_eq!(outcome.files_saved, 30);
    assert_eq!(count_files(&context, scan_id), 30);
    assert_eq!(session_status(&context, scan_id), ScanStatus::Completed);
}

#[test]
fn large_candidate_group_is_grouped_without_loading_it_in_memory() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = b"same content for all files";
    for index in 0..300 {
        fs::write(
            scan_dir.path().join(format!("copy-{index:03}.bin")),
            content,
        )
        .expect("write");
    }
    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run_policy(&context, scan_id, &config, HashReusePolicy::Conservative);

    assert_eq!(outcome.files_hashed, 300);
    assert_eq!(outcome.duplicate_groups, 1);

    let summary = with_repository(&context, |repository| {
        repository
            .summarize_duplicate_groups(scan_id)
            .expect("summary")
    });
    assert_eq!(summary.duplicate_files, 300);
    assert_eq!(summary.recoverable_bytes, 299 * content.len() as u64);
}

#[test]
fn repeated_scans_of_the_same_tree_are_consistent() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    for index in 0..10u8 {
        fs::write(
            scan_dir.path().join(format!("file-{index}.bin")),
            vec![index % 3; 512],
        )
        .expect("write");
    }
    let config = config_for(&[scan_dir.path().to_path_buf()]);

    let mut signatures = Vec::new();
    for _ in 0..3 {
        let scan_id = create_session(&context, &config);
        run_policy(&context, scan_id, &config, HashReusePolicy::Conservative);
        let signature = with_repository(&context, |repository| {
            let groups = repository
                .get_duplicate_groups(scan_id, PageRequest::new(1, 100).expect("valid"))
                .expect("groups");
            let mut entries = Vec::new();
            for group in groups.items {
                let mut files: Vec<String> = repository
                    .list_group_files(group.id)
                    .expect("group files")
                    .into_iter()
                    .map(|file| file.path)
                    .collect();
                files.sort();
                entries.push((group.hash.to_hex(), files));
            }
            entries.sort();
            entries
        });
        signatures.push(signature);
    }

    assert_eq!(signatures[0], signatures[1], "second scan differs");
    assert_eq!(signatures[1], signatures[2], "third scan differs");
}

// -------------------------------------------------------------------------
// Phase 3H: database backup and restore
// -------------------------------------------------------------------------

#[test]
fn database_backup_and_restore_preserves_every_record() {
    let directory = tempfile::tempdir().expect("temp dir");
    let path = directory.path().join("app.sqlite3");
    let backup_path = directory.path().join("backup.sqlite3");

    let scan_id;
    let item_id;
    {
        let database = Database::open(&path).expect("open database");
        let connection = database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let session = repository
            .create_scan_session(&config_for(&[std::path::PathBuf::from(r"C:\data")]), T0)
            .expect("session");
        scan_id = session.id;
        repository
            .insert_file(
                scan_id,
                &NewFileEntry::pending(r"C:\data\a.bin", "a.bin", 10),
            )
            .expect("file");
        let operation = repository
            .create_operation(OperationType::Quarantine, T0, None)
            .expect("operation");
        item_id = repository
            .create_quarantine_item(&NewQuarantineItem {
                operation_id: operation.id,
                original_path: r"C:\data\a.bin".to_string(),
                quarantine_path: r"C:\data\quarantine\a.bin".to_string(),
                file_hash: None,
                file_size: 10,
                quarantined_at: T0,
                status: QuarantineStatus::Quarantined,
            })
            .expect("item")
            .id;

        // Online backup including WAL content.
        connection
            .execute("VACUUM INTO ?1", [backup_path.display().to_string()])
            .expect("backup");
        assert!(backup_path.exists());
    }

    // Restore while the application is closed: replace the database and
    // remove stale WAL/SHM side files.
    for suffix in ["-wal", "-shm"] {
        let side = std::path::PathBuf::from(format!("{}{suffix}", path.display()));
        let _ = fs::remove_file(side);
    }
    fs::remove_file(&path).expect("remove current database");
    fs::copy(&backup_path, &path).expect("restore backup");

    let reopened = Database::open(&path).expect("reopen restored database");
    let connection = reopened.connection().expect("lock database");
    let repository = Repository::new(&connection);
    assert!(
        repository
            .get_scan_session(scan_id)
            .expect("session")
            .is_some()
    );
    let item = repository
        .get_quarantine_item(item_id)
        .expect("item")
        .expect("item exists");
    assert_eq!(item.status, QuarantineStatus::Quarantined);
    let integrity: String = connection
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .expect("integrity");
    assert_eq!(integrity, "ok");
}
