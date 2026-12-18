//! Quarantine, restore and purge commands.
//!
//! The frontend must ask the user for explicit confirmation before calling
//! these. Purge permanently deletes quarantined files only.

use std::sync::Arc;

use tauri::State;

use crate::file_manager::FileOperationError;
use crate::file_manager::purge;
use crate::file_manager::quarantine;
use crate::models::operations::{PurgeOutcome, QuarantineOutcome, RestoreOutcome};
use crate::state::AppState;

/// Moves the given file rows into quarantine after full verification.
#[tauri::command]
pub async fn quarantine_files(
    state: State<'_, AppState>,
    file_ids: Vec<i64>,
) -> Result<QuarantineOutcome, FileOperationError> {
    let database = Arc::clone(&state.database);
    let quarantine_dir = state.quarantine_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        quarantine::quarantine_files(&database, &quarantine_dir, &file_ids)
    })
    .await
    .map_err(|error| FileOperationError::TaskJoin(error.to_string()))?
}

/// Restores quarantined items to their original paths (never overwrites).
#[tauri::command]
pub async fn restore_quarantine_items(
    state: State<'_, AppState>,
    item_ids: Vec<i64>,
) -> Result<RestoreOutcome, FileOperationError> {
    let database = Arc::clone(&state.database);
    let quarantine_dir = state.quarantine_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        quarantine::restore_quarantine_items(&database, &quarantine_dir, &item_ids)
    })
    .await
    .map_err(|error| FileOperationError::TaskJoin(error.to_string()))?
}

/// Permanently deletes quarantine items after verification.
/// The frontend must ask for explicit confirmation first.
#[tauri::command]
pub async fn purge_quarantine_items(
    state: State<'_, AppState>,
    item_ids: Vec<i64>,
) -> Result<PurgeOutcome, FileOperationError> {
    let database = Arc::clone(&state.database);
    let quarantine_dir = state.quarantine_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        purge::purge_quarantine_items(&database, &quarantine_dir, &item_ids)
    })
    .await
    .map_err(|error| FileOperationError::TaskJoin(error.to_string()))?
}
