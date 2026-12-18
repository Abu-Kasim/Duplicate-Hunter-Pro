//! Safe quarantine engine.
//!
//! Protocol per file:
//!   1. the file row is loaded and re-verified (size, mtime, identity and a
//!      fresh BLAKE3 hash must match the scan record);
//!   2. at least one copy of the hash must remain in its scan;
//!   3. the quarantine item row is written **before** the move, so a crash
//!      leaves enough information for startup reconciliation;
//!   4. the file is moved with `move_file_safely` (no overwrite; the
//!      cross-volume path verifies the copy before touching the source);
//!   5. the operation is finalized.
//!
//! Nothing is ever permanently deleted here: restore moves files back.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::database::Database;
use crate::database::repository::Repository;
use crate::engine::hash_engine::{self, FileSnapshot, VerifiedHash};
use crate::models::hash::Blake3Hash;
use crate::models::operations::{
    FileOperation, FileOperationFailure, NewQuarantineItem, OperationStatus, OperationType,
    QuarantineItem, QuarantineOutcome, QuarantineStatus, RecoveryReport, RestoreOutcome,
};
use crate::models::scan::{FileEntry, now_unix_timestamp};

use super::error::FileOperationError;
use super::handle_ops::{self, OpenedFile};
use super::transfer::TRANSFER_BUFFER_SIZE;
use crate::scanner::paths::{comparison_key, is_ancestor_or_same};

/// Name of the quarantine folder inside the application data directory.
pub const QUARANTINE_DIR_NAME: &str = "quarantine";

/// Test-only fault injection, enabled with the `test-injection` feature.
/// It is not part of the default build and has no user-facing surface.
#[cfg(feature = "test-injection")]
pub mod test_injection {
    use std::cell::Cell;

    thread_local! {
        static FAIL_NEXT_RESTORE_VERIFICATION: Cell<bool> = const { Cell::new(false) };
    }

    /// Forces the next post-restore verification in this thread to fail.
    pub fn fail_next_restore_verification() {
        FAIL_NEXT_RESTORE_VERIFICATION.with(|flag| flag.set(true));
    }

    pub(crate) fn take() -> bool {
        FAIL_NEXT_RESTORE_VERIFICATION.with(|flag| flag.replace(false))
    }
}

/// Moves the given file rows into quarantine.
///
/// Every file is verified before the move; failures are reported per file and
/// never silently dropped. The operation and item rows are persisted.
pub fn quarantine_files(
    database: &Database,
    quarantine_dir: &Path,
    file_ids: &[i64],
) -> Result<QuarantineOutcome, FileOperationError> {
    std::fs::create_dir_all(quarantine_dir)?;
    let now = now_unix_timestamp();
    let mut failures: Vec<FileOperationFailure> = Vec::new();

    // Load the file rows.
    let mut files: Vec<FileEntry> = Vec::new();
    {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        for id in file_ids {
            match repository.get_file(*id)? {
                Some(file) => files.push(file),
                None => failures.push(FileOperationFailure {
                    path: format!("file id {id}"),
                    message: "file row no longer exists".to_string(),
                }),
            }
        }
    }

    // Refuse to quarantine every copy of a hash within a scan.
    let accepted: Vec<FileEntry> = {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);

        let mut totals: HashMap<(i64, Blake3Hash), u64> = HashMap::new();
        let mut requested: HashMap<(i64, Blake3Hash), u64> = HashMap::new();
        for file in &files {
            if let Some(hash) = file.blake3_hash {
                let key = (file.scan_id, hash);
                *requested.entry(key).or_insert(0) += 1;
                if let std::collections::hash_map::Entry::Vacant(slot) = totals.entry(key) {
                    slot.insert(repository.count_files_by_hash(file.scan_id, hash)?);
                }
            }
        }

        let mut accepted = Vec::new();
        for file in files {
            match file.blake3_hash {
                None => failures.push(FileOperationFailure {
                    path: file.path.clone(),
                    message: "file has no verified hash".to_string(),
                }),
                Some(hash) => {
                    let key = (file.scan_id, hash);
                    let total = totals.get(&key).copied().unwrap_or(0);
                    let wanted = requested.get(&key).copied().unwrap_or(0);
                    if total.saturating_sub(wanted) >= 1 {
                        accepted.push(file);
                    } else {
                        failures.push(FileOperationFailure {
                            path: file.path.clone(),
                            message: "at least one copy of this file must be kept".to_string(),
                        });
                    }
                }
            }
        }
        accepted
    };

    if accepted.is_empty() {
        return Ok(QuarantineOutcome {
            operation_id: 0,
            quarantined: Vec::new(),
            failed: failures,
        });
    }

    let operation = {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        let details = serde_json::json!({ "requested": file_ids.len() }).to_string();
        repository.create_operation(OperationType::Quarantine, now, Some(&details))?
    };

    let mut quarantined: Vec<i64> = Vec::new();
    let mut hash_buffer = vec![0u8; TRANSFER_BUFFER_SIZE.min(1024 * 1024)];

    for (index, file) in accepted.iter().enumerate() {
        // 1. Open once; every following step uses this handle, not the path.
        let mut opened = match handle_ops::open_for_operation(Path::new(&file.path)) {
            Ok(opened) => opened,
            Err(error) => {
                failures.push(FileOperationFailure {
                    path: file.path.clone(),
                    message: error.to_string(),
                });
                continue;
            }
        };

        // 2. Verify content and stability through the handle.
        let expected = FileSnapshot::from_entry(file);
        let stored_hash = file.blake3_hash.expect("filtered to hashed files");
        match hash_engine::hash_open_file_verified(
            opened.file(),
            &file.path,
            &expected,
            &mut hash_buffer,
        ) {
            Ok(VerifiedHash::Hashed { hash, .. }) if hash == stored_hash => {}
            Ok(VerifiedHash::Hashed { .. }) => {
                failures.push(FileOperationFailure {
                    path: file.path.clone(),
                    message: "content changed since the scan".to_string(),
                });
                continue;
            }
            Ok(VerifiedHash::Unstable { reason }) => {
                failures.push(FileOperationFailure {
                    path: file.path.clone(),
                    message: reason,
                });
                continue;
            }
            Err(error) => {
                failures.push(FileOperationFailure {
                    path: file.path.clone(),
                    message: error.to_string(),
                });
                continue;
            }
        }

        // 3. Record the intent before moving anything.
        let destination = plan_destination(quarantine_dir, operation.id, index, &file.name);
        let item = {
            let connection = database.connection()?;
            let repository = Repository::new(&connection);
            repository.create_quarantine_item(&NewQuarantineItem {
                operation_id: operation.id,
                original_path: file.path.clone(),
                quarantine_path: destination.display().to_string(),
                file_hash: file.blake3_hash,
                file_size: file.size,
                quarantined_at: now,
                status: QuarantineStatus::Quarantined,
            })?
        };

        // 4. Move the open file: handle-based rename, or copy + verify +
        // handle-based delete across volumes. The path is never trusted again,
        // and the copied bytes must match the hash verified above.
        match handle_ops::move_open_file(opened, &destination, &mut hash_buffer, Some(stored_hash))
        {
            Ok(()) => quarantined.push(item.id),
            Err(error) => {
                let connection = database.connection()?;
                let repository = Repository::new(&connection);
                repository.update_quarantine_item_status(
                    item.id,
                    QuarantineStatus::Failed,
                    None,
                )?;
                failures.push(FileOperationFailure {
                    path: file.path.clone(),
                    message: error.to_string(),
                });
            }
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

    Ok(QuarantineOutcome {
        operation_id: operation.id,
        quarantined,
        failed: failures,
    })
}

/// Restores quarantined items to their recorded original paths.
/// Refuses to overwrite an existing file and refuses to move anything that
/// does not live inside the quarantine folder (path traversal guard).
pub fn restore_quarantine_items(
    database: &Database,
    quarantine_dir: &Path,
    item_ids: &[i64],
) -> Result<RestoreOutcome, FileOperationError> {
    let now = now_unix_timestamp();
    let mut restored: Vec<i64> = Vec::new();
    let mut failures: Vec<FileOperationFailure> = Vec::new();
    let canonical_quarantine_dir = std::fs::canonicalize(quarantine_dir)?;

    let operation = {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        let details = serde_json::json!({ "items": item_ids }).to_string();
        repository.create_operation(OperationType::Restore, now, Some(&details))?
    };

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

        if item.status != QuarantineStatus::Quarantined {
            failures.push(FileOperationFailure {
                path: item.original_path.clone(),
                message: format!("item status is '{}'", item.status),
            });
            continue;
        }

        let destination = Path::new(&item.original_path);

        // Open the quarantined copy once: containment and verification use
        // this handle, never the path again.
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
        let real_source = match opened.final_path() {
            Ok(path) => path,
            Err(error) => {
                failures.push(FileOperationFailure {
                    path: item.original_path.clone(),
                    message: error.to_string(),
                });
                continue;
            }
        };
        let real_key = comparison_key(&real_source.to_string_lossy());
        let quarantine_key = comparison_key(&canonical_quarantine_dir.to_string_lossy());
        if !is_ancestor_or_same(&quarantine_key, &real_key) {
            failures.push(FileOperationFailure {
                path: item.original_path.clone(),
                message: "refusing to restore a path outside the quarantine folder".to_string(),
            });
            continue;
        }

        if destination.exists() {
            failures.push(FileOperationFailure {
                path: item.original_path.clone(),
                message: "original path already exists; refusing to overwrite".to_string(),
            });
            continue;
        }

        // The quarantined copy must still match the recorded hash.
        if let Some(expected_hash) = item.file_hash {
            match verify_open_file_hash(
                &mut opened,
                expected_hash,
                item.file_size,
                &mut hash_buffer,
            ) {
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
        }

        // Recreate the original folder if it disappeared meanwhile.
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }

        match handle_ops::move_open_file(opened, destination, &mut hash_buffer, item.file_hash) {
            Ok(()) => {
                // Verify the file where it now lives before declaring success.
                let verification = match item.file_hash {
                    Some(expected) => {
                        verify_file_hash(destination, expected, item.file_size, &mut hash_buffer)
                    }
                    None => Ok(true),
                };
                #[cfg(feature = "test-injection")]
                let verification = if test_injection::take() {
                    Err(FileOperationError::Verification(
                        "injected post-restore verification failure".to_string(),
                    ))
                } else {
                    verification
                };

                match verification {
                    Ok(true) => {
                        let connection = database.connection()?;
                        let repository = Repository::new(&connection);
                        repository.update_quarantine_item_status(
                            item.id,
                            QuarantineStatus::Restored,
                            Some(now),
                        )?;
                        restored.push(item.id);
                    }
                    verification => {
                        // Put the unverified copy back into quarantine rather
                        // than leaving it in place (handle-based, no path trust).
                        let rollback = match handle_ops::open_for_operation(destination) {
                            Ok(opened) => handle_ops::move_open_file(
                                opened,
                                Path::new(&item.quarantine_path),
                                &mut hash_buffer,
                                None,
                            ),
                            Err(error) => Err(error),
                        };
                        let detail = match verification {
                            Ok(false) => "restored file failed hash verification".to_string(),
                            Err(error) => error.to_string(),
                            Ok(true) => unreachable!("handled above"),
                        };
                        let message = match rollback {
                            Ok(()) => format!("{detail}; the file was moved back to quarantine"),
                            Err(error) => {
                                format!("{detail}; moving it back to quarantine failed: {error}")
                            }
                        };
                        failures.push(FileOperationFailure {
                            path: item.original_path.clone(),
                            message,
                        });
                    }
                }
            }
            Err(error) => failures.push(FileOperationFailure {
                path: item.original_path.clone(),
                message: error.to_string(),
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

    Ok(RestoreOutcome {
        operation_id: Some(operation.id),
        restored,
        failed: failures,
    })
}

/// Reconciles operations left unfinished by a crash or forced close.
///
/// Idempotent: the second run finds nothing. Never restarts a move by itself
/// and never deletes anything: ambiguous states are marked failed for review.
/// A quarantine copy left by a power loss is verified against its recorded
/// hash; a partial artifact is renamed to `*.incomplete` (never deleted) when
/// the source is intact, so it cannot be mistaken for a complete copy.
pub fn recover_interrupted_operations(
    database: &Database,
) -> Result<RecoveryReport, FileOperationError> {
    let now = now_unix_timestamp();
    let operations = {
        let connection = database.connection()?;
        let repository = Repository::new(&connection);
        repository.list_unfinished_operations()?
    };

    let mut report = RecoveryReport::default();
    let mut hash_buffer = vec![0u8; TRANSFER_BUFFER_SIZE.min(1024 * 1024)];

    for operation in &operations {
        report.operations += 1;

        // Restore operations reference their items through the details JSON
        // (items keep pointing at the original quarantine operation).
        let items = {
            let connection = database.connection()?;
            let repository = Repository::new(&connection);
            match operation.operation_type {
                OperationType::Restore | OperationType::Purge => {
                    let mut items = Vec::new();
                    for id in item_ids_from_details(operation) {
                        if let Some(item) = repository.get_quarantine_item(id)? {
                            items.push(item);
                        }
                    }
                    items
                }
                _ => repository.list_quarantine_items_by_operation(operation.id)?,
            }
        };

        let mut any_failed = false;
        for item in &items {
            if item.status != QuarantineStatus::Quarantined {
                continue;
            }
            let source_exists = Path::new(&item.original_path).exists();
            let destination_exists = Path::new(&item.quarantine_path).exists();

            match operation.operation_type {
                OperationType::Restore => {
                    if source_exists
                        && !destination_exists
                        && file_matches_record(
                            Path::new(&item.original_path),
                            item,
                            &mut hash_buffer,
                        )
                    {
                        // The move back completed but the row was not updated.
                        update_item(database, item.id, QuarantineStatus::Restored, Some(now))?;
                    } else {
                        any_failed = true;
                    }
                }
                OperationType::Purge => {
                    if destination_exists {
                        // The deletion did not happen: the item stays as it is.
                        any_failed = true;
                    } else {
                        // Deleted before the crash but the row was not updated.
                        update_item(database, item.id, QuarantineStatus::Purged, None)?;
                    }
                }
                _ => match (source_exists, destination_exists) {
                    // The move completed, but the copy must still match the
                    // recorded hash: a replacement file at the quarantine
                    // path must not be reported as a completed move.
                    (false, true) => {
                        if !quarantine_copy_is_complete(item, &mut hash_buffer) {
                            update_item(database, item.id, QuarantineStatus::Failed, None)?;
                            any_failed = true;
                        }
                    }
                    (true, true) => {
                        // Distinguish a complete quarantine copy from a
                        // partial artifact left by a power loss mid-copy.
                        if !quarantine_copy_is_complete(item, &mut hash_buffer) {
                            rename_partial_copy(item);
                        }
                        update_item(database, item.id, QuarantineStatus::Failed, None)?;
                        any_failed = true;
                    }
                    (true, false) | (false, false) => {
                        update_item(database, item.id, QuarantineStatus::Failed, None)?;
                        any_failed = true;
                    }
                },
            }
        }

        let final_status = if any_failed {
            OperationStatus::Failed
        } else {
            OperationStatus::Completed
        };
        {
            let connection = database.connection()?;
            let repository = Repository::new(&connection);
            repository.complete_operation(operation.id, final_status, now)?;
        }
        if any_failed {
            report.failed += 1;
        } else {
            report.completed += 1;
        }
    }
    Ok(report)
}

fn update_item(
    database: &Database,
    item_id: i64,
    status: QuarantineStatus,
    restored_at: Option<i64>,
) -> Result<(), FileOperationError> {
    let connection = database.connection()?;
    let repository = Repository::new(&connection);
    repository.update_quarantine_item_status(item_id, status, restored_at)?;
    Ok(())
}

/// Item ids recorded in a restore/purge operation's details JSON.
fn item_ids_from_details(operation: &FileOperation) -> Vec<i64> {
    operation
        .details
        .as_deref()
        .and_then(|details| serde_json::from_str::<serde_json::Value>(details).ok())
        .and_then(|value| {
            value
                .get("items")
                .and_then(|items| items.as_array())
                .map(|items| items.iter().filter_map(|item| item.as_i64()).collect())
        })
        .unwrap_or_default()
}

/// True when the file in quarantine matches the hash recorded for the item.
fn quarantine_copy_is_complete(item: &QuarantineItem, buffer: &mut [u8]) -> bool {
    file_matches_record(Path::new(&item.quarantine_path), item, buffer)
}

/// True when the file at `path` matches the item's recorded hash (or when
/// nothing was recorded).
fn file_matches_record(path: &Path, item: &QuarantineItem, buffer: &mut [u8]) -> bool {
    let Some(expected) = item.file_hash else {
        return true;
    };
    matches!(
        verify_file_hash(path, expected, item.file_size, buffer),
        Ok(true)
    )
}

/// Renames a partial copy so it can never be mistaken for a complete one.
/// Only our own incomplete artifact is renamed; nothing is deleted.
fn rename_partial_copy(item: &QuarantineItem) {
    let renamed = PathBuf::from(format!("{}.incomplete", item.quarantine_path));
    let _ = std::fs::rename(&item.quarantine_path, renamed);
}

/// Compares the current content of `path` with an expected BLAKE3 hash.
/// Returns `Ok(false)` for a mismatch and `Err` when the file cannot be read.
pub(crate) fn verify_file_hash(
    path: &Path,
    expected: Blake3Hash,
    expected_size: u64,
    buffer: &mut [u8],
) -> Result<bool, FileOperationError> {
    let snapshot = FileSnapshot {
        size: expected_size,
        modified_at: None,
        identity: None,
    };
    match hash_engine::hash_file_verified(path, &snapshot, buffer) {
        Ok(VerifiedHash::Hashed { hash, .. }) => Ok(hash == expected),
        Ok(VerifiedHash::Unstable { .. }) => Ok(false),
        Err(error) => Err(FileOperationError::Verification(error.to_string())),
    }
}

/// Compares the open file's content with an expected BLAKE3 hash.
/// The handle is rewound first so the whole file is hashed.
pub(crate) fn verify_open_file_hash(
    opened: &mut OpenedFile,
    expected: Blake3Hash,
    expected_size: u64,
    buffer: &mut [u8],
) -> Result<bool, FileOperationError> {
    use std::io::{Seek, SeekFrom};

    opened
        .file()
        .seek(SeekFrom::Start(0))
        .map_err(FileOperationError::Io)?;
    let snapshot = FileSnapshot {
        size: expected_size,
        modified_at: None,
        identity: None,
    };
    let display = opened.path().to_string_lossy().to_string();
    match hash_engine::hash_open_file_verified(opened.file(), &display, &snapshot, buffer) {
        Ok(VerifiedHash::Hashed { hash, .. }) => Ok(hash == expected),
        Ok(VerifiedHash::Unstable { .. }) => Ok(false),
        Err(error) => Err(FileOperationError::Verification(error.to_string())),
    }
}

fn plan_destination(
    quarantine_dir: &Path,
    operation_id: i64,
    index: usize,
    file_name: &str,
) -> PathBuf {
    let sanitized: String = file_name
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || ".-_ ".contains(character) {
                character
            } else {
                '_'
            }
        })
        .collect();
    let sanitized = if sanitized.is_empty() {
        "file".to_string()
    } else {
        sanitized
    };
    quarantine_dir.join(format!("{operation_id:06}-{index:04}-{sanitized}"))
}
