import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  DriveInfo,
  RootValidationReport,
  ScanConfig,
  ScanProgress,
} from "../types/scan";
import { invokeCommand, isTauriRuntime } from "./ipc";

/**
 * Scan service. Every call is backed by a real Rust command; nothing is
 * simulated in the frontend.
 */

/**
 * Validates candidate scan roots in the Rust backend: existence, directory,
 * readability, duplicates and overlapping directories.
 */
export function validateScanRoots(paths: string[]): Promise<RootValidationReport> {
  return invokeCommand<RootValidationReport>("validate_scan_roots", { paths });
}

/** Lists mounted drive roots reported by Windows. */
export function listDrives(): Promise<DriveInfo[]> {
  return invokeCommand<DriveInfo[]>("list_drives");
}

/** Starts a real directory scan and resolves with its scan id. */
export function startScan(config: ScanConfig): Promise<number> {
  return invokeCommand<number>("start_scan", { config });
}

/** Requests cooperative cancellation; already saved batches are kept. */
export function cancelScan(scanId: number): Promise<void> {
  return invokeCommand<void>("cancel_scan", { scanId });
}

/**
 * Subscribes to real scan-progress events emitted by the Rust worker.
 * Resolves with an unlisten function.
 */
export async function onScanProgress(
  handler: (progress: ScanProgress) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    throw new Error("Scan progress events require the Tauri desktop runtime.");
  }
  return listen<ScanProgress>("scan-progress", (event) => handler(event.payload));
}
