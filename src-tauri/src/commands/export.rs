//! Report export command.
//!
//! The frontend asks the user for a destination with the native save dialog
//! and passes it here; the backend writes and verifies the report.

use std::path::PathBuf;
use std::sync::Arc;

use tauri::State;

use crate::reports::{ExportError, ExportFormat, export_scan_report as write_report};
use crate::state::AppState;

/// Exports one scan as CSV, JSON or HTML and returns the written size.
#[tauri::command]
pub async fn export_scan_report(
    state: State<'_, AppState>,
    scan_id: i64,
    format: String,
    destination: String,
) -> Result<u64, ExportError> {
    let export_format = ExportFormat::parse(&format)
        .ok_or_else(|| ExportError::UnsupportedFormat(format.clone()))?;
    let database = Arc::clone(&state.database);
    let destination = PathBuf::from(destination);

    tauri::async_runtime::spawn_blocking(move || {
        write_report(&database, scan_id, export_format, &destination)
    })
    .await
    .map_err(|error| ExportError::TaskJoin(error.to_string()))?
}
