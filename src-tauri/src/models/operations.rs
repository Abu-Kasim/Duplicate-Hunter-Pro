use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

use crate::models::ModelError;
use crate::models::hash::Blake3Hash;
use crate::models::scan::UnixTimestamp;

/// Kind of file operation recorded in the audit log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationType {
    Quarantine,
    Restore,
    Delete,
    Purge,
}

impl OperationType {
    /// Stable string stored in SQLite.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Quarantine => "quarantine",
            Self::Restore => "restore",
            Self::Delete => "delete",
            Self::Purge => "purge",
        }
    }
}

impl FromStr for OperationType {
    type Err = ModelError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "quarantine" => Ok(Self::Quarantine),
            "restore" => Ok(Self::Restore),
            "delete" => Ok(Self::Delete),
            "purge" => Ok(Self::Purge),
            other => Err(ModelError::UnknownVariant {
                kind: "operation type",
                value: other.to_string(),
            }),
        }
    }
}

/// Lifecycle of an audit-log operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
    RolledBack,
}

impl OperationStatus {
    /// Stable string stored in SQLite.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::RolledBack => "rolled_back",
        }
    }
}

impl FromStr for OperationStatus {
    type Err = ModelError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "pending" => Ok(Self::Pending),
            "in_progress" => Ok(Self::InProgress),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "rolled_back" => Ok(Self::RolledBack),
            other => Err(ModelError::UnknownVariant {
                kind: "operation status",
                value: other.to_string(),
            }),
        }
    }
}

/// An auditable file operation. Rows are never deleted automatically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileOperation {
    pub id: i64,
    pub operation_type: OperationType,
    pub status: OperationStatus,
    pub created_at: UnixTimestamp,
    pub completed_at: Option<UnixTimestamp>,
    /// Free-form JSON text with operation-specific details.
    pub details: Option<String>,
}

/// State of a quarantined file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuarantineStatus {
    Quarantined,
    Restored,
    Purged,
    Failed,
}

impl QuarantineStatus {
    /// Stable string stored in SQLite.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Quarantined => "quarantined",
            Self::Restored => "restored",
            Self::Purged => "purged",
            Self::Failed => "failed",
        }
    }
}

impl FromStr for QuarantineStatus {
    type Err = ModelError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "quarantined" => Ok(Self::Quarantined),
            "restored" => Ok(Self::Restored),
            "purged" => Ok(Self::Purged),
            "failed" => Ok(Self::Failed),
            other => Err(ModelError::UnknownVariant {
                kind: "quarantine status",
                value: other.to_string(),
            }),
        }
    }
}

/// A file moved to quarantine. Original path and hash are kept forever.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuarantineItem {
    pub id: i64,
    pub operation_id: i64,
    pub original_path: String,
    pub quarantine_path: String,
    pub file_hash: Option<Blake3Hash>,
    pub file_size: u64,
    pub quarantined_at: UnixTimestamp,
    pub restored_at: Option<UnixTimestamp>,
    pub status: QuarantineStatus,
}

/// A quarantine record ready to be inserted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewQuarantineItem {
    pub operation_id: i64,
    pub original_path: String,
    pub quarantine_path: String,
    pub file_hash: Option<Blake3Hash>,
    pub file_size: u64,
    pub quarantined_at: UnixTimestamp,
    pub status: QuarantineStatus,
}

/// One file that could not be quarantined or restored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileOperationFailure {
    /// Original path of the file.
    pub path: String,
    /// Human-readable reason (stored errors are never hidden).
    pub message: String,
}

/// Result of a quarantine request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuarantineOutcome {
    pub operation_id: i64,
    /// Quarantine item ids that were moved successfully.
    pub quarantined: Vec<i64>,
    pub failed: Vec<FileOperationFailure>,
}

/// Result of a restore request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOutcome {
    pub operation_id: Option<i64>,
    /// Quarantine item ids restored to their original path.
    pub restored: Vec<i64>,
    pub failed: Vec<FileOperationFailure>,
}

/// Result of a purge (permanent delete) request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurgeOutcome {
    pub operation_id: i64,
    /// Quarantine item ids permanently deleted.
    pub purged: Vec<i64>,
    pub failed: Vec<FileOperationFailure>,
}

/// Result of startup reconciliation of interrupted operations.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryReport {
    pub operations: u64,
    pub completed: u64,
    pub failed: u64,
}

impl fmt::Display for OperationType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl fmt::Display for OperationStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl fmt::Display for QuarantineStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}
