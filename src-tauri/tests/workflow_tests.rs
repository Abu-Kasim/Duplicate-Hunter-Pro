//! End-to-end backend workflow test for duplicate detection.
//!
//! It drives the same functions the Tauri commands drive:
//! scan start (session + runner) -> persistence -> results retrieval
//! (filtered, paginated, batched members, preview truncation) -> group
//! expansion.
//!
//! The Tauri command wrappers and the GUI cannot run in this environment;
//! GUI observation is a separate, pending step and is not claimed here.

use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use duplicate_hunter_pro_lib::commands::database::MEMBER_PREVIEW_LIMIT;
use duplicate_hunter_pro_lib::database::Database;
use duplicate_hunter_pro_lib::database::repository::{
    DuplicateGroupFilter, PageRequest, Repository,
};
use duplicate_hunter_pro_lib::models::scan::{ScanConfig, ScanStatus};
use duplicate_hunter_pro_lib::scanner::runner::{ScanOptions, run_scan};
use tempfile::TempDir;

struct TestContext {
    database: Database,
    _directory: TempDir,
}

fn test_context() -> TestContext {
    let directory = tempfile::tempdir().expect("temp dir");
    let database = Database::open(directory.path().join("workflow.sqlite3")).expect("open db");
    TestContext {
        database,
        _directory: directory,
    }
}

#[test]
fn complete_scan_to_results_workflow() {
    let context = test_context();
    let root = tempfile::tempdir().expect("scan dir");

    // Fixture: 12 groups of 3 identical files + one big group of 150 copies.
    for group in 0..12 {
        let content = format!("group {group} content").into_bytes();
        for copy in 0..3 {
            fs::write(root.path().join(format!("g{group}-{copy}.bin")), &content).expect("write");
        }
    }
    let big_dir = root.path().join("big");
    fs::create_dir_all(&big_dir).expect("big dir");
    for copy in 0..150 {
        fs::write(big_dir.join(format!("b{copy}.bin")), b"big group content").expect("write");
    }

    // 1. Start the scan exactly like the `start_scan` command does:
    //    session creation, then the runner (traversal, hashing, grouping).
    let config = ScanConfig {
        roots: vec![root.path().display().to_string()],
        excluded_paths: Vec::new(),
        min_file_size: None,
        max_file_size: None,
        follow_symlinks: false,
        include_subfolders: true,
    };
    let scan_id = {
        let connection = context.database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        repository
            .create_scan_session(&config, 1_700_000_000)
            .expect("session")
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

    // 2. The session is persisted as completed with the right counters.
    {
        let connection = context.database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        let session = repository
            .get_scan_session(scan_id)
            .expect("get session")
            .expect("exists");
        assert_eq!(session.status, ScanStatus::Completed);
        assert_eq!(session.files_scanned, 12 * 3 + 150);
        assert_eq!(session.errors_count, 0);

        // 3. Results retrieval exactly like `get_duplicate_results`:
        //    filtered and ordered groups + batched members + preview cap.
        let page = repository
            .query_duplicate_groups(
                scan_id,
                DuplicateGroupFilter::default(),
                PageRequest::new(1, 5).expect("valid"),
            )
            .expect("groups");
        assert_eq!(page.total_items, 13, "12 small groups + 1 big group");
        assert_eq!(page.items.len(), 5);

        let group_ids: Vec<i64> = page.items.iter().map(|group| group.id).collect();
        let mut members = repository
            .list_group_files_batched(&group_ids)
            .expect("batched members");
        assert_eq!(members.len(), 5);
        for group in &page.items {
            assert_eq!(
                members.get(&group.id).map(Vec::len),
                Some(group.files_count as usize),
                "every member of a small group is loaded"
            );
        }

        // The big group is capped for the UI but counted fully.
        let big = repository
            .query_duplicate_groups(
                scan_id,
                DuplicateGroupFilter {
                    min_files: Some(150),
                    ..Default::default()
                },
                PageRequest::new(1, 5).expect("valid"),
            )
            .expect("big group");
        assert_eq!(big.total_items, 1);
        let big_group = &big.items[0];
        assert_eq!(big_group.files_count, 150);
        let mut big_members = repository
            .list_group_files_batched(&[big_group.id])
            .expect("big members")
            .remove(&big_group.id)
            .expect("big group present");
        assert_eq!(big_members.len(), 150);
        big_members.truncate(MEMBER_PREVIEW_LIMIT);
        assert_eq!(big_members.len(), 100, "UI preview is capped");

        // 4. Pagination reaches the last page.
        let last = repository
            .query_duplicate_groups(
                scan_id,
                DuplicateGroupFilter::default(),
                PageRequest::new(3, 5).expect("valid"),
            )
            .expect("last page");
        assert_eq!(last.items.len(), 3);

        // 5. Group expansion loads the remaining members on demand.
        let expansion = repository
            .list_group_files_page(big_group.id, PageRequest::new(2, 100).expect("valid"))
            .expect("expansion");
        assert_eq!(expansion.total_items, 150);
        assert_eq!(expansion.items.len(), 50);

        // 6. No false positives: members of every group have identical bytes.
        for group in repository
            .query_duplicate_groups(
                scan_id,
                DuplicateGroupFilter::default(),
                PageRequest::new(1, 100).expect("valid"),
            )
            .expect("all groups")
            .items
        {
            let files = repository.list_group_files(group.id).expect("files");
            let reference = fs::read(&files[0].path).expect("read");
            for file in &files[1..] {
                assert_eq!(
                    fs::read(&file.path).expect("read"),
                    reference,
                    "group {} must contain equal content",
                    group.id
                );
            }
        }
    }

    // 7. Reopening the database keeps the persisted results.
    let database_path = context.database.path().to_path_buf();
    let reopened = Database::open(&database_path).expect("reopen");
    let connection = reopened.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let groups = repository
        .get_duplicate_groups(scan_id, PageRequest::new(1, 100).expect("valid"))
        .expect("groups after reopen");
    assert_eq!(groups.total_items, 13);

    let _ = Path::new("unused");
}
