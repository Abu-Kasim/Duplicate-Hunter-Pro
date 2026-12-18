//! Integration tests for report exports (CSV, JSON, HTML).
//!
//! Exports are written inside temporary directories; no user file is touched.

use std::fs;
use std::sync::atomic::AtomicBool;

use duplicate_hunter_pro_lib::database::Database;
use duplicate_hunter_pro_lib::database::repository::Repository;
use duplicate_hunter_pro_lib::models::scan::ScanConfig;
use duplicate_hunter_pro_lib::reports::{ExportError, ExportFormat, export_scan_report};
use duplicate_hunter_pro_lib::scanner::runner::{ScanOptions, run_scan};
use tempfile::TempDir;

struct TestContext {
    database: Database,
    directory: TempDir,
}

fn test_context() -> TestContext {
    let directory = tempfile::tempdir().expect("temp dir");
    let database = Database::open(directory.path().join("exports.sqlite3")).expect("open database");
    TestContext {
        database,
        directory,
    }
}

fn scan_directory(context: &TestContext, root: &std::path::Path) -> i64 {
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

/// Three duplicate groups: an ASCII pair, a unicode pair, and an `&` pair.
fn create_dataset(root: &std::path::Path) {
    let unicode_dir = root.join("مجلد عربي");
    fs::create_dir_all(&unicode_dir).expect("create unicode dir");

    fs::write(root.join("a1.bin"), b"pair A").expect("a1");
    fs::write(root.join("a2.bin"), b"pair A").expect("a2");
    fs::write(unicode_dir.join("ملف أول.txt"), b"unicode pair").expect("u1");
    fs::write(unicode_dir.join("ملف ثانٍ.txt"), b"unicode pair").expect("u2");
    fs::write(root.join("x&1.bin"), b"ampersand pair").expect("x1");
    fs::write(root.join("x&2.bin"), b"ampersand pair").expect("x2");
}

#[test]
fn exports_csv_json_and_html_of_a_real_scan() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    create_dataset(scan_dir.path());
    let scan_id = scan_directory(&context, scan_dir.path());

    let export_dir = tempfile::tempdir().expect("export dir");

    // CSV: header + one row per duplicate member (3 groups x 2 files).
    let csv_path = export_dir.path().join("report.csv");
    let csv_size = export_scan_report(&context.database, scan_id, ExportFormat::Csv, &csv_path)
        .expect("csv export");
    assert!(csv_size > 0);
    let csv = fs::read_to_string(&csv_path).expect("read csv");
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(
        lines[0],
        "group_hash,group_size,group_files,file_path,file_name,file_extension,file_status,file_hash"
    );
    assert_eq!(lines.len(), 1 + 6, "six duplicate members");
    assert!(csv.contains("ملف أول.txt"), "unicode name preserved");
    assert!(csv.contains("x&1.bin"), "ampersand preserved");

    // JSON: valid document with the real summary and all members.
    let json_path = export_dir.path().join("report.json");
    export_scan_report(&context.database, scan_id, ExportFormat::Json, &json_path)
        .expect("json export");
    let json_text = fs::read_to_string(&json_path).expect("read json");
    let document: serde_json::Value = serde_json::from_str(&json_text).expect("valid JSON");
    assert!(
        document["application"]
            .as_str()
            .expect("application")
            .starts_with("Duplicate Hunter Pro")
    );
    assert_eq!(document["summary"]["groups"].as_u64(), Some(3));
    assert_eq!(document["summary"]["duplicateFiles"].as_u64(), Some(6));
    let groups = document["groups"].as_array().expect("groups array");
    assert_eq!(groups.len(), 3);
    for group in groups {
        assert_eq!(group["files"].as_array().expect("files").len(), 2);
    }
    assert!(document["errors"].as_array().expect("errors").is_empty());

    // HTML: escaped text, summary present, no raw ampersand from the name.
    let html_path = export_dir.path().join("report.html");
    export_scan_report(&context.database, scan_id, ExportFormat::Html, &html_path)
        .expect("html export");
    let html = fs::read_to_string(&html_path).expect("read html");
    assert!(html.contains("Duplicate Hunter Pro"));
    assert!(html.contains("x&amp;1.bin"), "ampersand names are escaped");
    assert!(!html.contains("x&1.bin"), "no raw ampersand from data");
    assert!(html.contains("ملف أول.txt"));

    // No temporary file is left next to the reports.
    for entry in fs::read_dir(export_dir.path()).expect("read export dir") {
        let name = entry
            .expect("entry")
            .file_name()
            .to_string_lossy()
            .to_string();
        assert!(!name.ends_with(".tmp"), "temporary file left: {name}");
    }
}

#[test]
fn csv_guards_formula_like_names() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    fs::write(scan_dir.path().join("=cmd.bin"), b"same content").expect("first");
    fs::write(scan_dir.path().join("other.bin"), b"same content").expect("second");
    let scan_id = scan_directory(&context, scan_dir.path());

    let csv_path = context.directory.path().join("formula.csv");
    export_scan_report(&context.database, scan_id, ExportFormat::Csv, &csv_path)
        .expect("csv export");
    let csv = fs::read_to_string(&csv_path).expect("read csv");
    assert!(csv.contains("'=cmd.bin"), "formula-like field is guarded");
    assert!(
        !csv.contains(",=cmd.bin"),
        "raw formula field is never written"
    );
}

#[test]
fn export_refuses_unknown_scan() {
    let context = test_context();
    let destination = context.directory.path().join("missing.json");
    let error = export_scan_report(&context.database, 999_999, ExportFormat::Json, &destination)
        .expect_err("unknown scan must fail");
    assert!(matches!(error, ExportError::ScanNotFound(999_999)));
    assert!(!destination.exists());
}

#[test]
fn export_overwrites_an_existing_destination_atomically() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    create_dataset(scan_dir.path());
    let scan_id = scan_directory(&context, scan_dir.path());

    let destination = context.directory.path().join("existing.json");
    fs::write(&destination, b"old content that must be replaced").expect("old file");

    export_scan_report(&context.database, scan_id, ExportFormat::Json, &destination)
        .expect("json export");
    let text = fs::read_to_string(&destination).expect("read");
    let parsed: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
    assert_eq!(parsed["summary"]["groups"].as_u64(), Some(3));
}

#[test]
fn export_contains_every_member_of_a_large_group() {
    let context = test_context();
    let scan_dir = tempfile::tempdir().expect("scan dir");
    for index in 0..250 {
        fs::write(
            scan_dir.path().join(format!("copy-{index:03}.bin")),
            b"same content",
        )
        .expect("write");
    }
    let scan_id = scan_directory(&context, scan_dir.path());

    let csv_path = context.directory.path().join("large.csv");
    export_scan_report(&context.database, scan_id, ExportFormat::Csv, &csv_path).expect("csv");
    let csv = fs::read_to_string(&csv_path).expect("read");
    assert_eq!(
        csv.lines().count(),
        1 + 250,
        "the UI preview cap must not affect exports"
    );
}
