/**
 * Pure helpers for folder selection results.
 */

/**
 * Normalizes the native dialog result.
 * Cancellation (`null`) becomes an empty list, never an error.
 */
export function normalizeFolderSelection(selection: string | string[] | null): string[] {
  if (selection === null) return [];
  return Array.isArray(selection) ? selection : [selection];
}
