//! Database-backed commands exposed to the frontend.
//!
//! Only safe, typed operations are exposed here. There is deliberately no
//! command that executes arbitrary SQL. Every handler runs its blocking
//! database work on a dedicated worker thread via `spawn_blocking`, so the
//! application window never blocks on SQLite.

use std::sync::Arc;

use tauri::State;

use crate::database::repository::{DuplicateGroupFilter, Page, PageRequest, Repository};
use crate::database::{Database, DatabaseError};
use crate::models::operations::QuarantineItem;
use crate::models::scan::{
    DuplicateGroupOrder, DuplicateGroupView, DuplicateSummary, FileEntry, ScanSession,
    now_unix_timestamp,
};
use crate::models::settings::ApplicationSettings;
use crate::state::AppState;

/// Runs `task` with a locked repository on a blocking worker thread.
async fn run_database_task<T, F>(database: Arc<Database>, task: F) -> Result<T, DatabaseError>
where
    T: Send + 'static,
    F: for<'r> FnOnce(&Repository<'r>) -> Result<T, DatabaseError> + Send + 'static,
{
    let joined = tauri::async_runtime::spawn_blocking(move || {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        task(&repository)
    })
    .await;

    match joined {
        Ok(result) => result,
        Err(error) => Err(DatabaseError::TaskJoin(error.to_string())),
    }
}

/// Lists persisted scan sessions, newest first.
#[tauri::command]
pub async fn list_scan_sessions(
    state: State<'_, AppState>,
    page: u32,
    page_size: u32,
) -> Result<Page<ScanSession>, DatabaseError> {
    let request = PageRequest::new(page, page_size)?;
    run_database_task(Arc::clone(&state.database), move |repository| {
        repository.list_scan_sessions(request)
    })
    .await
}

/// Reads one scan session (or `null` when it does not exist).
#[tauri::command]
pub async fn get_scan_session(
    state: State<'_, AppState>,
    scan_id: i64,
) -> Result<Option<ScanSession>, DatabaseError> {
    run_database_task(Arc::clone(&state.database), move |repository| {
        repository.get_scan_session(scan_id)
    })
    .await
}

/// Loads typed application settings.
#[tauri::command]
pub async fn get_settings(
    state: State<'_, AppState>,
) -> Result<ApplicationSettings, DatabaseError> {
    run_database_task(Arc::clone(&state.database), |repository| {
        repository.load_settings()
    })
    .await
}

/// Persists typed application settings atomically.
#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    settings: ApplicationSettings,
) -> Result<(), DatabaseError> {
    run_database_task(Arc::clone(&state.database), move |repository| {
        repository.save_settings(&settings, now_unix_timestamp())
    })
    .await
}

/// Aggregate counters over the duplicate groups of one scan.
#[tauri::command]
pub async fn get_duplicate_summary(
    state: State<'_, AppState>,
    scan_id: i64,
) -> Result<DuplicateSummary, DatabaseError> {
    run_database_task(Arc::clone(&state.database), move |repository| {
        repository.summarize_duplicate_groups(scan_id)
    })
    .await
}

/// One page of quarantine records with their member files.
#[tauri::command]
pub async fn list_quarantine_items(
    state: State<'_, AppState>,
    page: u32,
    page_size: u32,
) -> Result<Page<QuarantineItem>, DatabaseError> {
    let request = PageRequest::new(page, page_size)?;
    run_database_task(Arc::clone(&state.database), move |repository| {
        repository.list_quarantine_items(request)
    })
    .await
}
/// Maximum members sent per group to the UI; the rest load on demand with
/// `get_group_files`. Keeps the rendered DOM bounded for huge groups.
pub const MEMBER_PREVIEW_LIMIT: usize = 100;

/// One page of duplicate groups with their member files.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn get_duplicate_results(
    state: State<'_, AppState>,
    scan_id: i64,
    page: u32,
    page_size: u32,
    min_file_size: Option<u64>,
    min_files: Option<u32>,
    order: Option<DuplicateGroupOrder>,
) -> Result<Page<DuplicateGroupView>, DatabaseError> {
    let request = PageRequest::new(page, page_size)?;
    let filter = DuplicateGroupFilter {
        min_file_size,
        min_files,
        order: order.unwrap_or_default(),
    };
    run_database_task(Arc::clone(&state.database), move |repository| {
        let groups = repository.query_duplicate_groups(scan_id, filter, request)?;
        let group_ids: Vec<i64> = groups.items.iter().map(|group| group.id).collect();
        let mut members = repository.list_group_files_batched(&group_ids)?;
        let mut items = Vec::with_capacity(groups.items.len());
        for group in groups.items {
            let mut files = members.remove(&group.id).unwrap_or_default();
            files.truncate(MEMBER_PREVIEW_LIMIT);
            items.push(DuplicateGroupView { group, files });
        }
        Ok(Page {
            items,
            page: groups.page,
            page_size: groups.page_size,
            total_items: groups.total_items,
        })
    })
    .await
}

/// One page of the member files of a single group.
#[tauri::command]
pub async fn get_group_files(
    state: State<'_, AppState>,
    group_id: i64,
    page: u32,
    page_size: u32,
) -> Result<Page<FileEntry>, DatabaseError> {
    let request = PageRequest::new(page, page_size)?;
    run_database_task(Arc::clone(&state.database), move |repository| {
        repository.list_group_files_page(group_id, request)
    })
    .await
}
