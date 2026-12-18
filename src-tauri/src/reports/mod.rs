//! Report exports for one scan: CSV, JSON and HTML.
//!
//! Exports are written to a temporary file next to the destination and
//! renamed only after the whole report was written and flushed, so a failure
//! never leaves a half-written report behind.
//!
//! Group data is streamed page by page; no format loads the whole scan into
//! memory. All text fields are escaped for their format (CSV quoting and
//! formula-injection guarding, JSON encoding, HTML escaping).

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use serde::ser::{Serialize, SerializeStruct, Serializer};

use crate::database::repository::{PageRequest, Repository};
use crate::database::{Database, DatabaseError};
use crate::models::app::APP_NAME;
use crate::models::scan::{DuplicateGroupView, DuplicateSummary, ScanSession, now_unix_timestamp};

/// Rows per page when streaming groups or errors.
const EXPORT_PAGE_SIZE: u32 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Csv,
    Json,
    Html,
}

impl ExportFormat {
    /// Parses a frontend format name (case-insensitive).
    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "csv" => Some(Self::Csv),
            "json" => Some(Self::Json),
            "html" => Some(Self::Html),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Html => "html",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error(transparent)]
    Database(#[from] DatabaseError),

    #[error("scan {0} was not found")]
    ScanNotFound(i64),

    #[error("unsupported export format: {0}")]
    UnsupportedFormat(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("background export task failed: {0}")]
    TaskJoin(String),
}

impl ExportError {
    /// Stable machine-readable code exposed to the frontend.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Database(_) => "database",
            Self::ScanNotFound(_) => "scan_not_found",
            Self::UnsupportedFormat(_) => "unsupported_format",
            Self::Io(_) => "io",
            Self::TaskJoin(_) => "task_join",
        }
    }
}

impl Serialize for ExportError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("ExportError", 2)?;
        state.serialize_field("code", self.code())?;
        state.serialize_field("message", &self.to_string())?;
        state.end()
    }
}

/// Writes a report for `scan_id` to `destination` and returns its size.
pub fn export_scan_report(
    database: &Database,
    scan_id: i64,
    format: ExportFormat,
    destination: &Path,
) -> Result<u64, ExportError> {
    let session = {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        repository
            .get_scan_session(scan_id)?
            .ok_or(ExportError::ScanNotFound(scan_id))?
    };
    let summary = {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        repository.summarize_duplicate_groups(scan_id)?
    };

    let file_name = destination
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| format!("export.{}", format.extension()));
    let temporary = destination.with_file_name(format!("{file_name}.tmp"));

    let file = File::create(&temporary)?;
    let mut writer = BufWriter::new(file);

    let result = match format {
        ExportFormat::Csv => write_csv(database, &mut writer, scan_id),
        ExportFormat::Json => write_json(database, &mut writer, scan_id, &session, &summary),
        ExportFormat::Html => write_html(database, &mut writer, scan_id, &session, &summary),
    };

    match result {
        Ok(()) => {
            writer.flush()?;
            let file = writer
                .into_inner()
                .map_err(|error| ExportError::Io(error.into_error()))?;
            file.sync_all()?;
            drop(file);
            let size = std::fs::metadata(&temporary)?.len();
            std::fs::rename(&temporary, destination)?;
            Ok(size)
        }
        Err(error) => {
            drop(writer);
            let _ = std::fs::remove_file(&temporary);
            Err(error)
        }
    }
}

/// Streams every group (with members) page by page.
fn for_each_group_page(
    database: &Database,
    scan_id: i64,
    mut action: impl FnMut(&[DuplicateGroupView]) -> Result<(), ExportError>,
) -> Result<(), ExportError> {
    let mut page = 1u32;
    loop {
        let (items, total_items, page_size) = {
            let connection = database.connection()?;
            let repository = Repository::new(&connection);
            let groups = repository.query_duplicate_groups(
                scan_id,
                Default::default(),
                PageRequest::new(page, EXPORT_PAGE_SIZE)?,
            )?;
            let group_ids: Vec<i64> = groups.items.iter().map(|group| group.id).collect();
            let mut members = repository.list_group_files_batched(&group_ids)?;
            let mut items = Vec::with_capacity(groups.items.len());
            for group in groups.items {
                let files = members.remove(&group.id).unwrap_or_default();
                items.push(DuplicateGroupView { group, files });
            }
            (items, groups.total_items, groups.page_size)
        };

        if items.is_empty() {
            break;
        }
        action(&items)?;
        if u64::from(page) * u64::from(page_size) >= total_items {
            break;
        }
        page += 1;
    }
    Ok(())
}

/// Streams every scan error page by page.
fn for_each_error_page(
    database: &Database,
    scan_id: i64,
    mut action: impl FnMut(&[crate::models::scan::ScanError]) -> Result<(), ExportError>,
) -> Result<(), ExportError> {
    let mut page = 1u32;
    loop {
        let result = {
            let connection = database.connection()?;
            let repository = Repository::new(&connection);
            repository.list_scan_errors(scan_id, PageRequest::new(page, EXPORT_PAGE_SIZE)?)?
        };
        if result.items.is_empty() {
            break;
        }
        action(&result.items)?;
        if u64::from(page) * u64::from(result.page_size) >= result.total_items {
            break;
        }
        page += 1;
    }
    Ok(())
}

// -------------------------------------------------------------------------
// CSV
// -------------------------------------------------------------------------

/// Escapes one CSV field and guards against spreadsheet formula injection.
pub fn csv_field(value: &str) -> String {
    let guarded = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_string()
    };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

fn write_csv(
    database: &Database,
    writer: &mut impl Write,
    scan_id: i64,
) -> Result<(), ExportError> {
    writeln!(
        writer,
        "group_hash,group_size,group_files,file_path,file_name,file_extension,file_status,file_hash"
    )?;
    for_each_group_page(database, scan_id, |groups| {
        for view in groups {
            for file in &view.files {
                writeln!(
                    writer,
                    "{},{},{},{},{},{},{},{}",
                    csv_field(&view.group.hash.to_hex()),
                    view.group.file_size,
                    view.group.files_count,
                    csv_field(&file.path),
                    csv_field(&file.name),
                    csv_field(file.extension.as_deref().unwrap_or("")),
                    csv_field(file.scan_status.as_str()),
                    csv_field(
                        &file
                            .blake3_hash
                            .map(|hash| hash.to_hex())
                            .unwrap_or_default()
                    ),
                )?;
            }
        }
        Ok(())
    })
}

// -------------------------------------------------------------------------
// JSON
// -------------------------------------------------------------------------

fn write_json(
    database: &Database,
    writer: &mut impl Write,
    scan_id: i64,
    session: &ScanSession,
    summary: &DuplicateSummary,
) -> Result<(), ExportError> {
    let json = |value: &str| -> Result<String, ExportError> {
        serde_json::to_string(value).map_err(|error| ExportError::Io(std::io::Error::other(error)))
    };

    writeln!(writer, "{{")?;
    writeln!(
        writer,
        "  \"application\": {},",
        json(&format!("{APP_NAME} {}", env!("CARGO_PKG_VERSION")))?
    )?;
    writeln!(writer, "  \"generatedAt\": {},", now_unix_timestamp())?;
    writeln!(writer, "  \"scan\": {},", serialize_json(session)?)?;
    writeln!(writer, "  \"summary\": {},", serialize_json(summary)?)?;

    write!(writer, "  \"groups\": [")?;
    let mut first_group = true;
    for_each_group_page(database, scan_id, |groups| {
        for view in groups {
            if !first_group {
                write!(writer, ",")?;
            }
            first_group = false;
            write!(writer, "\n    {}", serialize_json(view)?)?;
        }
        Ok(())
    })?;
    writeln!(writer, "\n  ],")?;

    write!(writer, "  \"errors\": [")?;
    let mut first_error = true;
    for_each_error_page(database, scan_id, |errors| {
        for error in errors {
            if !first_error {
                write!(writer, ",")?;
            }
            first_error = false;
            write!(writer, "\n    {}", serialize_json(error)?)?;
        }
        Ok(())
    })?;
    writeln!(writer, "\n  ]")?;
    writeln!(writer, "}}")?;
    Ok(())
}

fn serialize_json<T: serde::Serialize>(value: &T) -> Result<String, ExportError> {
    serde_json::to_string(value).map_err(|error| ExportError::Io(std::io::Error::other(error)))
}

// -------------------------------------------------------------------------
// HTML
// -------------------------------------------------------------------------

/// Escapes text for HTML element content and attribute values.
pub fn html_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn write_html(
    database: &Database,
    writer: &mut impl Write,
    scan_id: i64,
    session: &ScanSession,
    summary: &DuplicateSummary,
) -> Result<(), ExportError> {
    let e = html_escape;

    writeln!(writer, "<!doctype html>")?;
    writeln!(writer, "<html lang=\"en\"><head><meta charset=\"utf-8\">")?;
    writeln!(writer, "<title>{} - duplicate report</title>", e(APP_NAME))?;
    writeln!(
        writer,
        "<style>body{{font-family:Segoe UI,system-ui,sans-serif;margin:2rem;color:#111}}h1{{font-size:1.3rem}}h2{{font-size:1.05rem;margin-top:2rem}}table{{border-collapse:collapse;width:100%;font-size:.85rem}}td,th{{border:1px solid #ddd;padding:.35rem .5rem;text-align:left}}code{{font-family:Consolas,monospace}}.muted{{color:#666}}</style>"
    )?;
    writeln!(writer, "</head><body>")?;
    writeln!(writer, "<h1>{} - duplicate report</h1>", e(APP_NAME))?;
    writeln!(
        writer,
        "<p class=\"muted\">Scan #{} - {} - exported {}</p>",
        session.id,
        e(&session.status.to_string()),
        now_unix_timestamp()
    )?;
    writeln!(writer, "<p class=\"muted\">Roots:</p><ul>")?;
    for root in &session.root_paths {
        writeln!(writer, "<li><code dir=\"ltr\">{}</code></li>", e(root))?;
    }
    writeln!(writer, "</ul>")?;

    writeln!(writer, "<h2>Summary</h2>")?;
    writeln!(
        writer,
        "<table><tr><th>Duplicate groups</th><th>Duplicate files</th><th>Total duplicate storage</th><th>Potential recoverable</th></tr>"
    )?;
    writeln!(
        writer,
        "<tr><td>{}</td><td>{}</td><td>{} B</td><td>{} B</td></tr></table>",
        summary.groups, summary.duplicate_files, summary.total_bytes, summary.recoverable_bytes
    )?;

    writeln!(writer, "<h2>Duplicate groups</h2>")?;
    for_each_group_page(database, scan_id, |groups| {
        for view in groups {
            writeln!(
                writer,
                "<h3><code dir=\"ltr\">{}</code> - {} B - {} copies</h3>",
                e(&view.group.hash.to_hex()),
                view.group.file_size,
                view.group.files_count
            )?;
            writeln!(writer, "<table><tr><th>Path</th><th>Size</th></tr>")?;
            for file in &view.files {
                writeln!(
                    writer,
                    "<tr><td><code dir=\"ltr\">{}</code></td><td>{} B</td></tr>",
                    e(&file.path),
                    file.size
                )?;
            }
            writeln!(writer, "</table>")?;
        }
        Ok(())
    })?;

    writeln!(writer, "<h2>Scan errors</h2>")?;
    writeln!(
        writer,
        "<table><tr><th>Path</th><th>Code</th><th>Message</th></tr>"
    )?;
    for_each_error_page(database, scan_id, |errors| {
        for error in errors {
            writeln!(
                writer,
                "<tr><td><code dir=\"ltr\">{}</code></td><td>{}</td><td>{}</td></tr>",
                e(&error.path),
                e(&error.error_code),
                e(&error.error_message)
            )?;
        }
        Ok(())
    })?;
    writeln!(writer, "</table></body></html>")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_escapes_and_guards_formulas() {
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(csv_field("with,comma"), "\"with,comma\"");
        assert_eq!(csv_field("with \"quote\""), "\"with \"\"quote\"\"\"");
        assert_eq!(csv_field("line\nbreak"), "\"line\nbreak\"");
        assert_eq!(csv_field("=cmd()"), "'=cmd()");
        assert_eq!(csv_field("+1"), "'+1");
        assert_eq!(csv_field("@SUM"), "'@SUM");
        // Arabic text is preserved as-is.
        assert_eq!(csv_field("ملف عربي"), "ملف عربي");
    }

    #[test]
    fn html_escapes_injection() {
        assert_eq!(
            html_escape("<script>alert('x') & \"y\"</script>"),
            "&lt;script&gt;alert(&#39;x&#39;) &amp; &quot;y&quot;&lt;/script&gt;"
        );
        assert_eq!(html_escape("ملف عربي"), "ملف عربي");
    }
}
