import type { PurgeOutcome, QuarantineOutcome, RestoreOutcome } from "../types/operations";
import { invokeCommand } from "./ipc";

/**
 * File operations backed by the Rust quarantine engine.
 * Both commands verify files on the Rust side; the UI must ask the user for
 * explicit confirmation before calling them. Permanent deletion is not
 * exposed in this phase.
 */

/** Moves files into quarantine after verification (no overwrite). */
export function quarantineFiles(fileIds: number[]): Promise<QuarantineOutcome> {
  return invokeCommand<QuarantineOutcome>("quarantine_files", { fileIds });
}

/** Restores quarantined items to their original paths (no overwrite). */
export function restoreQuarantineItems(itemIds: number[]): Promise<RestoreOutcome> {
  return invokeCommand<RestoreOutcome>("restore_quarantine_items", { itemIds });
}

/**
 * Permanently deletes quarantine items after verification.
 * Ordinary deletion only: it does not guarantee physical erasure.
 * Always ask the user for explicit confirmation first.
 */
export function purgeQuarantineItems(itemIds: number[]): Promise<PurgeOutcome> {
  return invokeCommand<PurgeOutcome>("purge_quarantine_items", { itemIds });
}
