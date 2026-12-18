//! Permanent purge of quarantined files.
//!
//! Only files recorded in `quarantine_items` and physically inside the
//! quarantine folder can be deleted. The file is opened ONCE, its real path
//! (from the handle) is checked against the quarantine folder, its content is
//! verified through the same handle, and it is deleted through that handle -
//! the path is never used again after opening.
//!
//! This is ordinary file deletion. It makes no claim of physical erasure:
//! Windows deletion plus SSD wear levelling means the bytes may persist on
//! the medium. Secure erase is deliberately not implemented.

use std::fs;
use std::path::Path;

use crate::database::Database;
use crate::database::repository::Repository;
use crate::models::operations::{
    FileOperationFailure, OperationStatus, OperationType, PurgeOutcome, QuarantineStatus,
};
use crate::models::scan::now_unix_timestamp;
use crate::scanner::paths::{comparison_key, is_ancestor_or_same};

use super::error::FileOperationError;
use super::handle_ops;
use super::quarantine::verify_open_file_hash;
use super::transfer::TRANSFER_BUFFER_SIZE;

/// Permanently deletes the given quarantine items.
///
/// Per-file results are independent: one failure never stops the others.
/// Items are only purged when they are `quarantined`, live inside the
/// quarantine folder, are regular files and still match their recorded hash.
pub fn purge_quarantine_items(
    database: &Database,
    quarantine_dir: &Path,
    item_ids: &[i64],
) -> Result<PurgeOutcome, FileOperationError> {
    let now = now_unix_timestamp();

    // The operation row is written BEFORE anything is deleted.
    let operation = {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        let details = serde_json::json!({ "items": item_ids }).to_string();
        repository.create_operation(OperationType::Purge, now, Some(&details))?
    };

    let canonical_quarantine_dir = match fs::canonicalize(quarantine_dir) {
        Ok(path) => path,
        Err(_) => {
            let connection = database.connection()?;
            let repository = Repository::new(&connection);
            repository.complete_operation(
                operation.id,
                OperationStatus::Failed,
                now_unix_timestamp(),
            )?;
            return Ok(PurgeOutcome {
                operation_id: operation.id,
                purged: Vec::new(),
                failed: item_ids
                    .iter()
                    .map(|id| FileOperationFailure {
                        path: format!("quarantine item {id}"),
                        message: "quarantine folder is missing".to_string(),
                    })
                    .collect(),
            });
        }
    };

    let mut purged: Vec<i64> = Vec::new();
    let mut failures: Vec<FileOperationFailure> = Vec::new();
    let mut hash_buffer = vec![0u8; TRANSFER_BUFFER_SIZE.min(1024 * 1024)];

    for item_id in item_ids {
        let item = {
            let connection = database.connection()?;
            let repository = Repository::new(&connection);
            repository.get_quarantine_item(*item_id)?
        };
        let Some(item) = item else {
            failures.push(FileOperationFailure {
                path: format!("quarantine item {item_id}"),
                message: "quarantine row no longer exists".to_string(),
            });
            continue;
        };

        // Only a quarantined item in a confirmed state may be purged.
        if item.status != QuarantineStatus::Quarantined {
            failures.push(FileOperationFailure {
                path: item.original_path.clone(),
                message: format!("item status is '{}'; refusing to purge", item.status),
            });
            continue;
        }

        // Open once: containment, verification and deletion use this handle.
        let mut opened = match handle_ops::open_for_operation(Path::new(&item.quarantine_path)) {
            Ok(opened) => opened,
            Err(error) => {
                failures.push(FileOperationFailure {
                    path: item.original_path.clone(),
                    message: error.to_string(),
                });
                continue;
            }
        };

        // Containment is checked on the real path of the open file.
        let real_path = match opened.final_path() {
            Ok(path) => path,
            Err(error) => {
                failures.push(FileOperationFailure {
                    path: item.original_path.clone(),
                    message: error.to_string(),
                });
                continue;
            }
        };
        let real_key = comparison_key(&real_path.to_string_lossy());
        let quarantine_key = comparison_key(&canonical_quarantine_dir.to_string_lossy());
        if !is_ancestor_or_same(&quarantine_key, &real_key) {
            failures.push(FileOperationFailure {
                path: item.original_path.clone(),
                message: "refusing to delete a path outside the quarantine folder".to_string(),
            });
            continue;
        }

        // Directories are never deleted.
        if !opened
            .file()
            .metadata()
            .map(|metadata| metadata.is_file())
            .unwrap_or(false)
        {
            failures.push(FileOperationFailure {
                path: item.original_path.clone(),
                message: "quarantined path is not a regular file".to_string(),
            });
            continue;
        }

        // Re-verify size and content hash through the handle.
        let Some(expected_hash) = item.file_hash else {
            failures.push(FileOperationFailure {
                path: item.original_path.clone(),
                message: "no recorded hash; refusing to purge".to_string(),
            });
            continue;
        };
        match verify_open_file_hash(&mut opened, expected_hash, item.file_size, &mut hash_buffer) {
            Ok(true) => {}
            Ok(false) => {
                failures.push(FileOperationFailure {
                    path: item.original_path.clone(),
                    message: "quarantined copy no longer matches its recorded hash".to_string(),
                });
                continue;
            }
            Err(error) => {
                failures.push(FileOperationFailure {
                    path: item.original_path.clone(),
                    message: error.to_string(),
                });
                continue;
            }
        }

        // Delete the open file object, then record the result.
        match opened.delete() {
            Ok(()) => {
                let connection = database.connection()?;
                let repository = Repository::new(&connection);
                repository.update_quarantine_item_status(
                    item.id,
                    QuarantineStatus::Purged,
                    None,
                )?;
                purged.push(item.id);
            }
            Err(error) => failures.push(FileOperationFailure {
                path: item.original_path.clone(),
                message: format!("could not delete: {error}"),
            }),
        }
    }

    let final_status = if failures.is_empty() {
        OperationStatus::Completed
    } else {
        OperationStatus::Failed
    };
    {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        repository.complete_operation(operation.id, final_status, now_unix_timestamp())?;
    }

    Ok(PurgeOutcome {
        operation_id: operation.id,
        purged,
        failed: failures,
    })
}
