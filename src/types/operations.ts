/**
 * Frontend mirrors of the Rust operation and quarantine models
 * (`src-tauri/src/models/operations.rs`).
 */

import type { Blake3Hash, UnixTimestamp } from "./scan";

export type OperationType = "quarantine" | "restore" | "delete" | "purge";

export type OperationStatus =
  | "pending"
  | "in_progress"
  | "completed"
  | "failed"
  | "rolled_back";

export type QuarantineStatus = "quarantined" | "restored" | "purged" | "failed";

/** An auditable file operation. Rows are never deleted automatically. */
export interface FileOperation {
  id: number;
  operationType: OperationType;
  status: OperationStatus;
  createdAt: UnixTimestamp;
  completedAt: UnixTimestamp | null;
  /** Free-form JSON text with operation-specific details. */
  details: string | null;
}

/** A file moved to quarantine; the original path and hash are kept. */
export interface QuarantineItem {
  id: number;
  operationId: number;
  originalPath: string;
  quarantinePath: string;
  fileHash: Blake3Hash | null;
  fileSize: number;
  quarantinedAt: UnixTimestamp;
  restoredAt: UnixTimestamp | null;
  status: QuarantineStatus;
}

/** A quarantine record ready to be inserted. */
export interface NewQuarantineItem {
  operationId: number;
  originalPath: string;
  quarantinePath: string;
  fileHash: Blake3Hash | null;
  fileSize: number;
  quarantinedAt: UnixTimestamp;
  status: QuarantineStatus;
}

/** One file that could not be quarantined or restored. */
export interface FileOperationFailure {
  path: string;
  message: string;
}

/** Result of a quarantine request. */
export interface QuarantineOutcome {
  operationId: number;
  /** Quarantine item ids moved successfully. */
  quarantined: number[];
  failed: FileOperationFailure[];
}

/** Result of a restore request. */
export interface RestoreOutcome {
  operationId: number | null;
  restored: number[];
  failed: FileOperationFailure[];
}

/** Result of a purge (permanent delete) request. */
export interface PurgeOutcome {
  operationId: number;
  /** Quarantine item ids permanently deleted. */
  purged: number[];
  failed: FileOperationFailure[];
}
