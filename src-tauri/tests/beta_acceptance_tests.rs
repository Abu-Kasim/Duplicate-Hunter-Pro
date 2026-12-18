//! Phase 3J: Beta acceptance cycle.
//!
//! Exercises the complete file lifecycle through the same backend functions
//! the Tauri commands call: scan, review, quarantine, restart, restore,
//! quarantine again, purge - with database audits after each step.
//!
//! The UI path itself is NOT exercised here: reliable WebView automation is
//! not available in this environment, and the report says so explicitly.
//!
//! Everything runs on disposable data in temporary directories.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use duplicate_hunter_pro_lib::database::Database;
use duplicate_hunter_pro_lib::database::repository::{PageRequest, Repository};
use duplicate_hunter_pro_lib::file_manager::purge::purge_quarantine_items;
use duplicate_hunter_pro_lib::file_manager::quarantine::{
    quarantine_files, recover_interrupted_operations, restore_quarantine_items,
};
use duplicate_hunter_pro_lib::models::scan::ScanConfig;
use duplicate_hunter_pro_lib::scanner::runner::{ScanOptions, run_scan};
use tempfile::TempDir;

struct AcceptanceContext {
    database: Database,
    directory: TempDir,
}

impl AcceptanceContext {
    fn open(directory: TempDir) -> Self {
        let database =
            Database::open(directory.path().join("acceptance.sqlite3")).expect("open database");
        Self {
            database,
            directory,
        }
    }

    /// Closes the database (like an application shutdown) and opens it again
    /// from the same directory.
    fn reopen(self) -> Self {
        let Self {
            database,
            directory,
        } = self;
        drop(database);
        Self::open(directory)
    }

    fn quarantine_dir(&self) -> PathBuf {
        self.directory.path().join("quarantine")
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

fn with_repository<T>(context: &AcceptanceContext, action: impl FnOnce(&Repository<'_>) -> T) -> T {
    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    action(&repository)
}

fn scan(context: &AcceptanceContext, root: &Path) -> i64 {
    let config = config_for(root);
    let scan_id = with_repository(context, |repository| {
        repository
            .create_scan_session(&config, 1_700_000_000)
            .expect("create session")
            .id
    });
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

/// Group hash of the group containing `path`, if any.
fn group_hash_containing(context: &AcceptanceContext, scan_id: i64, path: &Path) -> Option<String> {
    with_repository(context, |repository| {
        let groups = repository
            .get_duplicate_groups(scan_id, PageRequest::new(1, 500).expect("valid"))
            .expect("groups");
        let target = path.display().to_string();
        for group in groups.items {
            let files = repository.list_group_files(group.id).expect("files");
            if files.iter().any(|file| file.path == target) {
                return Some(group.hash.to_hex());
            }
        }
        None
    })
}

fn file_id_by_name(context: &AcceptanceContext, scan_id: i64, size: u64, name: &str) -> i64 {
    with_repository(context, |repository| {
        repository
            .query_files_by_size(scan_id, size, PageRequest::new(1, 500).expect("valid"))
            .expect("query")
            .items
            .into_iter()
            .find(|file| file.name == name)
            .unwrap_or_else(|| panic!("file {name} not found"))
            .id
    })
}

fn item_id_for_path(context: &AcceptanceContext, original: &Path) -> i64 {
    with_repository(context, |repository| {
        let items = repository
            .list_quarantine_items(PageRequest::new(1, 50).expect("valid"))
            .expect("items");
        items
            .items
            .into_iter()
            .find(|item| item.original_path == original.display().to_string())
            .expect("quarantine item exists")
            .id
    })
}

/// Independent structural audit of the database.
fn audit_database(context: &AcceptanceContext, scan_id: i64) {
    let connection = context.database.connection().expect("lock database");

    let integrity: String = connection
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .expect("integrity check");
    assert_eq!(integrity, "ok", "SQLite integrity");

    let foreign_keys: i64 = connection
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })
        .expect("foreign key check");
    assert_eq!(foreign_keys, 0, "foreign keys");

    let count_mismatch: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM duplicate_groups g
             WHERE g.files_count !=
                   (SELECT COUNT(*) FROM duplicate_group_members m WHERE m.group_id = g.id)",
            [],
            |row| row.get(0),
        )
        .expect("files_count");
    assert_eq!(count_mismatch, 0, "files_count matches membership");

    let incomplete_groups: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM duplicate_groups g
             WHERE (SELECT COUNT(*) FROM duplicate_group_members m WHERE m.group_id = g.id) < 2",
            [],
            |row| row.get(0),
        )
        .expect("incomplete groups");
    assert_eq!(incomplete_groups, 0, "no group with fewer than two members");

    let wrong_members: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM duplicate_group_members m
             JOIN files f ON f.id = m.file_id
             JOIN duplicate_groups g ON g.id = m.group_id
             WHERE f.blake3_hash != g.hash OR f.size != g.file_size",
            [],
            |row| row.get(0),
        )
        .expect("membership consistency");
    assert_eq!(wrong_members, 0, "no false-positive members");

    let bad_hashes: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM files WHERE blake3_hash IS NOT NULL AND length(blake3_hash) != 32",
            [],
            |row| row.get(0),
        )
        .expect("hash lengths");
    assert_eq!(bad_hashes, 0, "32-byte hashes");

    let operations: i64 = connection
        .query_row("SELECT COUNT(*) FROM operations", [], |row| row.get(0))
        .expect("operations");
    assert!(operations >= 4, "operation history kept ({operations})");

    let items: i64 = connection
        .query_row("SELECT COUNT(*) FROM quarantine_items", [], |row| {
            row.get(0)
        })
        .expect("items");
    assert_eq!(items, 3, "three quarantine items, none deleted");

    let statuses: Vec<String> = connection
        .prepare("SELECT status FROM quarantine_items ORDER BY id")
        .expect("prepare")
        .query_map([], |row| row.get(0))
        .expect("query")
        .collect::<Result<_, _>>()
        .expect("collect");
    assert_eq!(statuses, vec!["restored", "quarantined", "purged"]);

    let unfinished: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM operations WHERE status IN ('pending', 'in_progress')",
            [],
            |row| row.get(0),
        )
        .expect("unfinished operations");
    assert_eq!(unfinished, 0, "all operations are terminal");

    let session_status: String = connection
        .query_row(
            "SELECT status FROM scan_sessions WHERE id = ?1",
            [scan_id],
            |row| row.get(0),
        )
        .expect("session status");
    assert_eq!(session_status, "completed");
}

#[test]
fn beta_acceptance_full_cycle() {
    let context = AcceptanceContext::open(tempfile::tempdir().expect("temp dir"));
    let dataset = context.directory.path().join("dataset");
    let nested = dataset.join("nested").join("deeper");
    let unicode_dir = nested.join("مجلد عربي");
    fs::create_dir_all(&unicode_dir).expect("create dirs");

    // Mixed dataset: unique, identical pairs, a 3-file group, unicode, empty.
    let content_a = b"pair content A".to_vec();
    let content_b = b"unicode pair content B".to_vec();
    let content_c = vec![7u8; 4096];
    let content_unique = b"unique content".to_vec();

    let a1 = dataset.join("a1.bin");
    let a2 = dataset.join("a2.bin");
    let u1 = unicode_dir.join("ملف أول.txt");
    let u2 = unicode_dir.join("ملف ثانٍ.txt");
    let g1 = nested.join("g1.bin");
    let g2 = nested.join("g2.bin");
    let g3 = nested.join("g3.bin");
    let unique = dataset.join("unique.bin");
    let empty = dataset.join("empty.dat");

    fs::write(&a1, &content_a).expect("a1");
    fs::write(&a2, &content_a).expect("a2");
    fs::write(&u1, &content_b).expect("u1");
    fs::write(&u2, &content_b).expect("u2");
    fs::write(&g1, &content_c).expect("g1");
    fs::write(&g2, &content_c).expect("g2");
    fs::write(&g3, &content_c).expect("g3");
    fs::write(&unique, &content_unique).expect("unique");
    fs::write(&empty, b"").expect("empty");

    // --- Step 1: scan and review groups --------------------------------
    let scan_id = scan(&context, &dataset);
    let hash_a = group_hash_containing(&context, scan_id, &a1).expect("pair A group");
    assert_eq!(
        group_hash_containing(&context, scan_id, &a2),
        Some(hash_a.clone())
    );
    assert!(
        group_hash_containing(&context, scan_id, &u1).is_some(),
        "unicode pair grouped"
    );
    assert!(
        group_hash_containing(&context, scan_id, &g1).is_some(),
        "3-file group"
    );
    assert!(
        group_hash_containing(&context, scan_id, &unique).is_none(),
        "a unique file is never grouped"
    );

    let summary = with_repository(&context, |repository| {
        repository
            .summarize_duplicate_groups(scan_id)
            .expect("summary")
    });
    assert_eq!(summary.groups, 3, "pair A + unicode pair + 3-file group");
    assert_eq!(summary.duplicate_files, 7);

    // --- Step 2: quarantine two files -----------------------------------
    let a2_id = file_id_by_name(&context, scan_id, content_a.len() as u64, "a2.bin");
    let g3_id = file_id_by_name(&context, scan_id, content_c.len() as u64, "g3.bin");
    let outcome = quarantine_files(
        &context.database,
        &context.quarantine_dir(),
        &[a2_id, g3_id],
    )
    .expect("quarantine");
    assert_eq!(
        outcome.quarantined.len(),
        2,
        "failures: {:?}",
        outcome.failed
    );
    assert!(!a2.exists() && !g3.exists());
    assert!(
        a1.exists() && g1.exists() && g2.exists(),
        "other copies stay"
    );

    // --- Step 3: close and reopen the application database ---------------
    let context = context.reopen();
    let recovery = recover_interrupted_operations(&context.database).expect("recovery");
    assert_eq!(recovery.operations, 0, "no interrupted operations");

    let a2_item = item_id_for_path(&context, &a2);
    let g3_item = item_id_for_path(&context, &g3);
    with_repository(&context, |repository| {
        for id in [a2_item, g3_item] {
            let item = repository
                .get_quarantine_item(id)
                .expect("get")
                .expect("exists");
            assert_eq!(
                item.status,
                duplicate_hunter_pro_lib::models::operations::QuarantineStatus::Quarantined
            );
        }
    });

    // --- Step 4: restore one file ----------------------------------------
    let restored =
        restore_quarantine_items(&context.database, &context.quarantine_dir(), &[a2_item])
            .expect("restore");
    assert_eq!(
        restored.restored,
        vec![a2_item],
        "failed: {:?}",
        restored.failed
    );
    assert_eq!(fs::read(&a2).expect("read restored"), content_a);

    // The restored file really has the same content: a new scan groups it
    // with a1 under the same BLAKE3 hash.
    let rescan_id = scan(&context, &dataset);
    assert_eq!(
        group_hash_containing(&context, rescan_id, &a2),
        Some(hash_a),
        "BLAKE3 of the restored file matches the original group hash"
    );

    // --- Step 5: quarantine it again -------------------------------------
    let a2_again_id = file_id_by_name(&context, rescan_id, content_a.len() as u64, "a2.bin");
    let second = quarantine_files(&context.database, &context.quarantine_dir(), &[a2_again_id])
        .expect("second quarantine");
    assert_eq!(second.quarantined.len(), 1);
    assert!(!a2.exists());

    // --- Step 6: purge only the re-quarantined copy ----------------------
    // An unregistered file inside the quarantine folder must survive.
    let unregistered = context.quarantine_dir().join("unregistered.bin");
    fs::write(&unregistered, b"not in the database").expect("unregistered");

    let purged = purge_quarantine_items(
        &context.database,
        &context.quarantine_dir(),
        &second.quarantined,
    )
    .expect("purge");
    assert_eq!(purged.purged, second.quarantined);
    assert!(
        unregistered.exists(),
        "unregistered files are never deleted"
    );
    let g3_row = with_repository(&context, |repository| {
        repository
            .get_quarantine_item(g3_item)
            .expect("get")
            .expect("exists")
    });
    assert!(
        Path::new(&g3_row.quarantine_path).exists(),
        "the other quarantined copy is kept"
    );

    // --- Step 7: untouched originals are intact --------------------------
    assert_eq!(fs::read(&a1).expect("a1"), content_a);
    assert_eq!(fs::read(&g1).expect("g1"), content_c);
    assert_eq!(fs::read(&u1).expect("u1"), content_b);
    assert_eq!(fs::read(&u2).expect("u2"), content_b);
    assert_eq!(fs::read(&unique).expect("unique"), content_unique);
    assert_eq!(fs::read(&empty).expect("empty"), b"");

    // --- Step 8: full database audit --------------------------------------
    audit_database(&context, scan_id);
    println!(
        "beta acceptance cycle: ok (integrity, foreign keys, membership, audit log, item states)"
    );
}
