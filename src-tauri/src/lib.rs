//! Duplicate Hunter Pro backend.
//!
//! The backend is a modular Tauri 2 application. Each module owns one
//! concern; see `docs/ARCHITECTURE.md` for the full picture.
//!
//! Phase 1 wires the domain models, the SQLite database (migrations +
//! repositories) and typed database commands. No scanning, hashing or file
//! operations exist yet.

pub mod commands;
pub mod database;
pub mod engine;
pub mod file_manager;
pub mod models;
pub mod preview;
pub mod reports;
pub mod scanner;
pub mod scheduler;
pub mod state;

use std::sync::Arc;

use tauri::Manager;

use crate::database::Database;
use crate::database::repository::Repository;
use crate::models::scan::now_unix_timestamp;
use crate::state::{AppState, ScanManager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_uri_scheme_protocol("dhpmedia", |context, request| {
            // Only a database file id crosses the boundary; the path comes
            // from the database inside serve_media.
            let app_handle = context.app_handle();
            let state = app_handle.state::<AppState>();
            let requested = request.uri().path().trim_matches('/').parse::<i64>().ok();
            let range = request
                .headers()
                .get("range")
                .and_then(|value| value.to_str().ok());

            let Some(file_id) = requested else {
                return tauri::http::Response::builder()
                    .status(400)
                    .body(b"invalid file id".to_vec())
                    .expect("static response");
            };

            match crate::preview::media::serve_media(
                &state.database,
                file_id,
                range,
                request.method() != tauri::http::Method::HEAD,
            ) {
                Ok(mut response) => {
                    // The page origin (tauri.localhost) differs from this
                    // protocol origin (dhpmedia.localhost); fetch() such as
                    // pdf.js needs CORS on the response. Media elements do not.
                    response.headers_mut().insert(
                        "access-control-allow-origin",
                        tauri::http::HeaderValue::from_static("*"),
                    );
                    response
                }
                Err(error) => tauri::http::Response::builder()
                    .status(500)
                    .body(error.to_string().into_bytes())
                    .expect("static response"),
            }
        })
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let database = Database::open(data_dir.join("dhp.sqlite3"))?;

            // Crash recovery: sessions left pending/running/paused by a
            // previous process are marked failed (never completed), keeping
            // their committed files, hashes and duplicate groups. Idempotent.
            {
                let connection = database.connection()?;
                let repository = Repository::new(&connection);
                let recovered = repository.fail_interrupted_scans(now_unix_timestamp())?;
                if recovered > 0 {
                    eprintln!("recovered {recovered} interrupted scan session(s)");
                }
            }

            // Quarantine folder and reconciliation of interrupted file
            // operations. Ambiguous states are marked failed and kept for
            // review; nothing is deleted. Idempotent.
            let quarantine_dir =
                data_dir.join(crate::file_manager::quarantine::QUARANTINE_DIR_NAME);
            std::fs::create_dir_all(&quarantine_dir)?;
            let file_recovery =
                crate::file_manager::quarantine::recover_interrupted_operations(&database)?;
            if file_recovery.operations > 0 {
                eprintln!(
                    "reconciled {} interrupted file operation(s)",
                    file_recovery.operations
                );
            }

            app.manage(AppState {
                database: Arc::new(database),
                scans: Arc::new(ScanManager::new()),
                quarantine_dir,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::get_app_info,
            commands::database::list_scan_sessions,
            commands::database::get_scan_session,
            commands::database::get_settings,
            commands::database::save_settings,
            commands::database::get_duplicate_summary,
            commands::database::get_duplicate_results,
            commands::database::get_group_files,
            commands::database::list_quarantine_items,
            commands::scan::list_drives,
            commands::scan::validate_scan_roots,
            commands::scan::start_scan,
            commands::scan::cancel_scan,
            commands::file_operations::quarantine_files,
            commands::file_operations::restore_quarantine_items,
            commands::file_operations::purge_quarantine_items,
            commands::export::export_scan_report,
            commands::preview::get_file_preview,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tauri application");
}
