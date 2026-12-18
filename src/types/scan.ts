/**
 * Frontend mirrors of the Rust models in `src-tauri/src/models`.
 * Rust serializes these structs with camelCase field names.
 *
 * Notes:
 * - Numeric fields map to JSON numbers. Byte sizes are exact up to
 *   Number.MAX_SAFE_INTEGER (about 9 PB), far beyond realistic file sizes.
 * - BLAKE3 hashes are 64-character lowercase hex strings on the wire while
 *   they stay `[u8; 32]` in Rust.
 * - Timestamps are UTC unix seconds.
 */

/** 64-character lowercase hex BLAKE3 digest. */
export type Blake3Hash = string;

/** Unix timestamp in seconds (UTC). */
export type UnixTimestamp = number;

export type ScanStatus =
  | "pending"
  | "running"
  | "paused"
  | "completed"
  | "cancelled"
  | "failed";

export type FileScanStatus = "pending" | "hashing" | "hashed" | "skipped" | "error";

export interface ScanConfig {
  roots: string[];
  excludedPaths: string[];
  minFileSize: number | null;
  maxFileSize: number | null;
  followSymlinks: boolean;
  /** Whether nested directories of each root are scanned. */
  includeSubfolders: boolean;
}

export interface ScanSession {
  id: number;
  /** Creation time; immutable after creation. */
  startedAt: UnixTimestamp;
  completedAt: UnixTimestamp | null;
  status: ScanStatus;
  rootPaths: string[];
  filesScanned: number;
  errorsCount: number;
  totalBytes: number;
  configuration: ScanConfig;
}

export interface ScanProgress {
  scanId: number;
  status: ScanStatus;
  /** Regular files encountered by the walker. */
  filesDiscovered: number;
  /** Files persisted to the database. */
  filesSaved: number;
  /** Files deliberately not persisted (filters, symlinks, hardlinks, vanished files). */
  filesSkipped: number;
  /** Directory entries visited. */
  directoriesVisited: number;
  /** Sum of the sizes of discovered regular files. */
  bytesDiscovered: number;
  /** Non-fatal errors recorded for this scan. */
  errors: number;
  /** Files fully hashed. */
  filesHashed: number;
  /** Hashes reused from a previous scan (fast reuse policy only). */
  filesReused: number;
  /** Errors raised by the hashing phase (also counted in errors). */
  hashingErrors: number;
  /** Exact duplicate groups created. */
  duplicateGroups: number;
  /** Total bytes read while hashing. */
  bytesHashed: number;
  currentPath: string | null;
}

/** Aggregate counters over the duplicate groups of one scan. */
export interface DuplicateSummary {
  groups: number;
  /** Files that belong to at least one duplicate group. */
  duplicateFiles: number;
  /** Sum of every file size in every group (all copies). */
  totalBytes: number;
  /** Space recoverable by keeping one copy per group; hardlinks are excluded. */
  recoverableBytes: number;
}

/** One duplicate group with its member files. */
export interface DuplicateGroupView {
  group: DuplicateGroup;
  files: FileEntry[];
}

/** Sort order for duplicate group listings (mirrors the Rust enum). */
export type DuplicateGroupOrder =
  | "file_size_desc"
  | "files_count_desc"
  | "recoverable_desc";

/**
 * One file discovered during a scan.
 * Paths are UTF-8 text; long Windows paths keep their `\\?\` prefix.
 */
export interface FileEntry {
  id: number;
  scanId: number;
  path: string;
  name: string;
  extension: string | null;
  size: number;
  modifiedAt: UnixTimestamp | null;
  createdAt: UnixTimestamp | null;
  blake3Hash: Blake3Hash | null;
  /** `{volume_serial}:{file_index}` in hex; enables hardlink detection. */
  fileIdentity: string | null;
  scanStatus: FileScanStatus;
}

/** File metadata ready to be inserted (no database id yet). */
export interface NewFileEntry {
  path: string;
  name: string;
  extension: string | null;
  size: number;
  modifiedAt: UnixTimestamp | null;
  createdAt: UnixTimestamp | null;
  blake3Hash: Blake3Hash | null;
  fileIdentity: string | null;
  scanStatus: FileScanStatus;
}

export interface DuplicateGroup {
  id: number;
  scanId: number;
  hash: Blake3Hash;
  fileSize: number;
  filesCount: number;
}

export interface DuplicateGroupMember {
  id: number;
  groupId: number;
  fileId: number;
}

/** A non-fatal scan error (permission denied, locked file, ...). */
export interface ScanError {
  id: number;
  scanId: number;
  path: string;
  errorCode: string;
  errorMessage: string;
  occurredAt: UnixTimestamp;
}

export interface NewScanError {
  scanId: number;
  path: string;
  errorCode: string;
  errorMessage: string;
  occurredAt: UnixTimestamp;
}

/** One page of results plus the total row count. */
export interface Page<T> {
  items: T[];
  /** 1-based page number. */
  page: number;
  pageSize: number;
  totalItems: number;
}

/** Pagination request; the backend rejects page 0 and pageSize outside 1..=500. */
export interface PageRequest {
  page: number;
  pageSize: number;
}

// ---------------------------------------------------------------------------
// Drive listing and scan-root validation (mirrors models.rs `filesystem.rs`)
// ---------------------------------------------------------------------------

export type DriveType = "fixed" | "removable" | "network" | "cdrom" | "ramdisk" | "unknown";

export interface DriveInfo {
  /** Absolute root path ending with a separator, e.g. "C:\\". */
  root: string;
  driveType: DriveType;
}

/** A scan root that passed validation. */
export interface ValidatedRoot {
  /** Path exactly as the user selected it. */
  path: string;
  /** Resolved absolute path used internally (keeps the `\\?\` prefix on Windows). */
  canonicalPath: string;
}

export type RootPathIssueKind =
  | "not_found"
  | "not_a_directory"
  | "access_denied"
  | "duplicate"
  | "overlaps_with"
  | "invalid_path";

/** One rejected candidate root; rejections are always reported. */
export interface RootPathIssue {
  path: string;
  kind: RootPathIssueKind;
  /** Technical explanation; the UI renders a localized message from `kind`. */
  message: string;
  /** For duplicate/overlap: the accepted path it conflicts with. */
  conflictsWith: string | null;
}

export interface RootValidationReport {
  accepted: ValidatedRoot[];
  rejected: RootPathIssue[];
}
