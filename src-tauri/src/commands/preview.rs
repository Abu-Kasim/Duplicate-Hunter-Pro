//! File preview command: bounded, read-only image and text previews.

use std::sync::Arc;

use tauri::State;

use crate::preview::{FilePreview, PreviewError, preview_file};
use crate::state::AppState;

/// Returns a bounded preview for one file that exists in the database.
#[tauri::command]
pub async fn get_file_preview(
    state: State<'_, AppState>,
    file_id: i64,
) -> Result<FilePreview, PreviewError> {
    let database = Arc::clone(&state.database);
    tauri::async_runtime::spawn_blocking(move || preview_file(&database, file_id))
        .await
        .map_err(|error| PreviewError::TaskJoin(error.to_string()))?
}
