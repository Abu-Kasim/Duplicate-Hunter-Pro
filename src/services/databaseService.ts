import type { QuarantineItem } from "../types/operations";
import type {
  DuplicateGroupOrder,
  DuplicateGroupView,
  DuplicateSummary,
  FileEntry,
  Page,
  ScanSession,
} from "../types/scan";
import type { ApplicationSettings } from "../types/settings";
import { invokeCommand } from "./ipc";

/**
 * Typed wrappers for the database commands exposed by
 * `src-tauri/src/commands/database.rs`.
 *
 * Only safe, typed operations exist; there is no arbitrary SQL entry point.
 */

/** Lists persisted scan sessions, newest first. */
export function listScanSessions(page: number, pageSize: number): Promise<Page<ScanSession>> {
  return invokeCommand<Page<ScanSession>>("list_scan_sessions", { page, pageSize });
}

/** Reads one scan session, or null when it does not exist. */
export function getScanSession(scanId: number): Promise<ScanSession | null> {
  return invokeCommand<ScanSession | null>("get_scan_session", { scanId });
}

/** Loads typed application settings. */
export function getSettings(): Promise<ApplicationSettings> {
  return invokeCommand<ApplicationSettings>("get_settings");
}

/** Persists typed application settings atomically. */
export function saveSettings(settings: ApplicationSettings): Promise<void> {
  return invokeCommand<void>("save_settings", { settings });
}

/** Aggregate counters over the duplicate groups of one scan. */
export function getDuplicateSummary(scanId: number): Promise<DuplicateSummary> {
  return invokeCommand<DuplicateSummary>("get_duplicate_summary", { scanId });
}

/** Optional filters for duplicate group queries. */
export interface DuplicateResultFilters {
  minFileSize?: number | null;
  minFiles?: number | null;
  order?: DuplicateGroupOrder | null;
}

/** One page of duplicate groups with their member files. */
export function getDuplicateResults(
  scanId: number,
  page: number,
  pageSize: number,
  filters: DuplicateResultFilters = {},
): Promise<Page<DuplicateGroupView>> {
  return invokeCommand<Page<DuplicateGroupView>>("get_duplicate_results", {
    scanId,
    page,
    pageSize,
    minFileSize: filters.minFileSize ?? null,
    minFiles: filters.minFiles ?? null,
    order: filters.order ?? null,
  });
}

/** One page of quarantine records, newest first. */
export function listQuarantineItems(page: number, pageSize: number): Promise<Page<QuarantineItem>> {
  return invokeCommand<Page<QuarantineItem>>("list_quarantine_items", { page, pageSize });
}

/** One page of the member files of a single duplicate group. */
export function getGroupFiles(
  groupId: number,
  page: number,
  pageSize: number,
): Promise<Page<FileEntry>> {
  return invokeCommand<Page<FileEntry>>("get_group_files", { groupId, page, pageSize });
}
