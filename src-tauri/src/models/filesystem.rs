//! Filesystem-facing models shared with the frontend: drive roots and
//! scan-root validation reports.

use serde::{Deserialize, Serialize};

/// Kind of a Windows drive root (mirrors `GetDriveTypeW`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriveType {
    Fixed,
    Removable,
    Network,
    #[serde(rename = "cdrom")]
    CdRom,
    #[serde(rename = "ramdisk")]
    RamDisk,
    Unknown,
}

/// One available drive root, e.g. `C:\`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveInfo {
    /// Absolute root path ending with a separator.
    pub root: String,
    pub drive_type: DriveType,
}

/// A scan root that passed validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidatedRoot {
    /// Path exactly as the user selected it (never rewritten for display).
    pub path: String,
    /// Resolved absolute path used internally. On Windows this keeps the
    /// extended-length `\\?\` prefix, which supports long paths.
    pub canonical_path: String,
}

/// Why a candidate root was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RootPathIssueKind {
    NotFound,
    NotADirectory,
    AccessDenied,
    Duplicate,
    OverlapsWith,
    InvalidPath,
}

/// One rejected candidate root. Rejections are always reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RootPathIssue {
    /// Path exactly as the user selected it.
    pub path: String,
    pub kind: RootPathIssueKind,
    /// Technical explanation (English); the UI renders a localized message
    /// from `kind` and `conflicts_with`.
    pub message: String,
    /// For `duplicate` / `overlaps_with`: the accepted path it conflicts with.
    pub conflicts_with: Option<String>,
}

/// Result of validating a list of candidate scan roots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RootValidationReport {
    pub accepted: Vec<ValidatedRoot>,
    pub rejected: Vec<RootPathIssue>,
}
