//! Phase 3B integration tests for the quarantine engine.
//!
//! Real files are moved on the local NTFS volume inside temporary
//! directories; no user file is touched.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use duplicate_hunter_pro_lib::database::Database;
use duplicate_hunter_pro_lib::database::repository::{PageRequest, Repository};
use duplicate_hunter_pro_lib::file_manager::purge::purge_quarantine_items;
use duplicate_hunter_pro_lib::file_manager::quarantine::{
    quarantine_files, recover_interrupted_operations, restore_quarantine_items,
};
use duplicate_hunter_pro_lib::models::operations::{
    NewQuarantineItem, OperationStatus, OperationType, QuarantineStatus,
};
use duplicate_hunter_pro_lib::models::scan::ScanConfig;
use duplicate_hunter_pro_lib::scanner::runner::{ScanOptions, run_scan};
use tempfile::TempDir;

struct TestContext {
    database: Database,
    directory: TempDir,
}

impl TestContext {
    fn quarantine_dir(&self) -> PathBuf {
        self.directory.path().join("quarantine")
    }
}

fn test_context() -> TestContext {
    let directory = tempfile::tempdir().expect("temp dir");
    let database =
        Database::open(directory.path().join("quarantine-test.sqlite3")).expect("open database");
    TestContext {
        database,
        directory,
    }
}

fn config_for(root: &Path) -> ScanConfig {
    ScanConfig {
        roots: vec![root.display().to_string()],
        excluded_paths: Vec::new(),
        min_file_size: None,
        max_file_size: None,
        follow_symlinks: false,
        include_subfolders: true,
    }
}

/// Scans a directory so file rows and hashes exist in the database.
fn scan_directory(context: &TestContext, scan_dir: &Path) -> i64 {
    let config = config_for(scan_dir);
    let scan_id = {
        let connection = context.database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        repository
            .create_scan_session(&config, 1_700_000_000)
            .expect("create session")
            .id
    };
    run_scan(
        &context.database,
        scan_id,
        &config,
        &AtomicBool::new(false),
        &ScanOptions::default(),
        &mut |_| {},
    )
    .expect("scan");
    scan_id
}

fn file_id_by_name(context: &TestContext, scan_id: i64, size: u64, name: &str) -> i64 {
    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let page = repository
        .query_files_by_size(scan_id, size, PageRequest::new(1, 100).expect("valid"))
        .expect("query");
    page.items
        .into_iter()
        .find(|file| file.name == name)
        .unwrap_or_else(|| panic!("file {name} not found"))
        .id
}

fn write_pair(scan_dir: &Path, content: &[u8]) -> (PathBuf, PathBuf) {
    let first = scan_dir.join("first.bin");
    let second = scan_dir.join("second.bin");
    fs::write(&first, content).expect("write first");
    fs::write(&second, content).expect("write second");
    (first, second)
}

// -------------------------------------------------------------------------
// Quarantine
// -------------------------------------------------------------------------

#[test]
fn quarantine_moves_the_file_and_records_the_operation() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![1u8; 4096];
    let (first, _second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");

    let outcome = quarantine_files(&context.database, &context.quarantine_dir(), &[file_id])
        .expect("quarantine");

    assert_eq!(outcome.quarantined.len(), 1);
    assert!(outcome.failed.is_empty(), "failures: {:?}", outcome.failed);
    assert!(!first.exists(), "the original was moved away");

    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let item = repository
        .get_quarantine_item(outcome.quarantined[0])
        .expect("get item")
        .expect("item exists");
    assert_eq!(item.status, QuarantineStatus::Quarantined);
    assert_eq!(item.original_path, first.display().to_string());
    assert!(Path::new(&item.quarantine_path).exists());
    assert_eq!(fs::read(&item.quarantine_path).expect("read"), content);

    let operation = repository
        .get_operation(outcome.operation_id)
        .expect("get operation")
        .expect("operation exists");
    assert_eq!(operation.status, OperationStatus::Completed);
    assert!(operation.completed_at.is_some());
}

#[test]
fn refuses_a_file_that_changed_since_the_scan() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![2u8; 4096];
    let (first, _second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");

    fs::write(&first, vec![3u8; 8192]).expect("modify file");

    let outcome = quarantine_files(&context.database, &context.quarantine_dir(), &[file_id])
        .expect("quarantine");
    assert!(outcome.quarantined.is_empty());
    assert_eq!(outcome.failed.len(), 1);
    assert!(first.exists(), "a changed file is never moved");
}

#[test]
fn refuses_the_last_copy_of_a_hash() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![4u8; 4096];
    let (first, second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let first_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");
    let second_id = file_id_by_name(&context, scan_id, content.len() as u64, "second.bin");

    let outcome = quarantine_files(
        &context.database,
        &context.quarantine_dir(),
        &[first_id, second_id],
    )
    .expect("quarantine");

    assert!(outcome.quarantined.is_empty());
    assert_eq!(outcome.failed.len(), 2);
    assert!(first.exists() && second.exists(), "at least one copy stays");
}

#[cfg(windows)]
#[test]
fn refuses_a_locked_file() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![5u8; 4096];
    let (first, _second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");

    // Hold an exclusive handle from another process.
    let script = format!(
        "$f=[IO.File]::Open('{}','Open','Read','None'); Start-Sleep -Seconds 8",
        first.display()
    );
    let mut locker: Child = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn locker");

    // Wait until the exclusive lock is actually held (no fixed sleep).
    let mut locked = false;
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(250));
        if fs::File::open(&first).is_err() {
            locked = true;
            break;
        }
    }
    assert!(locked, "the locker process did not lock the file in time");

    let outcome = quarantine_files(&context.database, &context.quarantine_dir(), &[file_id])
        .expect("quarantine");
    let _ = locker.kill();
    let _ = locker.wait();

    assert!(outcome.quarantined.is_empty(), "a locked file cannot move");
    assert_eq!(outcome.failed.len(), 1);
    assert!(first.exists(), "the locked source is untouched");
}

#[test]
fn unicode_paths_roundtrip_through_quarantine() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let unicode_dir = scan_dir.path().join("مجلد عربي");
    fs::create_dir_all(&unicode_dir).expect("create dir");
    let content = vec![6u8; 2048];
    let first = unicode_dir.join("ملف أول.bin");
    let second = unicode_dir.join("ملف ثانٍ.bin");
    fs::write(&first, &content).expect("first");
    fs::write(&second, &content).expect("second");
    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "ملف أول.bin");

    let outcome = quarantine_files(&context.database, &context.quarantine_dir(), &[file_id])
        .expect("quarantine");
    assert_eq!(outcome.quarantined.len(), 1);
    assert!(!first.exists());

    let restored = restore_quarantine_items(
        &context.database,
        &context.quarantine_dir(),
        &outcome.quarantined,
    )
    .expect("restore");
    assert_eq!(restored.restored.len(), 1, "failed: {:?}", restored.failed);
    assert!(first.exists(), "unicode original path restored");
    assert_eq!(fs::read(&first).expect("read"), content);
}

// -------------------------------------------------------------------------
// Restore
// -------------------------------------------------------------------------

#[test]
fn restore_returns_the_file_and_refuses_to_overwrite() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![7u8; 4096];
    let (first, _second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");

    let outcome = quarantine_files(&context.database, &context.quarantine_dir(), &[file_id])
        .expect("quarantine");
    let item_id = outcome.quarantined[0];

    // Someone recreates the original path: restore must refuse.
    fs::write(&first, b"new occupant").expect("occupant");
    let blocked =
        restore_quarantine_items(&context.database, &context.quarantine_dir(), &[item_id])
            .expect("restore");
    assert!(blocked.restored.is_empty());
    assert_eq!(blocked.failed.len(), 1);
    assert_eq!(fs::read(&first).expect("read"), b"new occupant");

    // Remove the occupant: restore succeeds and the content is intact.
    fs::remove_file(&first).expect("remove occupant");
    let restored =
        restore_quarantine_items(&context.database, &context.quarantine_dir(), &[item_id])
            .expect("restore");
    assert_eq!(restored.restored.len(), 1);
    assert_eq!(fs::read(&first).expect("read"), content);

    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let item = repository
        .get_quarantine_item(item_id)
        .expect("get")
        .expect("exists");
    assert_eq!(item.status, QuarantineStatus::Restored);
    assert!(item.restored_at.is_some());

    // Nothing was permanently deleted: the quarantine folder is empty.
    let remaining = fs::read_dir(context.quarantine_dir())
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(remaining, 0);
}

#[test]
fn restore_refuses_a_corrupted_quarantine_copy() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![8u8; 4096];
    let (first, _second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");

    let outcome = quarantine_files(&context.database, &context.quarantine_dir(), &[file_id])
        .expect("quarantine");
    let item_id = outcome.quarantined[0];

    let item = {
        let connection = context.database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        repository
            .get_quarantine_item(item_id)
            .expect("get")
            .expect("exists")
    };
    fs::write(&item.quarantine_path, b"tampered").expect("tamper");

    let restored =
        restore_quarantine_items(&context.database, &context.quarantine_dir(), &[item_id])
            .expect("restore");
    assert!(restored.restored.is_empty());
    assert_eq!(restored.failed.len(), 1);
    assert!(!first.exists());
}

// -------------------------------------------------------------------------
// Crash recovery
// -------------------------------------------------------------------------

/// Creates an unfinished operation with one quarantine item and returns
/// `(operation_id, item_id)`.
fn seed_unfinished_operation(
    context: &TestContext,
    original: &Path,
    quarantine: &Path,
) -> (i64, i64) {
    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let operation = repository
        .create_operation(OperationType::Quarantine, 1_700_000_000, None)
        .expect("create operation");
    let item = repository
        .create_quarantine_item(&NewQuarantineItem {
            operation_id: operation.id,
            original_path: original.display().to_string(),
            quarantine_path: quarantine.display().to_string(),
            file_hash: None,
            file_size: 4,
            quarantined_at: 1_700_000_000,
            status: QuarantineStatus::Quarantined,
        })
        .expect("create item");
    (operation.id, item.id)
}

#[test]
fn recovery_completes_a_move_that_finished_before_the_crash() {
    let context = test_context();
    let original = context.directory.path().join("original.bin");
    let quarantined = context.directory.path().join("moved.bin");
    fs::write(&quarantined, b"data").expect("quarantine copy");

    let (operation_id, item_id) = seed_unfinished_operation(&context, &original, &quarantined);

    let report = recover_interrupted_operations(&context.database).expect("recover");
    assert_eq!(report.operations, 1);
    assert_eq!(report.completed, 1);

    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let operation = repository
        .get_operation(operation_id)
        .expect("get")
        .expect("exists");
    assert_eq!(operation.status, OperationStatus::Completed);
    let item = repository
        .get_quarantine_item(item_id)
        .expect("get")
        .expect("exists");
    assert_eq!(item.status, QuarantineStatus::Quarantined);
}

#[test]
fn recovery_marks_ambiguous_states_failed_and_keeps_both_files() {
    let context = test_context();
    let original = context.directory.path().join("original.bin");
    let quarantined = context.directory.path().join("moved.bin");
    fs::write(&original, b"source").expect("source");
    fs::write(&quarantined, b"copy").expect("copy");

    let (operation_id, item_id) = seed_unfinished_operation(&context, &original, &quarantined);

    let report = recover_interrupted_operations(&context.database).expect("recover");
    assert_eq!(report.failed, 1);

    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    assert_eq!(
        repository
            .get_operation(operation_id)
            .expect("get")
            .expect("exists")
            .status,
        OperationStatus::Failed
    );
    assert_eq!(
        repository
            .get_quarantine_item(item_id)
            .expect("get")
            .expect("exists")
            .status,
        QuarantineStatus::Failed
    );
    assert!(
        original.exists() && quarantined.exists(),
        "nothing is deleted"
    );
}

#[test]
fn recovery_is_idempotent() {
    let context = test_context();
    let original = context.directory.path().join("original.bin");
    let quarantined = context.directory.path().join("moved.bin");
    fs::write(&quarantined, b"data").expect("copy");
    let _ = seed_unfinished_operation(&context, &original, &quarantined);

    let first = recover_interrupted_operations(&context.database).expect("first recovery");
    assert_eq!(first.operations, 1);
    let second = recover_interrupted_operations(&context.database).expect("second recovery");
    assert_eq!(second.operations, 0, "nothing left to recover");
}

// -------------------------------------------------------------------------
// Helpers
// -------------------------------------------------------------------------

// -------------------------------------------------------------------------
// Phase 3C: restore hardening and recovery
// -------------------------------------------------------------------------

fn quarantine_one(context: &TestContext, file_id: i64) -> (i64, i64) {
    let outcome = quarantine_files(&context.database, &context.quarantine_dir(), &[file_id])
        .expect("quarantine");
    assert_eq!(
        outcome.quarantined.len(),
        1,
        "failures: {:?}",
        outcome.failed
    );
    (outcome.operation_id, outcome.quarantined[0])
}

fn get_item(
    context: &TestContext,
    item_id: i64,
) -> duplicate_hunter_pro_lib::models::operations::QuarantineItem {
    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    repository
        .get_quarantine_item(item_id)
        .expect("get item")
        .expect("item exists")
}

#[test]
fn partial_restore_keeps_failed_items_in_quarantine() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content_a = vec![1u8; 1024];
    let content_b = vec![2u8; 2048];
    let a1 = scan_dir.path().join("a1.bin");
    let a2 = scan_dir.path().join("a2.bin");
    let b1 = scan_dir.path().join("b1.bin");
    let b2 = scan_dir.path().join("b2.bin");
    fs::write(&a1, &content_a).expect("a1");
    fs::write(&a2, &content_a).expect("a2");
    fs::write(&b1, &content_b).expect("b1");
    fs::write(&b2, &content_b).expect("b2");
    let scan_id = scan_directory(&context, scan_dir.path());
    let a1_id = file_id_by_name(&context, scan_id, content_a.len() as u64, "a1.bin");
    let b1_id = file_id_by_name(&context, scan_id, content_b.len() as u64, "b1.bin");

    let (_, a_item) = quarantine_one(&context, a1_id);
    let (_, b_item) = quarantine_one(&context, b1_id);

    // Corrupt one quarantined copy.
    let b = get_item(&context, b_item);
    fs::write(&b.quarantine_path, b"corrupted").expect("corrupt");

    let outcome = restore_quarantine_items(
        &context.database,
        &context.quarantine_dir(),
        &[a_item, b_item],
    )
    .expect("restore");
    assert_eq!(
        outcome.restored,
        vec![a_item],
        "failed: {:?}",
        outcome.failed
    );
    assert_eq!(outcome.failed.len(), 1);
    assert!(a1.exists(), "the healthy item was restored");
    assert!(!b1.exists(), "the corrupted item stays in quarantine");
    assert!(Path::new(&b.quarantine_path).exists());
}

#[test]
fn restore_operation_is_reconciled_after_a_crash() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![3u8; 1024];
    let (first, _second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");
    let (_, item_id) = quarantine_one(&context, file_id);

    // Simulate a crash during restore: the file was moved back but neither the
    // item nor the operation row was updated.
    let item = get_item(&context, item_id);
    fs::rename(&item.quarantine_path, &first).expect("move back");
    let details = format!("{{\"items\":[{item_id}]}}");
    let operation_id = {
        let connection = context.database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        repository
            .create_operation(OperationType::Restore, 1_700_000_000, Some(&details))
            .expect("create restore operation")
            .id
    };

    let report = recover_interrupted_operations(&context.database).expect("recover");
    assert_eq!(report.operations, 1);
    assert_eq!(report.completed, 1);

    assert_eq!(
        get_item(&context, item_id).status,
        QuarantineStatus::Restored
    );
    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    assert_eq!(
        repository
            .get_operation(operation_id)
            .expect("get")
            .expect("exists")
            .status,
        OperationStatus::Completed
    );
    // Recovery is idempotent.
    drop(connection);
    assert_eq!(
        recover_interrupted_operations(&context.database)
            .expect("second recovery")
            .operations,
        0
    );
}

fn seed_unfinished_operation_with_hash(
    context: &TestContext,
    original: &Path,
    quarantine: &Path,
    hash: Option<duplicate_hunter_pro_lib::models::hash::Blake3Hash>,
    size: u64,
) -> (i64, i64) {
    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let operation = repository
        .create_operation(OperationType::Quarantine, 1_700_000_000, None)
        .expect("create operation");
    let item = repository
        .create_quarantine_item(&NewQuarantineItem {
            operation_id: operation.id,
            original_path: original.display().to_string(),
            quarantine_path: quarantine.display().to_string(),
            file_hash: hash,
            file_size: size,
            quarantined_at: 1_700_000_000,
            status: QuarantineStatus::Quarantined,
        })
        .expect("create item");
    (operation.id, item.id)
}

#[test]
fn recovery_distinguishes_complete_and_partial_quarantine_copies() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![4u8; 2048];
    let (first, second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());

    // Hash recorded by the scan for first.bin.
    let hash = {
        let connection = context.database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        repository
            .query_files_by_size(
                scan_id,
                content.len() as u64,
                PageRequest::new(1, 10).expect("valid"),
            )
            .expect("query")
            .items
            .into_iter()
            .find(|file| file.name == "first.bin")
            .expect("entry")
            .blake3_hash
            .expect("hashed")
    };
    let _ = second;

    // Case 1: a complete copy (hash matches) is kept under its own name.
    let complete = context.directory.path().join("complete.bin");
    fs::copy(&first, &complete).expect("copy");
    let _ = seed_unfinished_operation_with_hash(
        &context,
        &first,
        &complete,
        Some(hash),
        content.len() as u64,
    );
    let report = recover_interrupted_operations(&context.database).expect("recover");
    assert_eq!(report.failed, 1);
    assert!(complete.exists(), "complete copy is not renamed");
    assert!(!PathBuf::from(format!("{}.incomplete", complete.display())).exists());

    // Case 2: a partial copy (hash mismatch) is renamed, never deleted.
    let partial = context.directory.path().join("partial.bin");
    fs::write(&partial, b"only a fragment").expect("partial");
    let wrong_hash = duplicate_hunter_pro_lib::models::hash::Blake3Hash::from_bytes([0xAA; 32]);
    let _ = seed_unfinished_operation_with_hash(
        &context,
        &first,
        &partial,
        Some(wrong_hash),
        b"only a fragment".len() as u64,
    );
    let report = recover_interrupted_operations(&context.database).expect("recover");
    assert_eq!(report.failed, 1);
    assert!(!partial.exists(), "the partial artifact is renamed");
    let incomplete = PathBuf::from(format!("{}.incomplete", partial.display()));
    assert!(
        incomplete.exists(),
        "the partial artifact is kept for review"
    );
    assert!(first.exists(), "the source is untouched");
}

#[test]
fn restore_preserves_the_operation_history() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![5u8; 777];
    let (first, _second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");

    let (_, item_id) = quarantine_one(&context, file_id);
    let restored =
        restore_quarantine_items(&context.database, &context.quarantine_dir(), &[item_id])
            .expect("restore");
    assert_eq!(restored.restored, vec![item_id]);
    assert!(first.exists());

    let connection = context.database.connection().expect("lock database");
    let operations: i64 = connection
        .query_row("SELECT COUNT(*) FROM operations", [], |row| row.get(0))
        .expect("count operations");
    assert_eq!(operations, 2, "quarantine + restore are both logged");
    let items: i64 = connection
        .query_row("SELECT COUNT(*) FROM quarantine_items", [], |row| {
            row.get(0)
        })
        .expect("count items");
    assert_eq!(items, 1, "the quarantine record is kept, not deleted");
}

// -------------------------------------------------------------------------
// Phase 3D: purge
// -------------------------------------------------------------------------

#[test]
fn purge_deletes_only_the_quarantined_copy() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![9u8; 1024];
    let (first, _second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");
    let (_, item_id) = quarantine_one(&context, file_id);
    let item = get_item(&context, item_id);

    // A file recreated at the original path must never be touched.
    fs::write(&first, b"recreated at the original path").expect("recreate");
    // An unregistered file inside the quarantine folder must never be touched.
    let unregistered = context.quarantine_dir().join("unregistered.bin");
    fs::write(&unregistered, b"not in the database").expect("unregistered");

    let outcome = purge_quarantine_items(&context.database, &context.quarantine_dir(), &[item_id])
        .expect("purge");

    assert_eq!(outcome.purged, vec![item_id]);
    assert!(outcome.failed.is_empty(), "failures: {:?}", outcome.failed);
    assert!(
        !Path::new(&item.quarantine_path).exists(),
        "quarantine copy deleted"
    );
    assert!(first.exists(), "the original path is never touched");
    assert!(
        unregistered.exists(),
        "unregistered files are never deleted"
    );
    assert_eq!(get_item(&context, item_id).status, QuarantineStatus::Purged);
}

#[test]
fn purge_refuses_a_corrupted_copy() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![10u8; 1024];
    let (first, _second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");
    let (_, item_id) = quarantine_one(&context, file_id);
    let item = get_item(&context, item_id);

    fs::write(&item.quarantine_path, b"tampered").expect("tamper");

    let outcome = purge_quarantine_items(&context.database, &context.quarantine_dir(), &[item_id])
        .expect("purge");
    assert!(outcome.purged.is_empty());
    assert_eq!(outcome.failed.len(), 1);
    assert!(
        Path::new(&item.quarantine_path).exists(),
        "nothing is deleted"
    );
    assert_eq!(
        get_item(&context, item_id).status,
        QuarantineStatus::Quarantined
    );
    assert!(!first.exists());
}

#[test]
fn purge_refuses_an_item_outside_the_quarantine_folder() {
    let context = test_context();
    fs::create_dir_all(context.quarantine_dir()).expect("quarantine dir");
    let outside = context.directory.path().join("outside.bin");
    fs::write(&outside, b"user data").expect("outside file");

    let item_id = {
        let connection = context.database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let operation = repository
            .create_operation(OperationType::Purge, 1_700_000_000, None)
            .expect("operation");
        repository
            .create_quarantine_item(&NewQuarantineItem {
                operation_id: operation.id,
                original_path: outside.display().to_string(),
                quarantine_path: outside.display().to_string(),
                file_hash: None,
                file_size: 9,
                quarantined_at: 1_700_000_000,
                status: QuarantineStatus::Quarantined,
            })
            .expect("item")
            .id
    };

    let outcome = purge_quarantine_items(&context.database, &context.quarantine_dir(), &[item_id])
        .expect("purge");
    assert!(outcome.purged.is_empty());
    assert_eq!(outcome.failed.len(), 1);
    assert!(
        outside.exists(),
        "a path outside quarantine is never deleted"
    );
}

#[test]
fn purge_refuses_restored_items_and_reports_each_file() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content_a = vec![11u8; 500];
    let content_b = vec![12u8; 600];
    let a1 = scan_dir.path().join("a1.bin");
    let a2 = scan_dir.path().join("a2.bin");
    let b1 = scan_dir.path().join("b1.bin");
    let b2 = scan_dir.path().join("b2.bin");
    fs::write(&a1, &content_a).expect("a1");
    fs::write(&a2, &content_a).expect("a2");
    fs::write(&b1, &content_b).expect("b1");
    fs::write(&b2, &content_b).expect("b2");
    let scan_id = scan_directory(&context, scan_dir.path());
    let a1_id = file_id_by_name(&context, scan_id, content_a.len() as u64, "a1.bin");
    let b1_id = file_id_by_name(&context, scan_id, content_b.len() as u64, "b1.bin");

    let (_, a_item) = quarantine_one(&context, a1_id);
    let (_, b_item) = quarantine_one(&context, b1_id);
    // a is restored (cannot be purged); b is corrupted (cannot be purged).
    let _ = restore_quarantine_items(&context.database, &context.quarantine_dir(), &[a_item])
        .expect("restore");
    let b = get_item(&context, b_item);
    fs::write(&b.quarantine_path, b"corrupted").expect("corrupt");

    let outcome = purge_quarantine_items(
        &context.database,
        &context.quarantine_dir(),
        &[a_item, b_item],
    )
    .expect("purge");
    assert!(outcome.purged.is_empty());
    assert_eq!(outcome.failed.len(), 2, "each file reported independently");
}

#[test]
fn purge_recovery_after_interruption() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![13u8; 800];
    let (first, _second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");
    let (_, item_id) = quarantine_one(&context, file_id);
    let item = get_item(&context, item_id);

    // Simulate a crash after deleting the file but before updating the row.
    let details = format!("{{\"items\":[{item_id}]}}");
    {
        let connection = context.database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        repository
            .create_operation(OperationType::Purge, 1_700_000_000, Some(&details))
            .expect("operation");
    }
    fs::remove_file(&item.quarantine_path).expect("delete copy");

    let report = recover_interrupted_operations(&context.database).expect("recover");
    assert_eq!(report.completed, 1);
    assert_eq!(get_item(&context, item_id).status, QuarantineStatus::Purged);

    // Idempotent.
    assert_eq!(
        recover_interrupted_operations(&context.database)
            .expect("second recovery")
            .operations,
        0
    );
    assert!(!first.exists());
}

#[test]
fn purge_recovery_keeps_an_existing_copy() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![14u8; 800];
    let (_first, _second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");
    let (_, item_id) = quarantine_one(&context, file_id);
    let item = get_item(&context, item_id);

    let details = format!("{{\"items\":[{item_id}]}}");
    {
        let connection = context.database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        repository
            .create_operation(OperationType::Purge, 1_700_000_000, Some(&details))
            .expect("operation");
    }

    let report = recover_interrupted_operations(&context.database).expect("recover");
    assert_eq!(report.failed, 1);
    assert!(
        Path::new(&item.quarantine_path).exists(),
        "the copy is kept"
    );
    assert_eq!(
        get_item(&context, item_id).status,
        QuarantineStatus::Quarantined
    );
}

// -------------------------------------------------------------------------
// Phase 3E: security and reliability audit
// -------------------------------------------------------------------------

use duplicate_hunter_pro_lib::file_manager::handle_ops;
use duplicate_hunter_pro_lib::file_manager::transfer::TransferError;

/// A scratch folder on a second real volume, removed on drop.
struct VolumeScratch {
    path: PathBuf,
}

impl VolumeScratch {
    fn create() -> Option<Self> {
        // Unique per instance: tests run in parallel in one process.
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        for letter in 'D'..='Z' {
            let root = PathBuf::from(format!("{letter}:\\"));
            if fs::metadata(&root).map(|m| m.is_dir()).unwrap_or(false) {
                let path = root.join(format!("dhp-phase3e-{}-{unique}", std::process::id()));
                fs::create_dir_all(&path).ok()?;
                return Some(Self { path });
            }
        }
        None
    }
}

impl Drop for VolumeScratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn cross_volume_move_copies_verifies_then_removes_source() {
    let Some(scratch) = VolumeScratch::create() else {
        println!("no second volume available; cross-volume test skipped");
        return;
    };
    let context = test_context();
    let source = context.directory.path().join("cross-source.bin");
    let content: Vec<u8> = (0..200_000u32).map(|v| (v % 251) as u8).collect();
    fs::write(&source, &content).expect("write source");
    let destination = scratch.path.join("cross-destination.bin");

    // The handle rename hits ERROR_NOT_SAME_DEVICE and switches to the
    // verified copy + handle delete path.
    let opened = handle_ops::open_for_operation(&source).expect("open");
    handle_ops::move_open_file(opened, &destination, &mut [0u8; 64 * 1024], None)
        .expect("cross-volume move");

    assert!(
        !source.exists(),
        "the source is removed only after verification"
    );
    assert_eq!(fs::read(&destination).expect("read"), content);

    // No overwrite across volumes.
    fs::write(&source, b"again").expect("write source again");
    let opened = handle_ops::open_for_operation(&source).expect("open");
    let error = handle_ops::move_open_file(opened, &destination, &mut [0u8; 64 * 1024], None)
        .expect_err("must refuse to overwrite");
    assert!(matches!(error, TransferError::DestinationExists(_)));
    assert!(source.exists());
}

#[test]
fn cross_volume_quarantine_and_restore() {
    let Some(scratch) = VolumeScratch::create() else {
        println!("no second volume available; cross-volume quarantine test skipped");
        return;
    };
    let context = test_context();
    let scan_dir = scratch.path.join("scan");
    fs::create_dir_all(&scan_dir).expect("scan dir");
    let content = vec![21u8; 4096];
    let first = scan_dir.join("first.bin");
    let second = scan_dir.join("second.bin");
    fs::write(&first, &content).expect("first");
    fs::write(&second, &content).expect("second");
    let scan_id = scan_directory(&context, &scan_dir);
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");

    // Files on the second volume, quarantine on the system volume.
    let outcome = quarantine_files(&context.database, &context.quarantine_dir(), &[file_id])
        .expect("quarantine");
    assert_eq!(
        outcome.quarantined.len(),
        1,
        "failures: {:?}",
        outcome.failed
    );
    assert!(!first.exists());
    let item = get_item(&context, outcome.quarantined[0]);
    assert_eq!(fs::read(&item.quarantine_path).expect("read"), content);

    let restored = restore_quarantine_items(
        &context.database,
        &context.quarantine_dir(),
        &outcome.quarantined,
    )
    .expect("restore");
    assert_eq!(restored.restored.len(), 1);
    assert_eq!(fs::read(&first).expect("read restored"), content);
}

#[test]
fn restore_refuses_paths_outside_the_quarantine_folder() {
    let context = test_context();
    fs::create_dir_all(context.quarantine_dir()).expect("quarantine dir");
    let outside = context.directory.path().join("outside-secret.bin");
    fs::write(&outside, b"secret").expect("outside file");
    let target = context.directory.path().join("target.bin");

    let item_id = {
        let connection = context.database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let operation = repository
            .create_operation(OperationType::Restore, 1_700_000_000, None)
            .expect("operation");
        repository
            .create_quarantine_item(&NewQuarantineItem {
                operation_id: operation.id,
                original_path: target.display().to_string(),
                quarantine_path: outside.display().to_string(),
                file_hash: None,
                file_size: 6,
                quarantined_at: 1_700_000_000,
                status: QuarantineStatus::Quarantined,
            })
            .expect("item")
            .id
    };

    let outcome =
        restore_quarantine_items(&context.database, &context.quarantine_dir(), &[item_id])
            .expect("restore");
    assert!(outcome.restored.is_empty());
    assert_eq!(outcome.failed.len(), 1);
    assert!(outside.exists(), "an outside file is never moved");
    assert!(!target.exists());
}

#[test]
fn purge_refuses_dotdot_traversal() {
    let context = test_context();
    let quarantine_dir = context.quarantine_dir();
    fs::create_dir_all(&quarantine_dir).expect("quarantine dir");
    let outside = context.directory.path().join("outside.bin");
    fs::write(&outside, b"keep me").expect("outside");
    let traversal = quarantine_dir.join("..").join("outside.bin");

    let item_id = {
        let connection = context.database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let operation = repository
            .create_operation(OperationType::Purge, 1_700_000_000, None)
            .expect("operation");
        repository
            .create_quarantine_item(&NewQuarantineItem {
                operation_id: operation.id,
                original_path: outside.display().to_string(),
                quarantine_path: traversal.display().to_string(),
                file_hash: None,
                file_size: 7,
                quarantined_at: 1_700_000_000,
                status: QuarantineStatus::Quarantined,
            })
            .expect("item")
            .id
    };

    let outcome =
        purge_quarantine_items(&context.database, &quarantine_dir, &[item_id]).expect("purge");
    assert!(outcome.purged.is_empty());
    assert_eq!(outcome.failed.len(), 1);
    assert!(outside.exists(), "the `..` escape is refused");
}

#[test]
fn full_quarantine_restore_quarantine_purge_cycle() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![31u8; 1024];
    let (first, second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");

    // Quarantine
    let (_, item1) = quarantine_one(&context, file_id);
    assert!(!first.exists());

    // Restore
    let restored = restore_quarantine_items(&context.database, &context.quarantine_dir(), &[item1])
        .expect("restore");
    assert_eq!(restored.restored.len(), 1);
    assert_eq!(fs::read(&first).expect("read"), content);

    // Quarantine again
    let (_, item2) = quarantine_one(&context, file_id);
    assert!(!first.exists());

    // Purge
    let purged = purge_quarantine_items(&context.database, &context.quarantine_dir(), &[item2])
        .expect("purge");
    assert_eq!(purged.purged, vec![item2]);
    assert!(second.exists(), "the kept copy is untouched");

    let connection = context.database.connection().expect("lock database");
    let operations: i64 = connection
        .query_row("SELECT COUNT(*) FROM operations", [], |row| row.get(0))
        .expect("operations");
    assert_eq!(
        operations, 4,
        "quarantine + restore + quarantine + purge are all logged"
    );
    let items: i64 = connection
        .query_row("SELECT COUNT(*) FROM quarantine_items", [], |row| {
            row.get(0)
        })
        .expect("items");
    assert_eq!(items, 2, "audit rows are never removed");
}

#[test]
fn recovery_leaves_a_consistent_database() {
    let context = test_context();

    let original_a = context.directory.path().join("a-original.bin");
    let moved_a = context.directory.path().join("a-moved.bin");
    fs::write(&moved_a, b"data").expect("copy");
    let _ = seed_unfinished_operation(&context, &original_a, &moved_a);

    let original_b = context.directory.path().join("b-original.bin");
    let moved_b = context.directory.path().join("b-moved.bin");
    fs::write(&original_b, b"source").expect("source");
    fs::write(&moved_b, b"copy").expect("copy");
    let _ = seed_unfinished_operation(&context, &original_b, &moved_b);

    let report = recover_interrupted_operations(&context.database).expect("recover");
    assert_eq!(report.operations, 2);
    assert_eq!(report.failed, 1);

    let connection = context.database.connection().expect("lock database");
    let integrity: String = connection
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .expect("integrity");
    assert_eq!(integrity, "ok");
    let foreign_keys: i64 = connection
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })
        .expect("foreign keys");
    assert_eq!(foreign_keys, 0);
}

#[cfg(feature = "test-injection")]
#[test]
fn restore_rolls_back_when_post_move_verification_fails() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![41u8; 1024];
    let (first, _second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(&context, scan_id, content.len() as u64, "first.bin");
    let (_, item_id) = quarantine_one(&context, file_id);
    let item = get_item(&context, item_id);

    duplicate_hunter_pro_lib::file_manager::quarantine::test_injection::fail_next_restore_verification();
    let outcome =
        restore_quarantine_items(&context.database, &context.quarantine_dir(), &[item_id])
            .expect("restore");

    assert!(outcome.restored.is_empty());
    assert_eq!(outcome.failed.len(), 1);
    assert!(!first.exists(), "the unverified file is not left in place");
    assert!(
        Path::new(&item.quarantine_path).exists(),
        "it is moved back to quarantine"
    );
    assert_eq!(
        get_item(&context, item_id).status,
        QuarantineStatus::Quarantined
    );
}

// -------------------------------------------------------------------------
// Phase 3F: handle-based operations
// -------------------------------------------------------------------------

#[cfg(windows)]
#[test]
fn purge_refuses_a_symlink_escape() {
    let context = test_context();
    let quarantine_dir = context.quarantine_dir();
    fs::create_dir_all(&quarantine_dir).expect("quarantine dir");
    let outside = context.directory.path().join("outside.bin");
    fs::write(&outside, b"user data").expect("outside file");
    let link = quarantine_dir.join("escape-link.bin");
    if std::os::windows::fs::symlink_file(&outside, &link).is_err() {
        println!("symlink creation not permitted; test skipped");
        return;
    }

    let item_id = {
        let connection = context.database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let operation = repository
            .create_operation(OperationType::Purge, 1_700_000_000, None)
            .expect("operation");
        repository
            .create_quarantine_item(&NewQuarantineItem {
                operation_id: operation.id,
                original_path: outside.display().to_string(),
                quarantine_path: link.display().to_string(),
                file_hash: None,
                file_size: 9,
                quarantined_at: 1_700_000_000,
                status: QuarantineStatus::Quarantined,
            })
            .expect("item")
            .id
    };

    let outcome =
        purge_quarantine_items(&context.database, &quarantine_dir, &[item_id]).expect("purge");
    assert!(
        outcome.purged.is_empty(),
        "a symlink target outside is refused"
    );
    assert_eq!(outcome.failed.len(), 1);
    assert!(outside.exists(), "the symlink target is never deleted");
}

#[cfg(windows)]
#[test]
fn restore_refuses_a_symlink_escape() {
    let context = test_context();
    let quarantine_dir = context.quarantine_dir();
    fs::create_dir_all(&quarantine_dir).expect("quarantine dir");
    let outside = context.directory.path().join("outside-restore.bin");
    fs::write(&outside, b"user data").expect("outside file");
    let link = quarantine_dir.join("restore-link.bin");
    if std::os::windows::fs::symlink_file(&outside, &link).is_err() {
        println!("symlink creation not permitted; test skipped");
        return;
    }
    let target = context.directory.path().join("target-restore.bin");

    let item_id = {
        let connection = context.database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let operation = repository
            .create_operation(OperationType::Restore, 1_700_000_000, None)
            .expect("operation");
        repository
            .create_quarantine_item(&NewQuarantineItem {
                operation_id: operation.id,
                original_path: target.display().to_string(),
                quarantine_path: link.display().to_string(),
                file_hash: None,
                file_size: 9,
                quarantined_at: 1_700_000_000,
                status: QuarantineStatus::Quarantined,
            })
            .expect("item")
            .id
    };

    let outcome =
        restore_quarantine_items(&context.database, &quarantine_dir, &[item_id]).expect("restore");
    assert!(outcome.restored.is_empty());
    assert_eq!(outcome.failed.len(), 1);
    assert!(outside.exists(), "the symlink target is never moved");
    assert!(!target.exists());
}

// -------------------------------------------------------------------------
// Phase 3G: production readiness audit
// -------------------------------------------------------------------------

#[test]
fn recovery_rejects_a_replacement_at_the_quarantine_path() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![51u8; 512];
    let (_first, second) = write_pair(scan_dir.path(), &content);
    let scan_id = scan_directory(&context, scan_dir.path());
    let _ = second;

    let hash = {
        let connection = context.database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        repository
            .query_files_by_size(
                scan_id,
                content.len() as u64,
                PageRequest::new(1, 10).expect("valid"),
            )
            .expect("query")
            .items
            .into_iter()
            .find(|file| file.name == "first.bin")
            .expect("entry")
            .blake3_hash
            .expect("hashed")
    };

    // Original is gone, and the quarantine path holds a REPLACEMENT file.
    let original = context.directory.path().join("original.bin");
    let quarantine = context.directory.path().join("replacement.bin");
    fs::write(&quarantine, b"different replacement content").expect("replacement");
    let _ = seed_unfinished_operation_with_hash(
        &context,
        &original,
        &quarantine,
        Some(hash),
        content.len() as u64,
    );

    let report = recover_interrupted_operations(&context.database).expect("recover");
    assert_eq!(report.failed, 1, "a replacement is not a completed move");
    assert_eq!(report.completed, 0);
}

#[test]
fn handle_delete_works_on_a_second_volume() {
    let Some(scratch) = VolumeScratch::create() else {
        println!("no second volume available; exFAT delete test skipped");
        return;
    };
    let path = scratch.path.join("delete-me.bin");
    fs::write(&path, b"payload").expect("write");

    let opened = handle_ops::open_for_operation(&path).expect("open");
    opened.delete().expect("delete through the handle");
    assert!(!path.exists(), "deleted (POSIX or fallback-on-close)");
}

#[test]
fn long_paths_are_scanned_quarantined_and_restored() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let mut deep = scan_dir.path().to_path_buf();
    for index in 0..20 {
        deep = deep.join(format!("segment-{index:02}-abcdefghij"));
    }
    fs::create_dir_all(&deep).expect("create deep dirs");

    let content = vec![61u8; 512];
    let first = deep.join("long-file-name-that-adds-more-length.bin");
    let second = deep.join("second-long-file-name-here.bin");
    fs::write(&first, &content).expect("first");
    fs::write(&second, &content).expect("second");
    assert!(first.as_os_str().len() > 260, "path must exceed MAX_PATH");

    let scan_id = scan_directory(&context, scan_dir.path());
    let file_id = file_id_by_name(
        &context,
        scan_id,
        content.len() as u64,
        "long-file-name-that-adds-more-length.bin",
    );
    let (_, item_id) = quarantine_one(&context, file_id);
    assert!(!first.exists());

    let restored =
        restore_quarantine_items(&context.database, &context.quarantine_dir(), &[item_id])
            .expect("restore");
    assert_eq!(restored.restored.len(), 1, "failed: {:?}", restored.failed);
    assert_eq!(fs::read(&first).expect("read"), content);
}
