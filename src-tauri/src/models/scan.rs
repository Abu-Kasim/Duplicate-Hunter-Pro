use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::models::ModelError;
use crate::models::hash::Blake3Hash;

/// Unix timestamp in seconds, always UTC.
pub type UnixTimestamp = i64;

/// Current UTC unix timestamp in seconds.
pub fn now_unix_timestamp() -> UnixTimestamp {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// Converts a filesystem timestamp to UTC unix seconds.
pub fn system_time_to_unix(time: SystemTime) -> Option<UnixTimestamp> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| i64::try_from(duration.as_secs()).ok())
}

/// Lifecycle state of a scan session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanStatus {
    Pending,
    Running,
    Paused,
    Completed,
    Cancelled,
    Failed,
}

impl ScanStatus {
    /// Stable string stored in SQLite.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }
}

impl fmt::Display for ScanStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for ScanStatus {
    type Err = ModelError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "pending" => Ok(Self::Pending),
            "running" => Ok(Self::Running),
            "paused" => Ok(Self::Paused),
            "completed" => Ok(Self::Completed),
            "cancelled" => Ok(Self::Cancelled),
            "failed" => Ok(Self::Failed),
            other => Err(ModelError::UnknownVariant {
                kind: "scan status",
                value: other.to_string(),
            }),
        }
    }
}

/// Per-file processing state inside a scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileScanStatus {
    Pending,
    Hashing,
    Hashed,
    Skipped,
    Error,
}

impl FileScanStatus {
    /// Stable string stored in SQLite.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Hashing => "hashing",
            Self::Hashed => "hashed",
            Self::Skipped => "skipped",
            Self::Error => "error",
        }
    }
}

impl FromStr for FileScanStatus {
    type Err = ModelError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "pending" => Ok(Self::Pending),
            "hashing" => Ok(Self::Hashing),
            "hashed" => Ok(Self::Hashed),
            "skipped" => Ok(Self::Skipped),
            "error" => Ok(Self::Error),
            other => Err(ModelError::UnknownVariant {
                kind: "file scan status",
                value: other.to_string(),
            }),
        }
    }
}

/// User-selected parameters for a scan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanConfig {
    /// Root directories or drives to scan.
    pub roots: Vec<String>,
    /// Paths that must never be scanned.
    pub excluded_paths: Vec<String>,
    /// Optional lower bound on file size, in bytes.
    pub min_file_size: Option<u64>,
    /// Optional upper bound on file size, in bytes.
    pub max_file_size: Option<u64>,
    /// Whether symbolic links and junctions are followed.
    pub follow_symlinks: bool,
    /// Whether nested directories of each root are scanned.
    #[serde(default = "default_include_subfolders")]
    pub include_subfolders: bool,
}

fn default_include_subfolders() -> bool {
    true
}

impl Default for ScanConfig {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            excluded_paths: Vec::new(),
            min_file_size: None,
            max_file_size: None,
            follow_symlinks: false,
            include_subfolders: true,
        }
    }
}

/// One persisted scan session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSession {
    pub id: i64,
    /// Session creation time (UTC unix seconds). Immutable after creation.
    pub started_at: UnixTimestamp,
    pub completed_at: Option<UnixTimestamp>,
    pub status: ScanStatus,
    /// Root paths scanned in this session.
    pub root_paths: Vec<String>,
    pub files_scanned: u64,
    pub errors_count: u64,
    pub total_bytes: u64,
    /// Full configuration snapshot used for this session.
    pub configuration: ScanConfig,
}

/// Progress snapshot emitted to the frontend while a scan runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub scan_id: i64,
    pub status: ScanStatus,
    /// Regular files encountered by the walker.
    pub files_discovered: u64,
    /// Files persisted to the database.
    pub files_saved: u64,
    /// Files deliberately not persisted (filters, symlinks, vanished files).
    pub files_skipped: u64,
    /// Directory entries visited.
    pub directories_visited: u64,
    /// Sum of the sizes of discovered regular files.
    pub bytes_discovered: u64,
    /// Non-fatal errors recorded for this scan.
    pub errors: u64,
    /// Files fully hashed during this scan.
    pub files_hashed: u64,
    /// Hashes reused from a previous scan (fast reuse policy only).
    pub files_reused: u64,
    /// Errors raised by the hashing phase (also counted in `errors`).
    pub hashing_errors: u64,
    /// Exact duplicate groups created in this scan.
    pub duplicate_groups: u64,
    /// Total bytes read while hashing.
    pub bytes_hashed: u64,
    pub current_path: Option<String>,
}

/// Aggregate counters over the duplicate groups of one scan.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateSummary {
    pub groups: u64,
    /// Files that belong to at least one duplicate group.
    pub duplicate_files: u64,
    /// Sum of every file size in every group (all copies).
    pub total_bytes: u64,
    /// Space recoverable by keeping one copy per group.
    /// Hardlinked paths are excluded from groups, so they are never counted.
    pub recoverable_bytes: u64,
}

/// One duplicate group with its member files, for the results page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroupView {
    pub group: DuplicateGroup,
    pub files: Vec<FileEntry>,
}

/// Sort order for duplicate group listings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuplicateGroupOrder {
    /// Largest files first (default).
    #[default]
    FileSizeDesc,
    /// Groups with the most copies first.
    FilesCountDesc,
    /// Highest recoverable space first: (files_count - 1) * file_size.
    RecoverableDesc,
}

/// One file discovered during a scan.
///
/// Paths are stored as UTF-8 text. Windows paths are UTF-16: the scanner must
/// either convert losslessly or reject non-UTF-8 paths explicitly. Long paths
/// keep the extended-length `\\?\` prefix as provided by the scanner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub id: i64,
    pub scan_id: i64,
    pub path: String,
    pub name: String,
    pub extension: Option<String>,
    /// File size in bytes.
    pub size: u64,
    /// Last modification time (UTC unix seconds).
    pub modified_at: Option<UnixTimestamp>,
    /// Creation time (UTC unix seconds).
    pub created_at: Option<UnixTimestamp>,
    pub blake3_hash: Option<Blake3Hash>,
    /// Opaque identity `{volume_serial}:{file_index}` in hex, from the
    /// platform file handle. Enables NTFS hardlink detection in later phases.
    pub file_identity: Option<String>,
    pub scan_status: FileScanStatus,
}

/// File metadata ready to be inserted (no database id yet).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewFileEntry {
    pub path: String,
    pub name: String,
    pub extension: Option<String>,
    pub size: u64,
    pub modified_at: Option<UnixTimestamp>,
    pub created_at: Option<UnixTimestamp>,
    pub blake3_hash: Option<Blake3Hash>,
    pub file_identity: Option<String>,
    pub scan_status: FileScanStatus,
}

impl NewFileEntry {
    /// Creates a pending entry with only the fields known before hashing.
    pub fn pending(path: impl Into<String>, name: impl Into<String>, size: u64) -> Self {
        Self {
            path: path.into(),
            name: name.into(),
            extension: None,
            size,
            modified_at: None,
            created_at: None,
            blake3_hash: None,
            file_identity: None,
            scan_status: FileScanStatus::Pending,
        }
    }
}

/// A set of files sharing identical content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    pub id: i64,
    pub scan_id: i64,
    pub hash: Blake3Hash,
    pub file_size: u64,
    pub files_count: u64,
}

/// Links one file to a duplicate group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroupMember {
    pub id: i64,
    pub group_id: i64,
    pub file_id: i64,
}

/// A non-fatal error recorded while a scan runs (permission denied, locked
/// file, unreadable path, ...).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanError {
    pub id: i64,
    pub scan_id: i64,
    pub path: String,
    /// Stable short code, e.g. `permission_denied` or a Windows error code.
    pub error_code: String,
    pub error_message: String,
    pub occurred_at: UnixTimestamp,
}

/// A scan error ready to be inserted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewScanError {
    pub scan_id: i64,
    pub path: String,
    pub error_code: String,
    pub error_message: String,
    pub occurred_at: UnixTimestamp,
}
