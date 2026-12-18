//! Real-world duplicate detection fixtures with independent verification.
//!
//! The assertions do not trust the BLAKE3 implementation: every produced
//! group is checked by reading the member files and comparing their bytes
//! pairwise, and the expected groups are derived from the known fixture
//! contents. This is the reproduction/verification basis for the reported
//! "duplicates are not detected" defect.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use duplicate_hunter_pro_lib::database::Database;
use duplicate_hunter_pro_lib::database::repository::Repository;
use duplicate_hunter_pro_lib::models::scan::ScanConfig;
use duplicate_hunter_pro_lib::scanner::runner::{ScanOptions, run_scan};
use tempfile::TempDir;

struct TestContext {
    database: Database,
    _directory: TempDir,
}

fn test_context() -> TestContext {
    let directory = tempfile::tempdir().expect("temp dir");
    let database = Database::open(directory.path().join("detection.sqlite3")).expect("open db");
    TestContext {
        database,
        _directory: directory,
    }
}

fn scan_directory(context: &TestContext, root: &Path) -> i64 {
    let config = ScanConfig {
        roots: vec![root.display().to_string()],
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

/// Actual groups as `hash -> sorted member paths`, from the database.
fn groups(context: &TestContext, scan_id: i64) -> BTreeMap<String, BTreeSet<PathBuf>> {
    let connection = context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let page = repository
        .get_duplicate_groups(
            scan_id,
            duplicate_hunter_pro_lib::database::repository::PageRequest::new(1, 500)
                .expect("valid"),
        )
        .expect("groups");
    let mut result = BTreeMap::new();
    for group in page.items {
        let members: BTreeSet<PathBuf> = repository
            .list_group_files(group.id)
            .expect("group files")
            .into_iter()
            .map(|file| PathBuf::from(file.path))
            .collect();
        result.insert(group.hash.to_hex(), members);
    }
    result
}

/// Expected groups derived from the fixture contents: any content written to
/// two or more paths forms one group of those paths.
fn expected_groups(contents: &BTreeMap<PathBuf, Vec<u8>>) -> Vec<BTreeSet<PathBuf>> {
    let mut by_content: BTreeMap<Vec<u8>, BTreeSet<PathBuf>> = BTreeMap::new();
    for (path, content) in contents {
        by_content
            .entry(content.clone())
            .or_default()
            .insert(path.clone());
    }
    by_content
        .into_values()
        .filter(|paths| paths.len() >= 2)
        .collect()
}

#[test]
fn real_world_fixtures_are_detected_without_false_positives_or_misses() {
    let context = test_context();
    let root = tempfile::tempdir().expect("scan dir");
    let base = root.path();

    let mut contents: BTreeMap<PathBuf, Vec<u8>> = BTreeMap::new();
    let mut write = |path: PathBuf, content: Vec<u8>| {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&path, &content).expect("write fixture");
        contents.insert(path, content);
    };

    // 1. Identical content, different names.
    write(
        base.join("alpha.txt"),
        b"identical pair across names".to_vec(),
    );
    write(
        base.join("beta.txt"),
        b"identical pair across names".to_vec(),
    );

    // 2. Identical files in different directories, different extensions.
    write(
        base.join("first").join("note.md"),
        b"across directories".to_vec(),
    );
    write(
        base.join("second").join("note.dat"),
        b"across directories".to_vec(),
    );

    // 3. Multiple copies of the same file.
    for index in 0..4 {
        write(
            base.join("many").join(format!("copy-{index}.bin")),
            b"four copies".to_vec(),
        );
    }

    // 4. Same size, different content: must never group.
    write(base.join("same-size-1.bin"), b"AAAA".to_vec());
    write(base.join("same-size-2.bin"), b"BBBB".to_vec());

    // 5. Empty files.
    write(base.join("empty-1.dat"), Vec::new());
    write(base.join("empty-2.dat"), Vec::new());

    // 6. Binary content including NUL bytes.
    let binary: Vec<u8> = (0..4096u32).map(|value| (value % 256) as u8).collect();
    write(base.join("binary-1.bin"), binary.clone());
    write(base.join("binary-2.bin"), binary);

    // 7. Large file (2 MiB).
    let large: Vec<u8> = (0..2 * 1024 * 1024u32)
        .map(|value| (value % 251) as u8)
        .collect();
    write(base.join("large-1.bin"), large.clone());
    write(base.join("large-2.bin"), large);

    // 8. Unicode/Arabic names inside nested directories.
    write(
        base.join("مجلد").join("ملف أول.txt"),
        b"unicode pair".to_vec(),
    );
    write(
        base.join("مجلد").join("مجلد فرعي").join("ملف ثانٍ.txt"),
        b"unicode pair".to_vec(),
    );

    // 9. A unique file: must never appear in any group.
    write(base.join("unique.bin"), b"no copy of me".to_vec());

    let scan_id = scan_directory(&context, base);
    let actual = groups(&context, scan_id);

    // No false positives: every member of a group must really have identical
    // bytes (read from disk, independent of the hash implementation).
    for (hash, members) in &actual {
        assert!(
            members.len() >= 2,
            "group {hash} has {} members",
            members.len()
        );
        let reference = fs::read(members.iter().next().expect("member")).expect("read member");
        for member in members {
            let content = fs::read(member).expect("read member");
            assert_eq!(
                content, reference,
                "false positive: {member:?} grouped under {hash} with different bytes"
            );
        }
    }

    // No missed duplicates: every expected content group exists exactly.
    let actual_sets: Vec<BTreeSet<PathBuf>> = actual.into_values().collect();
    let expected_sets = expected_groups(&contents);
    assert_eq!(
        actual_sets.len(),
        expected_sets.len(),
        "expected {} groups, got {}: {:?}",
        expected_sets.len(),
        actual_sets.len(),
        actual_sets
    );
    for expected in &expected_sets {
        assert!(
            actual_sets.contains(expected),
            "missing duplicate group: {expected:?}"
        );
    }

    // The unique file never appears anywhere.
    let unique = base.join("unique.bin");
    assert!(
        actual_sets.iter().all(|set| !set.contains(&unique)),
        "unique file was grouped"
    );

    // Reopening the database returns the same groups.
    let database_path = context._directory.path().join("detection.sqlite3");
    let reopened = Database::open(&database_path).expect("reopen");
    let connection = reopened.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let page = repository
        .get_duplicate_groups(
            scan_id,
            duplicate_hunter_pro_lib::database::repository::PageRequest::new(1, 500)
                .expect("valid"),
        )
        .expect("groups after reopen");
    assert_eq!(page.total_items as usize, expected_sets.len());
}
