//! Reproducible release benchmarks for the scanner.
//!
//! Run with:
//! `cargo test --release --test benchmarks -- --ignored --nocapture`
//!
//! All data is generated in temporary directories on the local NTFS volume.
//! Working set and CPU time are read from the OS for the current process, so
//! they include the test harness overhead (a few MiB) - not just the scanner.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use duplicate_hunter_pro_lib::database::Database;
use duplicate_hunter_pro_lib::models::scan::ScanConfig;
use duplicate_hunter_pro_lib::models::settings::HashReusePolicy;
use duplicate_hunter_pro_lib::scanner::runner::{ScanOptions, run_scan};
use tempfile::TempDir;

struct TestContext {
    database: Database,
    _directory: TempDir,
}

fn test_context() -> TestContext {
    let directory = tempfile::tempdir().expect("create temp directory");
    let database =
        Database::open(directory.path().join("benchmark.sqlite3")).expect("open database");
    TestContext {
        database,
        _directory: directory,
    }
}

fn config_for(root: &std::path::Path) -> ScanConfig {
    ScanConfig {
        roots: vec![root.display().to_string()],
        excluded_paths: Vec::new(),
        min_file_size: None,
        max_file_size: None,
        follow_symlinks: false,
        include_subfolders: true,
    }
}

fn create_session(context: &TestContext, config: &ScanConfig) -> i64 {
    let connection = context.database.connection().expect("lock database");
    let repository = duplicate_hunter_pro_lib::database::repository::Repository::new(&connection);
    repository
        .create_scan_session(config, 1_700_000_000)
        .expect("create session")
        .id
}

fn process_metric(property: &str) -> Option<f64> {
    let process_id = std::process::id();
    let output = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("(Get-Process -Id {process_id}).{property}"),
        ])
        .output()
        .ok()?;
    String::from_utf8(output.stdout).ok()?.trim().parse().ok()
}

fn working_set_mib() -> Option<f64> {
    process_metric("WorkingSet64").map(|bytes| bytes / (1024.0 * 1024.0))
}

fn cpu_seconds() -> Option<f64> {
    process_metric("CPU")
}

fn run_scenario(label: &str, scan_dir: &TempDir, created: usize) {
    let context = test_context();
    let config = config_for(scan_dir.path());
    let scan_id = create_session(&context, &config);
    let options = ScanOptions {
        batch_size: 1_000,
        hash_reuse_policy: HashReusePolicy::Conservative,
        ..ScanOptions::default()
    };

    let working_set_before = working_set_mib();
    let cpu_before = cpu_seconds();
    let start = Instant::now();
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
    let cpu_after = cpu_seconds();
    let working_set_after = working_set_mib();

    let seconds = elapsed.as_secs_f64().max(f64::EPSILON);
    let hashed_mib = outcome.bytes_hashed as f64 / (1024.0 * 1024.0);
    let cpu_used = match (cpu_before, cpu_after) {
        (Some(before), Some(after)) => after - before,
        _ => 0.0,
    };
    println!(
        "{label}: created={created} saved={} hashed={} groups={} hashed_bytes={} elapsed={elapsed:?} => {:.0} files/s, {:.1} MiB/s hashing, working set {:.1} -> {:.1} MiB, cpu={:.2}s ({:.0}% of wall)",
        outcome.files_saved,
        outcome.files_hashed,
        outcome.duplicate_groups,
        outcome.bytes_hashed,
        outcome.files_saved as f64 / seconds,
        hashed_mib / seconds,
        working_set_before.unwrap_or(0.0),
        working_set_after.unwrap_or(0.0),
        cpu_used,
        if seconds > 0.0 {
            cpu_used / seconds * 100.0
        } else {
            0.0
        },
    );
}

fn write_file(path: PathBuf, size: usize, seed: u64) {
    let mut content = vec![0u8; size];
    let seed_bytes = seed.to_le_bytes();
    let prefix = content.len().min(seed_bytes.len());
    content[..prefix].copy_from_slice(&seed_bytes[..prefix]);
    fs::write(path, content).expect("write benchmark file");
}

// -------------------------------------------------------------------------
// Scenarios
// -------------------------------------------------------------------------

#[test]
#[ignore = "release benchmark"]
fn benchmark_10k_files() {
    let scan_dir = tempfile::tempdir().expect("scan dir");
    for directory in 0..100 {
        let path = scan_dir.path().join(format!("dir-{directory:03}"));
        fs::create_dir_all(&path).expect("create dir");
        for file in 0..100 {
            let index = directory * 100 + file;
            // 8 recurring sizes create large same-size groups; content comes
            // in identical pairs so hashing runs and groups are created.
            let size = 1024 + (index % 8) * 512;
            write_file(
                path.join(format!("file-{file:03}.bin")),
                size,
                (index / 2) as u64,
            );
        }
    }
    run_scenario("10k files (mixed sizes, pairs)", &scan_dir, 10_000);
}

#[test]
#[ignore = "release benchmark; takes a few minutes"]
fn benchmark_100k_files() {
    let scan_dir = tempfile::tempdir().expect("scan dir");
    for directory in 0..100 {
        let path = scan_dir.path().join(format!("dir-{directory:03}"));
        fs::create_dir_all(&path).expect("create dir");
        for file in 0..1_000 {
            let index = directory * 1_000 + file;
            write_file(
                path.join(format!("f-{file:04}.bin")),
                256,
                (index / 2) as u64,
            );
        }
    }
    run_scenario("100k files (256 B, pairs)", &scan_dir, 100_000);
}

#[test]
#[ignore = "release benchmark"]
fn benchmark_many_different_sizes() {
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let path = scan_dir.path().join("unique");
    fs::create_dir_all(&path).expect("create dir");
    for index in 0..2_000u64 {
        // Every file has a unique size: the size filter skips all hashing.
        write_file(
            path.join(format!("u-{index:04}.bin")),
            100 + index as usize,
            index,
        );
    }
    run_scenario("2k files, all unique sizes", &scan_dir, 2_000);
}

#[test]
#[ignore = "release benchmark"]
fn benchmark_large_same_size_group() {
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let path = scan_dir.path().join("same-size");
    fs::create_dir_all(&path).expect("create dir");
    for index in 0..100u64 {
        write_file(path.join(format!("s-{index:03}.bin")), 1024 * 1024, index);
    }
    run_scenario("100 x 1 MiB same size", &scan_dir, 100);
}

#[test]
#[ignore = "release benchmark"]
fn benchmark_real_large_files() {
    let scan_dir = tempfile::tempdir().expect("scan dir");
    let path = scan_dir.path().join("large");
    fs::create_dir_all(&path).expect("create dir");
    for index in 0..4u64 {
        // Real 50 MiB files (not sparse), in two identical pairs.
        write_file(
            path.join(format!("l-{index:02}.bin")),
            50 * 1024 * 1024,
            index / 2,
        );
    }
    run_scenario("4 x 50 MiB real files (2 pairs)", &scan_dir, 4);
}

/// Task 7 evaluation: raw parallel file hashing vs sequential.///
/// Caveat: after file creation the data is in the OS page cache, so this
/// measures CPU-bound hashing, not cold-disk I/O. It informs, but does not
/// alone justify, a parallel scan pipeline (which would also need a bounded
/// queue and a single SQLite writer).
#[test]
#[ignore = "release benchmark"]
fn benchmark_parallel_hashing_micro() {
    use duplicate_hunter_pro_lib::engine::hash_engine::{FileSnapshot, hash_file_verified};

    let scan_dir = tempfile::tempdir().expect("scan dir");
    let mut paths = Vec::new();
    for index in 0..40u64 {
        let path = scan_dir.path().join(format!("p-{index:02}.bin"));
        write_file(path.clone(), 1024 * 1024, index);
        paths.push(path);
    }
    let snapshots: Vec<FileSnapshot> = paths
        .iter()
        .map(|path| {
            let file = fs::File::open(path).expect("open snapshot");
            FileSnapshot::from_handle(&file).expect("snapshot")
        })
        .collect();

    // Sequential reference.
    let start = Instant::now();
    let mut buffer = vec![0u8; 1024 * 1024];
    for (path, expected) in paths.iter().zip(&snapshots) {
        let _ = hash_file_verified(path, expected, &mut buffer).expect("hash");
    }
    let sequential = start.elapsed();

    // 4 workers with independent buffers and a shared atomic cursor.
    let cursor = AtomicUsize::new(0);
    let start = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let mut buffer = vec![0u8; 1024 * 1024];
                loop {
                    let index = cursor.fetch_add(1, Ordering::Relaxed);
                    if index >= paths.len() {
                        break;
                    }
                    let _ = hash_file_verified(&paths[index], &snapshots[index], &mut buffer)
                        .expect("hash");
                }
            });
        }
    });
    let parallel = start.elapsed();

    println!(
        "parallel micro (40 x 1 MiB, page-cached): sequential={sequential:?}, 4 workers={parallel:?}, speedup={:.2}x",
        sequential.as_secs_f64() / parallel.as_secs_f64()
    );
}

/// Phase 2C.1: attributes the cost of a 10k-file scan to its phases and to
/// raw components (per-file open+read vs verified hashing vs SQLite writes),
/// so a bottleneck claim is numerical instead of guessed.
#[test]
#[ignore = "release benchmark"]
fn benchmark_bottleneck_breakdown() {
    use duplicate_hunter_pro_lib::database::repository::{FileHashUpdate, Repository};
    use duplicate_hunter_pro_lib::engine::hash_engine::{FileSnapshot, hash_file_verified};
    use duplicate_hunter_pro_lib::models::hash::Blake3Hash;
    use duplicate_hunter_pro_lib::models::scan::{FileScanStatus, NewFileEntry};

    // File count is configurable: DHP_BREAKDOWN_FILES (default 10,000).
    let file_count: usize = std::env::var("DHP_BREAKDOWN_FILES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(10_000);
    let directories = (file_count / 500).max(1);
    let files_per_directory = (file_count / directories).max(1);

    let scan_dir = tempfile::tempdir().expect("scan dir");
    let mut paths = Vec::new();
    for directory in 0..directories {
        let dir = scan_dir.path().join(format!("dir-{directory:02}"));
        fs::create_dir_all(&dir).expect("create dir");
        for file in 0..files_per_directory {
            let index = (directory * files_per_directory + file) as u64;
            let path = dir.join(format!("f-{file:04}.bin"));
            write_file(path.clone(), 256, index / 2);
            paths.push(path);
        }
    }
    let total = paths.len();

    // Raw component costs on a 1000-file sample, measured cold (before the
    // scan has touched the files) and warm (after), to separate first-open
    // cost from steady-state hashing.
    let sample = &paths[..1000.min(paths.len())];

    fn measure_components(label: &str, sample: &[PathBuf], snapshots: &[FileSnapshot]) {
        let start = Instant::now();
        for path in sample {
            use std::io::Read;
            let mut file = fs::File::open(path).expect("open");
            let mut buffer = [0u8; 4096];
            loop {
                let read = file.read(&mut buffer).expect("read");
                if read == 0 {
                    break;
                }
            }
        }
        let open_read = start.elapsed();

        let mut hash_buffer = vec![0u8; 1024 * 1024];
        let start = Instant::now();
        for (path, snapshot) in sample.iter().zip(snapshots) {
            let _ = hash_file_verified(path, snapshot, &mut hash_buffer).expect("hash");
        }
        let verified = start.elapsed();

        println!(
            "{label}: open+read={open_read:?} ({:.1} us/file), verified hash={verified:?} ({:.1} us/file)",
            open_read.as_secs_f64() * 1_000_000.0 / sample.len() as f64,
            verified.as_secs_f64() * 1_000_000.0 / sample.len() as f64
        );
    }

    let take_snapshots = |sample: &[PathBuf]| -> Vec<FileSnapshot> {
        sample
            .iter()
            .map(|path| {
                let file = fs::File::open(path).expect("open sample");
                FileSnapshot::from_handle(&file).expect("snapshot")
            })
            .collect()
    };

    let cold_snapshots = take_snapshots(sample);
    measure_components("components (cold, before scan)", sample, &cold_snapshots);

    let context = test_context();
    let config = config_for(scan_dir.path());
    let scan_id = create_session(&context, &config);
    let options = ScanOptions {
        batch_size: 1_000,
        hash_reuse_policy: HashReusePolicy::Conservative,
        ..ScanOptions::default()
    };
    let start = Instant::now();
    let outcome = run_scan(
        &context.database,
        scan_id,
        &config,
        &AtomicBool::new(false),
        &options,
        &mut |_| {},
    )
    .expect("breakdown scan");
    let elapsed = start.elapsed();
    println!(
        "full scan ({total} files): total={elapsed:?} traversal={}ms hashing={}ms (hash_file={}ms, hardlink_collapse={}ms) grouping={}ms hashed={} groups={}",
        outcome.timings.traversal_ms,
        outcome.timings.hashing_ms,
        outcome.timings.hash_file_ms,
        outcome.timings.hardlink_ms,
        outcome.timings.grouping_ms,
        outcome.files_hashed,
        outcome.duplicate_groups
    );

    // Second scan over the exact same files: separates cold-context cost
    // (first pass) from steady-state cost. Skipped for huge runs.
    if total <= 20_000 {
        let second_scan_id = create_session(&context, &config);
        let start = Instant::now();
        let second = run_scan(
            &context.database,
            second_scan_id,
            &config,
            &AtomicBool::new(false),
            &options,
            &mut |_| {},
        )
        .expect("second breakdown scan");
        let second_elapsed = start.elapsed();
        println!(
            "second scan ({total} files): total={second_elapsed:?} traversal={}ms hashing={}ms (hash_file={}ms, hardlink_collapse={}ms) grouping={}ms hashed={} groups={}",
            second.timings.traversal_ms,
            second.timings.hashing_ms,
            second.timings.hash_file_ms,
            second.timings.hardlink_ms,
            second.timings.grouping_ms,
            second.files_hashed,
            second.duplicate_groups
        );
    }

    // Same components after the scan (warm).
    let warm_snapshots = take_snapshots(sample);
    measure_components("components (warm, after scan)", sample, &warm_snapshots);

    // SQLite write components on 1000 rows.
    let db_context = test_context();
    let db_scan = create_session(&db_context, &config);
    let connection = db_context.database.connection().expect("lock database");
    let repository = Repository::new(&connection);

    let entries: Vec<NewFileEntry> = (0..1000u64)
        .map(|index| {
            let mut file = NewFileEntry::pending(
                format!(r"C:\data\db-{index:04}.bin"),
                format!("db-{index:04}.bin"),
                256,
            );
            file.file_identity = Some(format!("00000001:{index:016x}"));
            file
        })
        .collect();
    let start = Instant::now();
    repository
        .insert_files_batch(db_scan, &entries, 1_000)
        .expect("insert rows");
    let insert_time = start.elapsed();

    let updates: Vec<FileHashUpdate> = (1..=1000)
        .map(|id| FileHashUpdate {
            file_id: id,
            hash: Some(Blake3Hash::from_bytes([0x33; 32])),
            status: FileScanStatus::Hashed,
        })
        .collect();
    let start = Instant::now();
    repository
        .update_file_hashes(&updates)
        .expect("update rows");
    let update_time = start.elapsed();

    println!(
        "sqlite per 1000 rows: insert={insert_time:?} update_hashes={update_time:?} | extrapolated 100k: insert={:.1}s update={:.1}s",
        insert_time.as_secs_f64() * 100.0,
        update_time.as_secs_f64() * 100.0
    );
}

/// File-size sweep for standalone verified hashing (page-cached).
#[test]
#[ignore = "release benchmark"]
fn benchmark_hash_size_sweep() {
    use duplicate_hunter_pro_lib::engine::hash_engine::{FileSnapshot, hash_file_verified};

    for size in [256usize, 4 * 1024, 64 * 1024, 1024 * 1024, 5 * 1024 * 1024] {
        let scan_dir = tempfile::tempdir().expect("scan dir");
        // About 100 MiB per category, clamped to a sane file count.
        let count = (100 * 1024 * 1024 / size).clamp(4, 400);
        let mut paths = Vec::new();
        for index in 0..count {
            let path = scan_dir.path().join(format!("s-{index:04}.bin"));
            write_file(path.clone(), size, index as u64);
            paths.push(path);
        }
        let snapshots: Vec<FileSnapshot> = paths
            .iter()
            .map(|path| {
                let file = fs::File::open(path).expect("open");
                FileSnapshot::from_handle(&file).expect("snapshot")
            })
            .collect();

        let mut buffer = vec![0u8; 1024 * 1024];
        let start = Instant::now();
        for (path, snapshot) in paths.iter().zip(&snapshots) {
            let _ = hash_file_verified(path, snapshot, &mut buffer).expect("hash");
        }
        let elapsed = start.elapsed();
        let bytes = size as f64 * count as f64;
        println!(
            "size {:>8} B x {:>4}: {:>7.2} MiB/s, {:>8.1} us/file",
            size,
            count,
            bytes / (1024.0 * 1024.0) / elapsed.as_secs_f64(),
            elapsed.as_secs_f64() * 1e6 / count as f64
        );
    }
}

/// Phase 2D: worker scaling on warm caches (fair relative comparison on the
/// same tree). Cold-cache numbers per worker count would need one dataset per
/// run and are not claimed here.
#[test]
#[ignore = "release benchmark"]
fn benchmark_worker_scaling() {
    for count in [1_000usize, 5_000, 10_000, 20_000] {
        let scan_dir = tempfile::tempdir().expect("scan dir");
        let directories = (count / 500).max(1);
        let per_directory = (count / directories).max(1);
        for directory in 0..directories {
            let dir = scan_dir.path().join(format!("dir-{directory:03}"));
            fs::create_dir_all(&dir).expect("create dir");
            for file in 0..per_directory {
                let index = (directory * per_directory + file) as u64;
                write_file(dir.join(format!("f-{file:04}.bin")), 256, index / 2);
            }
        }

        let context = test_context();
        let config = config_for(scan_dir.path());

        // Warm-up scan so every worker count sees the same (warm) state.
        let warm_id = create_session(&context, &config);
        let _ = run_scan(
            &context.database,
            warm_id,
            &config,
            &AtomicBool::new(false),
            &ScanOptions::default(),
            &mut |_| {},
        )
        .expect("warm-up scan");

        println!("worker scaling ({count} files, warm cache, 256 B pairs):");
        for workers in [1usize, 2, 4, 8] {
            let scan_id = create_session(&context, &config);
            let options = ScanOptions {
                hash_workers: workers,
                ..ScanOptions::default()
            };
            let start = Instant::now();
            let outcome = run_scan(
                &context.database,
                scan_id,
                &config,
                &AtomicBool::new(false),
                &options,
                &mut |_| {},
            )
            .expect("scaling scan");
            let elapsed = start.elapsed();
            let writer_share = if outcome.timings.hashing_ms > 0 {
                outcome.timings.writer_busy_ms as f64 * 100.0 / outcome.timings.hashing_ms as f64
            } else {
                0.0
            };
            println!(
                "  workers={workers}: total={elapsed:?} hashing={}ms hash_file={}ms writer_busy={}ms ({writer_share:.1}%) groups={}",
                outcome.timings.hashing_ms,
                outcome.timings.hash_file_ms,
                outcome.timings.writer_busy_ms,
                outcome.duplicate_groups
            );
        }
    }
}

// -------------------------------------------------------------------------
// Phase 2E: large-scale validation
// -------------------------------------------------------------------------

/// Mixed dataset: unique files, duplicate pairs, multi-file groups, varied
/// sizes, empty files, unicode names and nested directories.
fn create_mixed_dataset(root: &std::path::Path, file_count: usize) -> usize {
    let directories = (file_count / 500).max(1);
    let per_directory = (file_count / directories).max(1);
    let mut created = 0usize;
    let mut index = 0usize;

    for directory_index in 0..directories {
        let directory = root.join(format!("dir-{directory_index:04}"));
        fs::create_dir_all(&directory).expect("create dir");
        let unicode_dir = directory.join("مجلد عربي");
        fs::create_dir_all(&unicode_dir).expect("create unicode dir");

        for file in 0..per_directory {
            let i = index;
            index += 1;
            match i % 10 {
                // Identical pair (two files, same content).
                5 | 6 => write_file(
                    directory.join(format!("pair-{file:04}.bin")),
                    1024,
                    (i / 10) as u64,
                ),
                // Multi-file group: 5 copies share a seed.
                7 => write_file(
                    directory.join(format!("group-{file:04}.bin")),
                    2048,
                    10_000 + (i / 50) as u64,
                ),
                // Empty file.
                8 => fs::write(directory.join(format!("empty-{file:04}.dat")), b"")
                    .expect("write empty"),
                // Unicode filename.
                9 => write_file(
                    unicode_dir.join(format!("ملف عربي {file:04}.txt")),
                    512,
                    i as u64,
                ),
                // Unique file with a varied size.
                _ => write_file(
                    directory.join(format!("unique-{file:04}.bin")),
                    256 + (i % 701),
                    i as u64,
                ),
            }
            created += 1;
        }
    }
    created
}

fn database_size_mib(context: &TestContext) -> f64 {
    let main_path = context.database.path().to_path_buf();
    let wal_path = PathBuf::from(format!("{}-wal", main_path.display()));
    let main = fs::metadata(&main_path).map(|m| m.len()).unwrap_or(0);
    let wal = fs::metadata(&wal_path).map(|m| m.len()).unwrap_or(0);
    (main + wal) as f64 / (1024.0 * 1024.0)
}

fn peak_working_set_mib() -> Option<f64> {
    process_metric("PeakWorkingSet64").map(|bytes| bytes / (1024.0 * 1024.0))
}

/// Structural and semantic checks after a scan: integrity, foreign keys,
/// hash lengths, group membership, no false positives and no missing members.
fn check_database_integrity(context: &TestContext, scan_id: i64) {
    let connection = context.database.connection().expect("lock database");

    let integrity: String = connection
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .expect("integrity check");
    assert_eq!(integrity, "ok", "SQLite integrity check");

    let foreign_key_violations: i64 = connection
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })
        .expect("foreign key check");
    assert_eq!(foreign_key_violations, 0, "foreign keys");

    let orphan_members: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM duplicate_group_members m
             LEFT JOIN files f ON f.id = m.file_id WHERE f.id IS NULL",
            [],
            |row| row.get(0),
        )
        .expect("orphan members");
    assert_eq!(orphan_members, 0, "no orphan group members");

    let count_mismatch: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM duplicate_groups g
             WHERE g.files_count !=
                   (SELECT COUNT(*) FROM duplicate_group_members m WHERE m.group_id = g.id)",
            [],
            |row| row.get(0),
        )
        .expect("files_count consistency");
    assert_eq!(count_mismatch, 0, "files_count matches membership");

    let bad_hashes: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM files
             WHERE blake3_hash IS NOT NULL AND length(blake3_hash) != 32",
            [],
            |row| row.get(0),
        )
        .expect("hash lengths");
    assert_eq!(bad_hashes, 0, "hashes are 32-byte BLOBs");

    let hashed_without_hash: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM files
             WHERE scan_status = 'hashed' AND blake3_hash IS NULL",
            [],
            |row| row.get(0),
        )
        .expect("status consistency");
    assert_eq!(hashed_without_hash, 0, "hashed rows carry a hash");

    let duplicate_rows: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM
                (SELECT scan_id, path FROM files GROUP BY scan_id, path HAVING COUNT(*) > 1)",
            [],
            |row| row.get(0),
        )
        .expect("duplicate rows");
    assert_eq!(duplicate_rows, 0, "no duplicate file records");

    // No false positives: every member really matches its group.
    let wrong_members: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM duplicate_group_members m
             JOIN files f ON f.id = m.file_id
             JOIN duplicate_groups g ON g.id = m.group_id
             WHERE f.blake3_hash != g.hash OR f.size != g.file_size",
            [],
            |row| row.get(0),
        )
        .expect("false positives");
    assert_eq!(wrong_members, 0, "no false-positive members");

    // No missing members: every hashed file with a grouped hash is a member.
    let missing_members: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM files f
             JOIN duplicate_groups g
               ON g.scan_id = f.scan_id AND g.hash = f.blake3_hash AND g.file_size = f.size
             LEFT JOIN duplicate_group_members m
               ON m.group_id = g.id AND m.file_id = f.id
             WHERE f.scan_id = ?1 AND f.scan_status = 'hashed' AND m.id IS NULL",
            [scan_id],
            |row| row.get(0),
        )
        .expect("missing members");
    assert_eq!(missing_members, 0, "no missing duplicate members");

    let status: String = connection
        .query_row(
            "SELECT status FROM scan_sessions WHERE id = ?1",
            [scan_id],
            |row| row.get(0),
        )
        .expect("session status");
    assert_eq!(status, "completed");
}

/// Phase 2E validation. Set DHP_VALIDATION_FILES to 10000, 50000 or 100000.
/// The first scan is cold; the others compare worker counts on a warm cache.
#[test]
#[ignore = "release validation: set DHP_VALIDATION_FILES and run with --ignored --nocapture"]
fn benchmark_large_scale_validation() {
    let file_count: usize = std::env::var("DHP_VALIDATION_FILES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(10_000);

    let scan_dir = tempfile::tempdir().expect("scan dir");
    let created = create_mixed_dataset(scan_dir.path(), file_count);
    println!("dataset: {created} files (mixed) created under a temporary directory");

    let context = test_context();
    let config = config_for(scan_dir.path());

    for (label, workers) in [
        ("cold 1 worker ", 1usize),
        ("warm 4 workers", 4),
        ("warm 1 worker ", 1),
    ] {
        let scan_id = create_session(&context, &config);
        let options = ScanOptions {
            hash_workers: workers,
            ..ScanOptions::default()
        };
        let cpu_before = cpu_seconds();
        let peak_before = peak_working_set_mib();
        let start = Instant::now();
        let outcome = run_scan(
            &context.database,
            scan_id,
            &config,
            &AtomicBool::new(false),
            &options,
            &mut |_| {},
        )
        .expect("validation scan");
        let elapsed = start.elapsed();
        let cpu_used = cpu_seconds().unwrap_or(0.0) - cpu_before.unwrap_or(0.0);
        let seconds = elapsed.as_secs_f64().max(f64::EPSILON);

        println!(
            "{label}: total={elapsed:?} traversal={}ms hashing={}ms (hash_file={}ms hardlink={}ms writer={}ms) grouping={}ms files={} hashed={} reused={} groups={} errors={} => {:.0} files/s cpu={:.2}s ({:.0}%) peak_ws={:.1} MiB db={:.2} MiB",
            outcome.timings.traversal_ms,
            outcome.timings.hashing_ms,
            outcome.timings.hash_file_ms,
            outcome.timings.hardlink_ms,
            outcome.timings.writer_busy_ms,
            outcome.timings.grouping_ms,
            outcome.files_saved,
            outcome.files_hashed,
            outcome.files_reused,
            outcome.duplicate_groups,
            outcome.errors,
            outcome.files_saved as f64 / seconds,
            cpu_used,
            if seconds > 0.0 {
                cpu_used / seconds * 100.0
            } else {
                0.0
            },
            peak_working_set_mib().unwrap_or(peak_before.unwrap_or(0.0)),
            database_size_mib(&context),
        );

        check_database_integrity(&context, scan_id);
        println!(
            "  integrity: ok (foreign keys, membership, counts, hash lengths, no duplicates, no false positives, no missing members)"
        );
    }
}
