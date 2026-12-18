use crate::models::app::AppInfo;

/// Returns application and platform information. Read-only and side-effect free.
#[tauri::command]
pub fn get_app_info() -> AppInfo {
    AppInfo::current()
}
