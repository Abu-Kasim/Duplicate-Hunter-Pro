//! Reproducible micro-benchmarks for large result sets (ignored in CI).
//!
//! Run with:
//! `cargo test --release --test performance_tests -- --ignored --nocapture`
//!
//! Seeding goes straight through the repository so the measurements isolate
//! result loading and export, not scanning.

use std::fs;
use std::time::{Duration, Instant};

use duplicate_hunter_pro_lib::database::Database;
use duplicate_hunter_pro_lib::database::repository::{PageRequest, Repository};
use duplicate_hunter_pro_lib::models::hash::Blake3Hash;
use duplicate_hunter_pro_lib::models::scan::{NewFileEntry, ScanConfig};
use duplicate_hunter_pro_lib::reports::{ExportFormat, export_scan_report};
use tempfile::TempDir;

struct Dataset {
    database: Database,
    directory: TempDir,
    scan_id: i64,
    group_ids: Vec<i64>,
}

fn config_for() -> ScanConfig {
    ScanConfig {
        roots: vec![r"C:\data".to_string()],
        excluded_paths: Vec::new(),
        min_file_size: None,
        max_file_size: None,
        follow_symlinks: false,
        include_subfolders: true,
    }
}

fn seed(groups: usize, members_per_group: usize) -> Dataset {
    let directory = tempfile::tempdir().expect("temp dir");
    let database = Database::open(directory.path().join("perf.sqlite3")).expect("open database");

    let scan_id;
    let group_ids;
    {
        let connection = database.connection().expect("lock database");
        let repository = Repository::new(&connection);
        scan_id = repository
            .create_scan_session(&config_for(), 1_700_000_000)
            .expect("session")
            .id;

        let total_files = groups * members_per_group;
        let files: Vec<NewFileEntry> = (0..total_files)
            .map(|index| {
                NewFileEntry::pending(
                    format!(r"C:\data\f-{index:06}.bin"),
                    format!("f-{index:06}.bin"),
                    100,
                )
            })
            .collect();
        repository
            .insert_files_batch(scan_id, &files, 1_000)
            .expect("insert files");

        let file_ids: Vec<i64> = connection
            .prepare("SELECT id FROM files WHERE scan_id = ?1 ORDER BY id")
            .expect("prepare")
            .query_map([scan_id], |row| row.get(0))
            .expect("query")
            .collect::<Result<_, _>>()
            .expect("collect");

        group_ids = (0..groups)
            .map(|group| {
                let members = &file_ids[group * members_per_group..(group + 1) * members_per_group];
                let mut hash_bytes = [0u8; 32];
                hash_bytes[..8].copy_from_slice(&(group as u64).to_le_bytes());
                repository
                    .create_duplicate_group_with_members(
                        scan_id,
                        Blake3Hash::from_bytes(hash_bytes),
                        100,
                        members,
                    )
                    .expect("create group")
            })
            .collect();
    }

    Dataset {
        database,
        directory,
        scan_id,
        group_ids,
    }
}

/// Loads the members of one results page group by group (the previous
/// approach) and returns the elapsed time.
fn time_per_group_loading(dataset: &Dataset, page_groups: usize) -> Duration {
    let connection = dataset.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let started = Instant::now();
    let mut rows = 0usize;
    for group_id in dataset.group_ids.iter().take(page_groups) {
        rows += repository
            .list_group_files(*group_id)
            .expect("group files")
            .len();
    }
    let elapsed = started.elapsed();
    assert!(rows > 0);
    elapsed
}

/// Loads the members of one results page with a single batched query.
fn time_batched_loading(dataset: &Dataset, page_groups: usize) -> Duration {
    let connection = dataset.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let page: Vec<i64> = dataset
        .group_ids
        .iter()
        .take(page_groups)
        .copied()
        .collect();
    let started = Instant::now();
    let members = repository
        .list_group_files_batched(&page)
        .expect("batched files");
    let elapsed = started.elapsed();
    assert_eq!(members.len(), page.len());
    elapsed
}

fn time_export(dataset: &Dataset, format: ExportFormat) -> (Duration, u64) {
    let destination = dataset
        .directory
        .path()
        .join(format!("export.{}", format.extension()));
    let started = Instant::now();
    let size = export_scan_report(&dataset.database, dataset.scan_id, format, &destination)
        .expect("export");
    (started.elapsed(), size)
}

#[test]
#[ignore = "performance benchmark"]
fn benchmark_large_results() {
    for (label, groups, members) in [
        ("1k members", 10usize, 100usize),
        ("10k members", 100, 100),
        ("50k members", 500, 100),
    ] {
        let dataset = seed(groups, members);

        let per_group = time_per_group_loading(&dataset, 20);
        let batched = time_batched_loading(&dataset, 20);
        let per_group_200 = time_per_group_loading(&dataset, 200);
        let batched_200 = time_batched_loading(&dataset, 200);
        let (csv_elapsed, csv_size) = time_export(&dataset, ExportFormat::Csv);
        let (json_elapsed, json_size) = time_export(&dataset, ExportFormat::Json);
        let (html_elapsed, html_size) = time_export(&dataset, ExportFormat::Html);

        println!(
            "{label} ({groups} groups x {members}): load 20 groups per-group={per_group:?} batched={batched:?} | load 200 groups per-group={per_group_200:?} batched={batched_200:?} | export csv={csv_elapsed:?} ({csv_size} B) json={json_elapsed:?} ({json_size} B) html={html_elapsed:?} ({html_size} B)"
        );
    }
}

#[test]
#[ignore = "performance benchmark"]
fn benchmark_huge_group() {
    let dataset = seed(1, 5_000);
    let connection = dataset.database.connection().expect("lock database");
    let repository = Repository::new(&connection);
    let started = Instant::now();
    let members = repository
        .list_group_files(dataset.group_ids[0])
        .expect("group files");
    println!(
        "huge group: {} members loaded in {:?} (rendered as DOM rows by the current UI)",
        members.len(),
        started.elapsed()
    );
}
