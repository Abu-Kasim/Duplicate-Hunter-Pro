import type { FilePreview } from "../types/preview";
import { invokeCommand } from "./ipc";

/**
 * Loads a bounded preview for a file that exists in the database.
 * Only a file id crosses the boundary; the backend resolves the path.
 */
export function getFilePreview(fileId: number): Promise<FilePreview> {
  return invokeCommand<FilePreview>("get_file_preview", { fileId });
}
