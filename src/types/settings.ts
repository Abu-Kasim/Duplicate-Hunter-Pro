/**
 * Frontend mirror of `src-tauri/src/models/settings.rs`.
 */

/**
 * Hash reuse policy for incremental scans.
 * - `conservative`: always rehash; metadata equality is never treated as proof.
 * - `fast`: reuse a stored hash only when size, modification time and file
 *   identity all match (documented limitation: edits preserving all three are
 *   not detected).
 */
export type HashReusePolicy = "conservative" | "fast";

export interface ApplicationSettings {
  /** UI language code, e.g. "en" or "ar". */
  language: string;
  /** UI theme, e.g. "dark" or "light". */
  theme: string;
  /** Upper bound for scanner worker threads; 0 means automatic. */
  maxScanThreads: number;
  /** Reuse hashes for files whose path, size and mtime are unchanged. */
  hashCacheEnabled: boolean;
  /** Rows per transaction when inserting files in batches. */
  batchSize: number;
  /** Hash reuse policy for incremental scans. */
  hashReusePolicy: HashReusePolicy;
  /** Hashing worker threads (1–8); each worker owns a buffer. */
  hashWorkers: number;
}
