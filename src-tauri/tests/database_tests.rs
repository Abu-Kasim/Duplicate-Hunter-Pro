//! Integration tests for the SQLite layer.
//!
//! Every test uses a fresh temporary database file; no user files are touched.

use duplicate_hunter_pro_lib::database::migrations::MIGRATIONS;
use duplicate_hunter_pro_lib::database::repository::{PageRequest, Repository};
use duplicate_hunter_pro_lib::database::{Database, DatabaseError};
use duplicate_hunter_pro_lib::models::hash::Blake3Hash;
use duplicate_hunter_pro_lib::models::operations::{
    NewQuarantineItem, OperationStatus, OperationType, QuarantineStatus,
};
use duplicate_hunter_pro_lib::models::scan::{
    FileScanStatus, NewFileEntry, NewScanError, ScanConfig, ScanStatus,
};
use duplicate_hunter_pro_lib::models::settings::{ApplicationSettings, HashReusePolicy};
use tempfile::TempDir;

/// Keeps the temporary directory alive for the whole test.
/// Field order matters: the database is dropped before the directory.
struct TestDatabase {
    database: Database,
    _directory: TempDir,
}

fn test_database() -> TestDatabase {
    let directory = tempfile::tempdir().expect("create temp directory");
    let database =
        Database::open(directory.path().join("dhp-test.sqlite3")).expect("open test database");
    TestDatabase {
        database,
        _directory: directory,
    }
}

fn with_repository<T>(database: &Database, action: impl FnOnce(&Repository<'_>) -> T) -> T {
    let connection = database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    action(&repository)
}

const T0: i64 = 1_700_000_000;
const T1: i64 = 1_700_000_100;

fn sample_scan_config() -> ScanConfig {
    ScanConfig {
        roots: vec![r"C:\Users\Test\Documents".to_string()],
        excluded_paths: vec![r"C:\Windows".to_string()],
        min_file_size: Some(1),
        max_file_size: None,
        follow_symlinks: false,
        include_subfolders: true,
    }
}

fn sample_hash(seed: u8) -> Blake3Hash {
    Blake3Hash::from_bytes([seed; 32])
}

fn sample_file(path: &str, size: u64) -> NewFileEntry {
    let name = path.rsplit('\\').next().unwrap_or(path).to_string();
    NewFileEntry {
        path: path.to_string(),
        name,
        extension: Some("txt".to_string()),
        size,
        modified_at: Some(T0),
        created_at: Some(T0),
        blake3_hash: None,
        file_identity: None,
        scan_status: FileScanStatus::Pending,
    }
}

// -------------------------------------------------------------------------
// Initialization and migrations
// -------------------------------------------------------------------------

#[test]
fn database_initialization_enables_wal_and_foreign_keys() {
    let test = test_database();

    {
        let connection = test.database.connection().expect("lock database");
        let journal_mode: String = connection
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .expect("read journal mode");
        assert_eq!(journal_mode.to_lowercase(), "wal");

        let foreign_keys: i64 = connection
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .expect("read foreign_keys");
        assert_eq!(foreign_keys, 1);

        let busy_timeout: i64 = connection
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .expect("read busy_timeout");
        assert_eq!(busy_timeout, 5_000);
    }

    test.database.integrity_check().expect("integrity check");
}

#[test]
fn migrations_are_recorded_and_all_tables_exist() {
    let test = test_database();
    let connection = test.database.connection().expect("lock database");

    let applied: i64 = connection
        .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| {
            row.get(0)
        })
        .expect("count migrations");
    assert_eq!(applied as usize, MIGRATIONS.len());

    for table in [
        "scan_sessions",
        "files",
        "duplicate_groups",
        "duplicate_group_members",
        "scan_errors",
        "operations",
        "quarantine_items",
        "settings",
    ] {
        let exists: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |row| row.get(0),
            )
            .expect("check table");
        assert_eq!(exists, 1, "table {table} is missing");
    }
}

#[test]
fn migrations_are_idempotent() {
    let directory = tempfile::tempdir().expect("create temp directory");
    let path = directory.path().join("idempotent.sqlite3");

    {
        let _first = Database::open(&path).expect("first open");
    }
    let second = Database::open(&path).expect("second open");

    let connection = second.connection().expect("lock database");
    let applied: i64 = connection
        .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| {
            row.get(0)
        })
        .expect("count migrations");
    assert_eq!(applied as usize, MIGRATIONS.len());
}

// -------------------------------------------------------------------------
// Scan sessions
// -------------------------------------------------------------------------

#[test]
fn scan_session_creation_update_and_listing() {
    let test = test_database();

    with_repository(&test.database, |repository| {
        let created = repository
            .create_scan_session(&sample_scan_config(), T0)
            .expect("create session");
        assert_eq!(created.status, ScanStatus::Pending);
        assert_eq!(created.started_at, T0);
        assert_eq!(
            created.root_paths,
            vec![r"C:\Users\Test\Documents".to_string()]
        );
        assert_eq!(created.files_scanned, 0);

        let mut updated = created.clone();
        updated.status = ScanStatus::Running;
        updated.files_scanned = 10;
        updated.total_bytes = 4_096;
        repository
            .update_scan_session(&updated)
            .expect("update session");

        let loaded = repository
            .get_scan_session(created.id)
            .expect("get session")
            .expect("session exists");
        assert_eq!(loaded.status, ScanStatus::Running);
        assert_eq!(loaded.files_scanned, 10);
        assert_eq!(loaded.total_bytes, 4_096);

        let listed = repository
            .list_scan_sessions(PageRequest::new(1, 10).expect("valid request"))
            .expect("list sessions");
        assert_eq!(listed.total_items, 1);
        assert_eq!(listed.items[0].id, created.id);
    });
}

// -------------------------------------------------------------------------
// Files
// -------------------------------------------------------------------------

#[test]
fn file_insertion_and_queries_by_size_and_hash() {
    let test = test_database();

    with_repository(&test.database, |repository| {
        let session = repository
            .create_scan_session(&sample_scan_config(), T0)
            .expect("create session");

        let mut file = sample_file(r"C:\data\a.txt", 100);
        file.blake3_hash = Some(sample_hash(0xAA));
        file.scan_status = FileScanStatus::Hashed;
        let id = repository
            .insert_file(session.id, &file)
            .expect("insert file");

        let by_size = repository
            .query_files_by_size(session.id, 100, PageRequest::default())
            .expect("query by size");
        assert_eq!(by_size.total_items, 1);
        assert_eq!(by_size.items[0].id, id);
        assert_eq!(by_size.items[0].size, 100);
        assert_eq!(by_size.items[0].scan_status, FileScanStatus::Hashed);

        let by_hash = repository
            .query_files_by_hash(session.id, sample_hash(0xAA), PageRequest::default())
            .expect("query by hash");
        assert_eq!(by_hash.total_items, 1);
        assert_eq!(by_hash.items[0].blake3_hash, Some(sample_hash(0xAA)));
    });
}

#[test]
fn batch_insertion_respects_chunk_size() {
    let test = test_database();

    with_repository(&test.database, |repository| {
        let session = repository
            .create_scan_session(&sample_scan_config(), T0)
            .expect("create session");

        let files: Vec<NewFileEntry> = (0..100)
            .map(|index| sample_file(&format!(r"C:\data\file-{index:03}.bin"), 50))
            .collect();
        let inserted = repository
            .insert_files_batch(session.id, &files, 25)
            .expect("batch insert");
        assert_eq!(inserted, 100);

        let page = repository
            .query_files_by_size(session.id, 50, PageRequest::new(1, 10).expect("valid"))
            .expect("query");
        assert_eq!(page.total_items, 100);
        assert_eq!(page.items.len(), 10);

        assert!(
            repository
                .insert_files_batch(session.id, &files, 0)
                .is_err(),
            "batch size 0 must be rejected"
        );
    });
}

#[test]
fn duplicate_paths_are_rejected_within_a_scan_but_allowed_across_scans() {
    let test = test_database();

    with_repository(&test.database, |repository| {
        let first_scan = repository
            .create_scan_session(&sample_scan_config(), T0)
            .expect("create session");
        repository
            .insert_file(first_scan.id, &sample_file(r"C:\data\same.txt", 10))
            .expect("first insert");

        let error = repository
            .insert_file(first_scan.id, &sample_file(r"C:\data\same.txt", 10))
            .expect_err("duplicate path must fail");
        assert!(
            error.to_string().contains("UNIQUE"),
            "unexpected error: {error}"
        );

        let second_scan = repository
            .create_scan_session(&sample_scan_config(), T1)
            .expect("create second session");
        repository
            .insert_file(second_scan.id, &sample_file(r"C:\data\same.txt", 10))
            .expect("same path in another scan is allowed");
    });
}

#[test]
fn blake3_hash_roundtrips_through_sqlite() {
    let test = test_database();
    let hash = sample_hash(0x5C);

    with_repository(&test.database, |repository| {
        let session = repository
            .create_scan_session(&sample_scan_config(), T0)
            .expect("create session");
        let mut file = sample_file(r"C:\data\hashed.bin", 42);
        file.blake3_hash = Some(hash);
        file.scan_status = FileScanStatus::Hashed;
        repository.insert_file(session.id, &file).expect("insert");

        let page = repository
            .query_files_by_hash(session.id, hash, PageRequest::default())
            .expect("query by hash");
        assert_eq!(page.items.len(), 1);
        let stored = page.items[0].blake3_hash.expect("stored hash");
        assert_eq!(stored.as_bytes(), hash.as_bytes());
        assert_eq!(stored.to_hex().len(), 64);
    });
}

#[test]
fn database_rejects_invalid_hash_lengths() {
    let test = test_database();
    let connection = test.database.connection().expect("lock database");

    connection
        .execute(
            "INSERT INTO scan_sessions (started_at, status, root_paths, configuration)
             VALUES (1700000000, 'pending', '[]', '{}')",
            [],
        )
        .expect("insert session");

    let invalid = connection.execute(
        "INSERT INTO files (scan_id, path, name, size, blake3_hash, scan_status)
         VALUES (1, 'C:\\data\\bad.bin', 'bad.bin', 1, x'0102', 'pending')",
        [],
    );
    assert!(invalid.is_err(), "2-byte hash must violate the CHECK");

    let malformed_hex = "zz".repeat(32).parse::<Blake3Hash>();
    assert!(malformed_hex.is_err(), "non-hex hash must be rejected");
    let wrong_length = "abcd".parse::<Blake3Hash>();
    assert!(wrong_length.is_err(), "short hash must be rejected");
}

#[test]
fn oversized_sizes_are_rejected_not_truncated() {
    let test = test_database();

    with_repository(&test.database, |repository| {
        let session = repository
            .create_scan_session(&sample_scan_config(), T0)
            .expect("create session");
        let error = repository
            .insert_file(session.id, &sample_file(r"C:\data\huge.bin", u64::MAX))
            .expect_err("u64::MAX cannot fit SQLite INTEGER");
        assert!(
            matches!(error, DatabaseError::ValueOutOfRange { field: "size", .. }),
            "unexpected error: {error}"
        );
    });
}

#[test]
fn foreign_keys_are_enforced() {
    let test = test_database();

    with_repository(&test.database, |repository| {
        let error = repository
            .insert_file(9_999, &sample_file(r"C:\data\orphan.txt", 1))
            .expect_err("missing scan must fail");
        assert!(
            error.to_string().contains("FOREIGN KEY"),
            "unexpected error: {error}"
        );
    });
}

// -------------------------------------------------------------------------
// Duplicate groups
// -------------------------------------------------------------------------

#[test]
fn duplicate_groups_track_membership() {
    let test = test_database();

    with_repository(&test.database, |repository| {
        let session = repository
            .create_scan_session(&sample_scan_config(), T0)
            .expect("create session");
        let hash = sample_hash(0x77);
        let first = repository
            .insert_file(session.id, &sample_file(r"C:\data\dup-1.txt", 30))
            .expect("insert first");
        let second = repository
            .insert_file(session.id, &sample_file(r"C:\data\dup-2.txt", 30))
            .expect("insert second");

        let group_id = repository
            .create_duplicate_group(session.id, hash, 30)
            .expect("create group");
        let added = repository
            .add_duplicate_group_members(group_id, &[first, second])
            .expect("add members");
        assert_eq!(added, 2);

        let groups = repository
            .get_duplicate_groups(session.id, PageRequest::default())
            .expect("list groups");
        assert_eq!(groups.total_items, 1);
        assert_eq!(groups.items[0].files_count, 2);
        assert_eq!(groups.items[0].hash, hash);

        let members = repository
            .list_duplicate_group_members(group_id)
            .expect("list members");
        assert_eq!(members.len(), 2);
        assert_eq!(members[0].file_id, first);
        assert_eq!(members[1].file_id, second);
    });
}

// -------------------------------------------------------------------------
// Errors, quarantine, settings
// -------------------------------------------------------------------------

#[test]
fn scan_errors_are_persisted_and_listed() {
    let test = test_database();

    with_repository(&test.database, |repository| {
        let session = repository
            .create_scan_session(&sample_scan_config(), T0)
            .expect("create session");
        let error = NewScanError {
            scan_id: session.id,
            path: r"C:\System Volume Information".to_string(),
            error_code: "permission_denied".to_string(),
            error_message: "Access is denied (os error 5)".to_string(),
            occurred_at: T0 + 5,
        };
        let id = repository.record_scan_error(&error).expect("record error");
        assert!(id > 0);

        let page = repository
            .list_scan_errors(session.id, PageRequest::default())
            .expect("list errors");
        assert_eq!(page.total_items, 1);
        assert_eq!(page.items[0].error_code, "permission_denied");
        assert_eq!(page.items[0].occurred_at, T0 + 5);
    });
}

#[test]
fn quarantine_records_are_persisted() {
    let test = test_database();

    with_repository(&test.database, |repository| {
        let operation = repository
            .create_operation(
                OperationType::Quarantine,
                T0,
                Some(r#"{"reason":"duplicate"}"#),
            )
            .expect("create operation");
        repository
            .complete_operation(operation.id, OperationStatus::InProgress, T0 + 1)
            .expect("advance operation");

        let item = repository
            .create_quarantine_item(&NewQuarantineItem {
                operation_id: operation.id,
                original_path: r"C:\data\dup.txt".to_string(),
                quarantine_path: r"C:\data\.quarantine\dup-001.txt".to_string(),
                file_hash: Some(sample_hash(0x11)),
                file_size: 2_048,
                quarantined_at: T0 + 2,
                status: QuarantineStatus::Quarantined,
            })
            .expect("create quarantine item");
        assert_eq!(item.status, QuarantineStatus::Quarantined);

        let page = repository
            .list_quarantine_items(PageRequest::default())
            .expect("list quarantine");
        assert_eq!(page.total_items, 1);
        assert_eq!(page.items[0].file_hash, Some(sample_hash(0x11)));

        let loaded = repository
            .get_quarantine_item(item.id)
            .expect("get item")
            .expect("item exists");
        assert_eq!(loaded.original_path, r"C:\data\dup.txt");
        assert_eq!(loaded.file_size, 2_048);
    });
}

#[test]
fn settings_roundtrip_with_defaults() {
    let test = test_database();

    with_repository(&test.database, |repository| {
        let defaults = repository.load_settings().expect("load defaults");
        assert_eq!(defaults, ApplicationSettings::default());

        let custom = ApplicationSettings {
            language: "ar".to_string(),
            theme: "light".to_string(),
            max_scan_threads: 8,
            hash_cache_enabled: false,
            batch_size: 250,
            hash_reuse_policy: HashReusePolicy::Fast,
            hash_workers: 4,
        };
        repository
            .save_settings(&custom, T0)
            .expect("save settings");
        assert_eq!(repository.load_settings().expect("reload"), custom);

        repository
            .set_setting("language", "\"en\"", T1)
            .expect("update one key");
        assert_eq!(repository.load_settings().expect("reload").language, "en");
    });
}

#[test]
fn corrupted_setting_is_an_explicit_error() {
    let test = test_database();

    with_repository(&test.database, |repository| {
        repository
            .set_setting("batch_size", "not-json", T0)
            .expect("store corrupt value");
        let error = repository.load_settings().expect_err("must not fall back");
        assert!(
            matches!(error, DatabaseError::InvalidSetting { ref key } if key == "batch_size"),
            "unexpected error: {error}"
        );
    });
}

// -------------------------------------------------------------------------
// Transactions, pagination, persistence
// -------------------------------------------------------------------------

#[test]
fn failed_batch_chunk_is_fully_rolled_back() {
    let test = test_database();

    with_repository(&test.database, |repository| {
        let session = repository
            .create_scan_session(&sample_scan_config(), T0)
            .expect("create session");
        let files = vec![
            sample_file(r"C:\data\rollback-a.txt", 5),
            sample_file(r"C:\data\rollback-b.txt", 5),
            sample_file(r"C:\data\rollback-a.txt", 5),
        ];
        let error = repository
            .insert_files_batch(session.id, &files, 10)
            .expect_err("third row duplicates the first");
        assert!(
            error.to_string().contains("UNIQUE"),
            "unexpected error: {error}"
        );

        let page = repository
            .query_files_by_size(session.id, 5, PageRequest::default())
            .expect("query");
        assert_eq!(
            page.total_items, 0,
            "failed chunk must be fully rolled back"
        );
    });
}

#[test]
fn pagination_returns_stable_slices_and_validates_bounds() {
    let test = test_database();

    with_repository(&test.database, |repository| {
        let session = repository
            .create_scan_session(&sample_scan_config(), T0)
            .expect("create session");
        let files: Vec<NewFileEntry> = (0..25)
            .map(|index| sample_file(&format!(r"C:\data\page-{index:02}.txt"), 7))
            .collect();
        repository
            .insert_files_batch(session.id, &files, 10)
            .expect("batch insert");

        let first = repository
            .query_files_by_size(session.id, 7, PageRequest::new(1, 10).expect("valid"))
            .expect("page 1");
        let second = repository
            .query_files_by_size(session.id, 7, PageRequest::new(2, 10).expect("valid"))
            .expect("page 2");
        let third = repository
            .query_files_by_size(session.id, 7, PageRequest::new(3, 10).expect("valid"))
            .expect("page 3");

        assert_eq!(
            (first.items.len(), second.items.len(), third.items.len()),
            (10, 10, 5)
        );
        assert_eq!(first.total_items, 25);
        assert_eq!(first.items[0].path, r"C:\data\page-00.txt");
        assert_eq!(second.items[0].path, r"C:\data\page-10.txt");

        assert!(PageRequest::new(0, 10).is_err(), "page 0 is invalid");
        assert!(PageRequest::new(1, 0).is_err(), "page size 0 is invalid");
        assert!(
            PageRequest::new(1, PageRequest::MAX_PAGE_SIZE + 1).is_err(),
            "oversized pages are invalid"
        );
    });
}

#[test]
fn data_survives_database_reopen() {
    let directory = tempfile::tempdir().expect("create temp directory");
    let path = directory.path().join("reopen.sqlite3");

    {
        let database = Database::open(&path).expect("open database");
        let connection = database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let session = repository
            .create_scan_session(&sample_scan_config(), T0)
            .expect("create session");
        repository
            .insert_file(session.id, &sample_file(r"C:\data\persist.txt", 9))
            .expect("insert file");
    }

    let reopened = Database::open(&path).expect("reopen database");
    let connection = reopened.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let page = repository
        .query_files_by_size(1, 9, PageRequest::default())
        .expect("query after reopen");
    assert_eq!(page.total_items, 1);
    assert_eq!(page.items[0].path, r"C:\data\persist.txt");
}

#[test]
fn hash_hex_roundtrip_holds_for_many_inputs() {
    // Deterministic pseudo-random property check without an extra dependency.
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..500 {
        let mut bytes = [0u8; 32];
        for byte in &mut bytes {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            *byte = (state >> 33) as u8;
        }
        let hash = Blake3Hash::from_bytes(bytes);
        let parsed: Blake3Hash = hash.to_hex().parse().expect("hex must parse back");
        assert_eq!(parsed, hash);
    }
}

#[test]
fn duplicate_group_filters_and_ordering() {
    use duplicate_hunter_pro_lib::database::repository::DuplicateGroupFilter;
    use duplicate_hunter_pro_lib::models::scan::DuplicateGroupOrder;

    let test = test_database();
    let connection = test.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let session = repository
        .create_scan_session(&sample_scan_config(), T0)
        .expect("create session");

    // Three groups: (2 files, 100 B), (4 files, 500 B), (3 files, 1000 B).
    let mut next_path = 0usize;
    let mut make_group = |size: u64, count: usize, seed: u8| {
        let mut file_ids = Vec::new();
        for _ in 0..count {
            next_path += 1;
            file_ids.push(
                repository
                    .insert_file(
                        session.id,
                        &NewFileEntry::pending(
                            format!(r"C:\data\f-{next_path:04}.bin"),
                            format!("f-{next_path:04}.bin"),
                            size,
                        ),
                    )
                    .expect("insert file"),
            );
        }
        repository
            .create_duplicate_group_with_members(
                session.id,
                Blake3Hash::from_bytes([seed; 32]),
                size,
                &file_ids,
            )
            .expect("create group")
    };

    make_group(100, 2, 1);
    make_group(500, 4, 2);
    make_group(1000, 3, 3);

    let request = PageRequest::new(1, 10).expect("valid");
    let all = repository
        .query_duplicate_groups(session.id, DuplicateGroupFilter::default(), request)
        .expect("query all");
    assert_eq!(all.total_items, 3);
    let sizes: Vec<u64> = all.items.iter().map(|group| group.file_size).collect();
    assert_eq!(sizes, vec![1000, 500, 100], "default order is size desc");

    let large = repository
        .query_duplicate_groups(
            session.id,
            DuplicateGroupFilter {
                min_file_size: Some(500),
                ..Default::default()
            },
            request,
        )
        .expect("min size");
    assert_eq!(large.total_items, 2);

    let many = repository
        .query_duplicate_groups(
            session.id,
            DuplicateGroupFilter {
                min_files: Some(3),
                ..Default::default()
            },
            request,
        )
        .expect("min files");
    assert_eq!(many.total_items, 2);
    assert!(many.items.iter().all(|group| group.files_count >= 3));

    let by_count = repository
        .query_duplicate_groups(
            session.id,
            DuplicateGroupFilter {
                order: DuplicateGroupOrder::FilesCountDesc,
                ..Default::default()
            },
            request,
        )
        .expect("order by count");
    assert_eq!(by_count.items[0].files_count, 4);

    let by_recoverable = repository
        .query_duplicate_groups(
            session.id,
            DuplicateGroupFilter {
                order: DuplicateGroupOrder::RecoverableDesc,
                ..Default::default()
            },
            request,
        )
        .expect("order by recoverable");
    // (4-1)*500 = 1500 < (3-1)*1000 = 2000
    assert_eq!(by_recoverable.items[0].file_size, 1000);
    assert_eq!(by_recoverable.items[1].file_size, 500);
}

#[test]
fn batched_group_files_match_per_group_loading() {
    use duplicate_hunter_pro_lib::models::hash::Blake3Hash;

    let test = test_database();
    let connection = test.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let session = repository
        .create_scan_session(&sample_scan_config(), T0)
        .expect("session");

    let mut group_ids = Vec::new();
    for group_index in 0..5u8 {
        let mut file_ids = Vec::new();
        for file_index in 0..8 {
            file_ids.push(
                repository
                    .insert_file(
                        session.id,
                        &NewFileEntry::pending(
                            format!(r"C:\data\g{group_index}-f{file_index}.bin"),
                            format!("g{group_index}-f{file_index}.bin"),
                            10,
                        ),
                    )
                    .expect("file"),
            );
        }
        group_ids.push(
            repository
                .create_duplicate_group_with_members(
                    session.id,
                    Blake3Hash::from_bytes([group_index; 32]),
                    10,
                    &file_ids,
                )
                .expect("group"),
        );
    }

    let batched = repository
        .list_group_files_batched(&group_ids)
        .expect("batched");
    assert_eq!(batched.len(), group_ids.len());
    for group_id in &group_ids {
        let mut expected: Vec<(i64, String)> = repository
            .list_group_files(*group_id)
            .expect("per group")
            .into_iter()
            .map(|file| (file.id, file.path))
            .collect();
        let mut actual: Vec<(i64, String)> = batched
            .get(group_id)
            .expect("group present")
            .iter()
            .map(|file| (file.id, file.path.clone()))
            .collect();
        expected.sort();
        actual.sort();
        assert_eq!(actual, expected);
    }
    assert!(
        repository
            .list_group_files_batched(&[])
            .expect("empty request")
            .is_empty()
    );
}
