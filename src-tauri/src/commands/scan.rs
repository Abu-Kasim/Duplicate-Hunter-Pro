//! Scan commands: drive listing, root validation, start and cancel.
//!
//! Start and cancel are the only state-changing commands; neither touches
//! user files. Scans run on a worker thread and report progress through the
//! `scan-progress` Tauri event.

use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};

use crate::database::repository::Repository;
use crate::database::{Database, DatabaseError};
use crate::models::filesystem::{DriveInfo, RootValidationReport};
use crate::models::scan::{ScanConfig, ScanProgress, ScanStatus, now_unix_timestamp};
use crate::scanner::runner::{self, ScanEngineError};
use crate::scanner::{drives, validation};
use crate::state::AppState;

/// Lists mounted drive roots with their type. The user must explicitly pick one.
#[tauri::command]
pub fn list_drives() -> Vec<DriveInfo> {
    drives::list_drives()
}

/// Validates candidate scan roots: existence, directory, readability,
/// duplicates and overlaps. Rejected paths are reported, never dropped.
#[tauri::command]
pub async fn validate_scan_roots(paths: Vec<String>) -> Result<RootValidationReport, String> {
    tauri::async_runtime::spawn_blocking(move || validation::validate_scan_roots(&paths))
        .await
        .map_err(|error| format!("validation task failed: {error}"))
}

/// Starts a real directory scan and returns its scan id.
///
/// Roots are validated again server-side (the frontend is never trusted), the
/// session is persisted, and a worker thread performs the traversal.
#[tauri::command]
pub async fn start_scan(
    app: AppHandle,
    state: State<'_, AppState>,
    config: ScanConfig,
) -> Result<i64, ScanEngineError> {
    if config.roots.is_empty() {
        return Err(ScanEngineError::InvalidRoots(
            "at least one root is required".to_string(),
        ));
    }

    // Re-validate roots off the main thread: network paths can block.
    let roots = config.roots.clone();
    let report =
        tauri::async_runtime::spawn_blocking(move || validation::validate_scan_roots(&roots))
            .await
            .map_err(|error| ScanEngineError::TaskStart(error.to_string()))?;
    if !report.rejected.is_empty() {
        let details = report
            .rejected
            .iter()
            .map(|issue| format!("{}: {}", issue.path, issue.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(ScanEngineError::InvalidRoots(details));
    }

    // Create the session and load the scan options from settings.
    let database = Arc::clone(&state.database);
    let session_config = config.clone();
    let (scan_id, options) = tauri::async_runtime::spawn_blocking(move || {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        let session = repository.create_scan_session(&session_config, now_unix_timestamp())?;
        let settings = repository.load_settings()?;
        let options = runner::ScanOptions {
            batch_size: (settings.batch_size as usize).clamp(1, 10_000),
            hash_reuse_policy: settings.hash_reuse_policy,
            hash_workers: usize::try_from(settings.hash_workers)
                .unwrap_or(1)
                .clamp(1, runner::MAX_HASH_WORKERS),
            ..runner::ScanOptions::default()
        };
        Ok::<_, DatabaseError>((session.id, options))
    })
    .await
    .map_err(|error| ScanEngineError::TaskStart(error.to_string()))??;

    // Reserve the single scan slot; a rejected start is recorded as failed.
    let cancel = match state.scans.try_start(scan_id) {
        Ok(cancel) => cancel,
        Err(error) => {
            mark_session_failed(Arc::clone(&state.database), scan_id).await;
            return Err(error);
        }
    };

    let database = Arc::clone(&state.database);
    let scans = Arc::clone(&state.scans);
    let app_handle = app.clone();
    std::thread::spawn(move || {
        let mut on_progress = |progress: &ScanProgress| {
            let _ = app_handle.emit("scan-progress", progress);
        };
        let result = runner::run_scan(
            &database,
            scan_id,
            &config,
            &cancel,
            &options,
            &mut on_progress,
        );
        if let Err(error) = result {
            eprintln!("scan {scan_id} failed: {error}");
        }
        scans.finish(scan_id);
    });

    Ok(scan_id)
}

/// Requests cooperative cancellation of a running scan.
/// Already persisted batches are kept.
#[tauri::command]
pub fn cancel_scan(state: State<'_, AppState>, scan_id: i64) -> Result<(), ScanEngineError> {
    state.scans.request_cancel(scan_id)
}

async fn mark_session_failed(database: Arc<Database>, scan_id: i64) {
    let _ = tauri::async_runtime::spawn_blocking(move || -> Result<(), DatabaseError> {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        repository.set_scan_status(scan_id, ScanStatus::Failed, Some(now_unix_timestamp()))
    })
    .await;
}
