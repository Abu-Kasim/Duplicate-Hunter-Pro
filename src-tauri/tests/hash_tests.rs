//! Integration tests for BLAKE3 hashing and exact duplicate detection.
//!
//! Every test builds its own temporary directory tree and a temporary SQLite
//! database; no real user file is touched or modified.

use std::cell::Cell;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use duplicate_hunter_pro_lib::database::Database;
use duplicate_hunter_pro_lib::database::repository::{Page, PageRequest, Repository};
use duplicate_hunter_pro_lib::engine::hash_engine::{
    FileSnapshot, VerifiedHash, hash_file_verified,
};
use duplicate_hunter_pro_lib::models::scan::{
    DuplicateGroup, DuplicateSummary, FileEntry, ScanConfig, ScanProgress, ScanStatus,
};
use duplicate_hunter_pro_lib::scanner::runner::{ScanOptions, ScanOutcome, run_scan};
use tempfile::TempDir;

const EMPTY_BLAKE3_HEX: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

/// Owns the temporary database. Field order matters: the database is dropped
/// before the directory.
struct TestContext {
    database: Database,
    _directory: TempDir,
}

fn test_context() -> TestContext {
    let directory = tempfile::tempdir().expect("create temp directory");
    let database =
        Database::open(directory.path().join("hash-test.sqlite3")).expect("open test database");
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

fn run_with(
    context: &TestContext,
    scan_id: i64,
    config: &ScanConfig,
    cancel: &AtomicBool,
    hash_buffer_size: usize,
    on_progress: &mut dyn FnMut(&ScanProgress),
) -> ScanOutcome {
    let options = ScanOptions {
        batch_size: 10,
        progress_throttle: Duration::ZERO,
        hash_buffer_size,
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

fn run(
    context: &TestContext,
    scan_id: i64,
    config: &ScanConfig,
    on_progress: &mut dyn FnMut(&ScanProgress),
) -> ScanOutcome {
    run_with(
        context,
        scan_id,
        config,
        &AtomicBool::new(false),
        4096,
        on_progress,
    )
}

fn with_repository<T>(context: &TestContext, action: impl FnOnce(&Repository<'_>) -> T) -> T {
    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    action(&repository)
}

fn files_of_size(context: &TestContext, scan_id: i64, size: u64) -> Vec<FileEntry> {
    with_repository(context, |repository| {
        let mut all = Vec::new();
        let mut page = 1u32;
        loop {
            let result = repository
                .query_files_by_size(scan_id, size, PageRequest::new(page, 100).expect("valid"))
                .expect("query by size");
            all.extend(result.items);
            if u64::from(page) * u64::from(result.page_size) >= result.total_items {
                break;
            }
            page += 1;
        }
        all
    })
}

fn groups_of(context: &TestContext, scan_id: i64) -> Page<DuplicateGroup> {
    with_repository(context, |repository| {
        repository
            .get_duplicate_groups(scan_id, PageRequest::new(1, 100).expect("valid"))
            .expect("list groups")
    })
}

fn summary_of(context: &TestContext, scan_id: i64) -> DuplicateSummary {
    with_repository(context, |repository| {
        repository
            .summarize_duplicate_groups(scan_id)
            .expect("summarize")
    })
}

fn count_hashed(context: &TestContext, scan_id: i64) -> u64 {
    let connection = context.database.connection().expect("lock database");
    let count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM files WHERE scan_id = ?1 AND blake3_hash IS NOT NULL",
            [scan_id],
            |row| row.get(0),
        )
        .expect("count hashed");
    u64::try_from(count).expect("non-negative")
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

// -------------------------------------------------------------------------
// Exact duplicate detection
// -------------------------------------------------------------------------

#[test]
fn identical_files_with_different_names() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = b"duplicate content";
    fs::write(scan_dir.path().join("first.txt"), content).expect("first");
    fs::write(scan_dir.path().join("second.txt"), content).expect("second");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run(&context, scan_id, &config, &mut |_| {});

    assert_eq!(outcome.files_hashed, 2);
    assert_eq!(outcome.duplicate_groups, 1);

    let files = files_of_size(&context, scan_id, content.len() as u64);
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].blake3_hash, files[1].blake3_hash);
    assert!(files[0].blake3_hash.is_some());

    let groups = groups_of(&context, scan_id);
    assert_eq!(groups.total_items, 1);
    assert_eq!(groups.items[0].files_count, 2);
}

#[test]
fn identical_files_in_different_directories() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let alpha = scan_dir.path().join("alpha");
    let beta = scan_dir.path().join("beta");
    fs::create_dir_all(&alpha).expect("alpha");
    fs::create_dir_all(&beta).expect("beta");
    let content = vec![3u8; 2048];
    fs::write(alpha.join("copy.bin"), &content).expect("alpha file");
    fs::write(beta.join("copy.bin"), &content).expect("beta file");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run(&context, scan_id, &config, &mut |_| {});

    assert_eq!(outcome.duplicate_groups, 1);
    let groups = groups_of(&context, scan_id);
    assert_eq!(groups.items[0].files_count, 2);
}

#[test]
fn same_size_files_with_different_contents_are_not_duplicates() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    fs::write(scan_dir.path().join("a.bin"), b"aaaa").expect("a");
    fs::write(scan_dir.path().join("b.bin"), b"bbbb").expect("b");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run(&context, scan_id, &config, &mut |_| {});

    assert_eq!(outcome.files_discovered, 2);
    assert_eq!(outcome.files_hashed, 2, "both are hashed as candidates");
    assert_eq!(outcome.duplicate_groups, 0, "same size is not proof");

    let files = files_of_size(&context, scan_id, 4);
    assert_ne!(files[0].blake3_hash, files[1].blake3_hash);
}

#[test]
fn empty_files_are_handled_consistently() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    fs::write(scan_dir.path().join("empty-1.txt"), b"").expect("empty 1");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let first_scan = create_session(&context, &config);
    let first = run(&context, first_scan, &config, &mut |_| {});
    assert_eq!(
        first.files_hashed, 0,
        "a singleton size group is never hashed"
    );
    assert_eq!(first.duplicate_groups, 0);

    fs::write(scan_dir.path().join("empty-2.txt"), b"").expect("empty 2");
    let second_scan = create_session(&context, &config);
    let second = run(&context, second_scan, &config, &mut |_| {});
    assert_eq!(second.files_hashed, 2);
    assert_eq!(second.duplicate_groups, 1);

    let files = files_of_size(&context, second_scan, 0);
    assert_eq!(files.len(), 2);
    for file in files {
        assert_eq!(
            file.blake3_hash.expect("hashed empty file").to_hex(),
            EMPTY_BLAKE3_HEX
        );
    }
    assert_eq!(
        summary_of(&context, second_scan).recoverable_bytes,
        0,
        "empty duplicates recover no space"
    );
}

#[test]
fn large_files_stream_with_a_small_buffer() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content: Vec<u8> = (0..4_000_000u32).map(|value| (value % 251) as u8).collect();
    fs::write(scan_dir.path().join("large-1.bin"), &content).expect("large 1");
    fs::write(scan_dir.path().join("large-2.bin"), &content).expect("large 2");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run_with(
        &context,
        scan_id,
        &config,
        &AtomicBool::new(false),
        4096, // tiny buffer forces thousands of read iterations
        &mut |_| {},
    );

    assert_eq!(outcome.files_hashed, 2);
    assert_eq!(outcome.bytes_hashed, 8_000_000);
    assert_eq!(outcome.duplicate_groups, 1);
}

#[test]
fn unicode_filenames_are_hashed() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let unicode_dir = scan_dir.path().join("مجلد");
    fs::create_dir_all(&unicode_dir).expect("unicode dir");
    let content = b"same unicode content";
    fs::write(unicode_dir.join("ملف عربي.txt"), content).expect("file 1");
    fs::write(unicode_dir.join("نسخة ثانية.txt"), content).expect("file 2");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run(&context, scan_id, &config, &mut |_| {});

    assert_eq!(outcome.files_hashed, 2);
    assert_eq!(outcome.duplicate_groups, 1);
    let files = files_of_size(&context, scan_id, content.len() as u64);
    assert!(files.iter().all(|file| file.path.contains("مجلد")));
}

#[test]
fn hash_is_persisted_as_32_byte_blob_and_queryable() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = b"persist me";
    fs::write(scan_dir.path().join("one.bin"), content).expect("one");
    fs::write(scan_dir.path().join("two.bin"), content).expect("two");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    run(&context, scan_id, &config, &mut |_| {});

    let files = files_of_size(&context, scan_id, content.len() as u64);
    let hash = files[0].blake3_hash.expect("stored hash");

    let by_hash = with_repository(&context, |repository| {
        repository
            .query_files_by_hash(scan_id, hash, PageRequest::default())
            .expect("query by hash")
    });
    assert_eq!(by_hash.total_items, 2);

    let connection = context.database.connection().expect("lock database");
    let lengths: Vec<i64> = connection
        .prepare("SELECT length(blake3_hash) FROM files WHERE scan_id = ?1")
        .expect("prepare")
        .query_map([scan_id], |row| row.get(0))
        .expect("query")
        .collect::<Result<_, _>>()
        .expect("collect");
    assert_eq!(lengths, vec![32, 32], "hashes are stored as 32-byte BLOBs");
}

#[test]
fn duplicate_group_membership_matches_hashed_files() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![5u8; 512];
    for index in 0..3 {
        fs::write(scan_dir.path().join(format!("copy-{index}.bin")), &content).expect("copy");
    }

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run(&context, scan_id, &config, &mut |_| {});
    assert_eq!(outcome.duplicate_groups, 1);

    let groups = groups_of(&context, scan_id);
    let group = &groups.items[0];
    assert_eq!(group.files_count, 3);

    let members = with_repository(&context, |repository| {
        repository
            .list_duplicate_group_members(group.id)
            .expect("members")
    });
    let files = with_repository(&context, |repository| {
        repository.list_group_files(group.id).expect("group files")
    });
    assert_eq!(members.len(), 3);
    assert_eq!(files.len(), 3);
    let member_ids: Vec<i64> = members.iter().map(|member| member.file_id).collect();
    let file_ids: Vec<i64> = files.iter().map(|file| file.id).collect();
    assert_eq!(member_ids, file_ids);

    let summary = summary_of(&context, scan_id);
    assert_eq!(summary.groups, 1);
    assert_eq!(summary.duplicate_files, 3);
    assert_eq!(summary.total_bytes, 3 * 512);
    assert_eq!(summary.recoverable_bytes, 2 * 512);
}

#[test]
fn hardlinks_are_not_counted_as_duplicates() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let content = vec![8u8; 1024];
    let original = scan_dir.path().join("original.bin");
    let alias = scan_dir.path().join("alias.bin");
    let copy = scan_dir.path().join("copy.bin");
    fs::write(&original, &content).expect("original");
    fs::hard_link(&original, &alias).expect("hardlink");
    fs::write(&copy, &content).expect("copy");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run(&context, scan_id, &config, &mut |_| {});

    assert_eq!(outcome.duplicate_groups, 1);
    assert_eq!(outcome.files_skipped, 1, "the hardlink alias is skipped");

    let groups = groups_of(&context, scan_id);
    assert_eq!(groups.items[0].files_count, 2, "alias is not a member");
    assert_eq!(
        summary_of(&context, scan_id).recoverable_bytes,
        content.len() as u64,
        "a hardlink never adds recoverable space"
    );

    let connection = context.database.connection().expect("lock database");
    let skipped: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM files WHERE scan_id = ?1 AND scan_status = 'skipped'",
            [scan_id],
            |row| row.get(0),
        )
        .expect("count skipped");
    assert_eq!(skipped, 1);
}

// -------------------------------------------------------------------------
// Stability, errors and cancellation
// -------------------------------------------------------------------------

#[test]
fn files_modified_during_hashing_are_rejected() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let first = scan_dir.path().join("a.bin");
    let second = scan_dir.path().join("b.bin");
    fs::write(&first, vec![1u8; 4096]).expect("a");
    fs::write(&second, vec![1u8; 4096]).expect("b");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);

    let modified = Cell::new(false);
    let first_path = first.clone();
    let second_path = second.clone();
    let mut on_progress = |progress: &ScanProgress| {
        if progress.files_hashed == 1 && !modified.get() {
            modified.set(true);
            // Change every file: the one already hashed is done, the
            // remaining one must be detected as unstable.
            for path in [&first_path, &second_path] {
                let mut handle = fs::OpenOptions::new()
                    .append(true)
                    .open(path)
                    .expect("open append");
                handle.write_all(b"changed").expect("append");
            }
        }
    };
    let outcome = run(&context, scan_id, &config, &mut on_progress);

    assert_eq!(outcome.hashing_errors, 1);
    assert_eq!(outcome.duplicate_groups, 0, "unstable files never group");

    let connection = context.database.connection().expect("lock database");
    let error_codes: Vec<String> = connection
        .prepare("SELECT error_code FROM scan_errors WHERE scan_id = ?1")
        .expect("prepare")
        .query_map([scan_id], |row| row.get(0))
        .expect("query")
        .collect::<Result<_, _>>()
        .expect("collect");
    assert_eq!(error_codes, vec!["file_changed_during_hashing"]);
}

#[test]
fn files_deleted_during_hashing_are_recorded() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let first = scan_dir.path().join("a.bin");
    let second = scan_dir.path().join("b.bin");
    fs::write(&first, vec![2u8; 4096]).expect("a");
    fs::write(&second, vec![2u8; 4096]).expect("b");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);

    let deleted = Cell::new(false);
    let first_path = first.clone();
    let second_path = second.clone();
    let mut on_progress = |progress: &ScanProgress| {
        if progress.files_hashed == 1 && !deleted.get() {
            deleted.set(true);
            let _ = fs::remove_file(&first_path);
            let _ = fs::remove_file(&second_path);
        }
    };
    let outcome = run_with(
        &context,
        scan_id,
        &config,
        &AtomicBool::new(false),
        4096,
        &mut on_progress,
    );

    assert_eq!(outcome.hashing_errors, 1);
    assert_eq!(
        session_status(&context, scan_id),
        ScanStatus::Completed,
        "a vanished file is an error, not a failed scan"
    );
    assert_eq!(outcome.duplicate_groups, 0);
}

#[test]
fn cancellation_during_hashing_keeps_persisted_hashes() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    for index in 0..10 {
        fs::write(
            scan_dir.path().join(format!("same-{index}.bin")),
            vec![7u8; 2048],
        )
        .expect("file");
    }

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let cancel = AtomicBool::new(false);
    let mut on_progress = |progress: &ScanProgress| {
        if progress.files_hashed >= 2 {
            cancel.store(true, Ordering::SeqCst);
        }
    };
    let outcome = run_with(&context, scan_id, &config, &cancel, 4096, &mut on_progress);

    assert!(outcome.cancelled);
    assert!(outcome.files_hashed >= 2);
    assert!(outcome.files_hashed < 10);
    assert_eq!(
        session_status(&context, scan_id),
        ScanStatus::Cancelled,
        "a cancelled scan is never reported as completed"
    );
    assert_eq!(
        count_hashed(&context, scan_id),
        outcome.files_hashed,
        "completed hashes are persisted before cancellation"
    );
}

#[cfg(windows)]
#[test]
fn inaccessible_files_are_recorded_not_discarded() {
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
    let readable = scan_dir.path().join("readable.bin");
    let locked = scan_dir.path().join("locked.bin");
    fs::write(&readable, vec![4u8; 4096]).expect("readable");
    fs::write(&locked, vec![4u8; 4096]).expect("locked");

    let username = std::env::var("USERNAME").expect("username");
    let denied = Command::new("icacls")
        .arg(&locked)
        .arg("/deny")
        .arg(format!("{username}:(R)"))
        .output()
        .expect("run icacls");
    assert!(denied.status.success(), "icacls deny failed");
    let guard = AclGuard {
        path: locked.clone(),
        username,
    };

    let unreadable = fs::File::open(&locked).is_err();
    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    let outcome = run(&context, scan_id, &config, &mut |_| {});
    drop(guard);

    if !unreadable {
        // The deny ACE did not take effect (e.g. elevated process): the
        // scenario is not reproducible here.
        return;
    }
    assert!(outcome.errors >= 1, "the locked file must be reported");
    assert_eq!(
        session_status(&context, scan_id),
        ScanStatus::Completed,
        "one inaccessible file does not fail the scan"
    );
}

#[test]
fn no_source_file_is_modified_by_hashing() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let one = scan_dir.path().join("one.bin");
    let two = scan_dir.path().join("two.bin");
    let content = vec![6u8; 3000];
    fs::write(&one, &content).expect("one");
    fs::write(&two, &content).expect("two");
    let before_one = fs::read(&one).expect("read one");
    let before_two = fs::read(&two).expect("read two");
    let mtime_one = fs::metadata(&one)
        .expect("meta one")
        .modified()
        .expect("mtime");
    let mtime_two = fs::metadata(&two)
        .expect("meta two")
        .modified()
        .expect("mtime");

    let config = config_for(&[scan_dir.path().to_path_buf()]);
    let scan_id = create_session(&context, &config);
    run(&context, scan_id, &config, &mut |_| {});

    assert_eq!(fs::read(&one).expect("read one after"), before_one);
    assert_eq!(fs::read(&two).expect("read two after"), before_two);
    assert_eq!(
        fs::metadata(&one).expect("meta").modified().expect("mtime"),
        mtime_one
    );
    assert_eq!(
        fs::metadata(&two).expect("meta").modified().expect("mtime"),
        mtime_two
    );
}

// -------------------------------------------------------------------------
// Files larger than 4 GiB
// -------------------------------------------------------------------------

#[test]
#[ignore = "heavy: hashes a >4 GiB sparse file; run with --ignored --nocapture"]
fn hashes_files_larger_than_4_gib() {
    let directory = tempfile::tempdir().expect("temp dir");
    let path = directory.path().join("huge.bin");
    let size: u64 = 4 * 1024 * 1024 * 1024 + 1024; // 4 GiB + 1 KiB

    let file = fs::File::create(&path).expect("create huge file");
    file.set_len(size).expect("extend huge file");
    drop(file);

    let handle = fs::File::open(&path).expect("open huge file");
    let expected = FileSnapshot::from_handle(&handle).expect("snapshot");
    drop(handle);

    let mut buffer = vec![0u8; 1024 * 1024];
    let start = Instant::now();
    let outcome = hash_file_verified(&path, &expected, &mut buffer).expect("hash huge file");
    let elapsed = start.elapsed();

    match outcome {
        VerifiedHash::Hashed { hash, bytes_hashed } => {
            assert_eq!(bytes_hashed, size);
            assert_eq!(hash.to_hex().len(), 64);
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
    println!(">4 GiB hash took {elapsed:?}");
}

// -------------------------------------------------------------------------
// Benchmark (manual)
// -------------------------------------------------------------------------

fn working_set_bytes() -> Option<u64> {
    let process_id = std::process::id();
    let output = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("(Get-Process -Id {process_id}).WorkingSet64"),
        ])
        .output()
        .ok()?;
    String::from_utf8(output.stdout).ok()?.trim().parse().ok()
}

#[test]
#[ignore = "benchmark: run with `cargo test --test hash_tests -- --ignored --nocapture`"]
fn benchmark_hashing_throughput() {
    // (label, file count, file size, pairs of identical files)
    let scenarios: [(&str, usize, usize, bool); 5] = [
        ("small files (64 KiB x 500)", 500, 64 * 1024, true),
        ("medium files (5 MiB x 20)", 20, 5 * 1024 * 1024, true),
        ("large files (100 MiB x 4)", 4, 100 * 1024 * 1024, true),
        (
            "same size, many files (256 KiB x 300)",
            300,
            256 * 1024,
            false,
        ),
        ("many different sizes (4 KiB x 500)", 500, 4 * 1024, false),
    ];

    for (label, count, file_size, pairs) in scenarios {
        let context = test_context();
        let scan_dir = tempfile::tempdir().expect("scan dir");
        let mut created = 0usize;
        for index in 0..count {
            let mut content = vec![0u8; file_size];
            let seed = if pairs { index / 2 } else { index };
            content[..8].copy_from_slice(&(seed as u64).to_le_bytes());
            // Different sizes scenario: vary the size by one byte per file.
            let actual_size = if label.starts_with("many different") {
                file_size + index
            } else {
                file_size
            };
            let mut content = content;
            content.resize(actual_size, 1);
            fs::write(
                scan_dir.path().join(format!("file-{index:05}.bin")),
                &content,
            )
            .expect("write benchmark file");
            created += 1;
        }

        let config = config_for(&[scan_dir.path().to_path_buf()]);
        let scan_id = create_session(&context, &config);
        let memory_before = working_set_bytes();

        let start = Instant::now();
        let outcome = run_with(
            &context,
            scan_id,
            &config,
            &AtomicBool::new(false),
            1024 * 1024,
            &mut |_| {},
        );
        let elapsed = start.elapsed();
        let memory_after = working_set_bytes();

        let megabytes = outcome.bytes_hashed as f64 / (1024.0 * 1024.0);
        let seconds = elapsed.as_secs_f64();
        println!(
            "{label}: {created} files created, {} hashed, {} groups, {:.1} MiB hashed in {:.3}s = {:.1} MiB/s, {:.0} files/s, working set {} -> {} MiB",
            outcome.files_hashed,
            outcome.duplicate_groups,
            megabytes,
            seconds,
            if seconds > 0.0 {
                megabytes / seconds
            } else {
                0.0
            },
            if seconds > 0.0 {
                outcome.files_saved as f64 / seconds
            } else {
                0.0
            },
            memory_before.map(|bytes| bytes / 1024 / 1024).unwrap_or(0),
            memory_after.map(|bytes| bytes / 1024 / 1024).unwrap_or(0),
        );
    }
}
