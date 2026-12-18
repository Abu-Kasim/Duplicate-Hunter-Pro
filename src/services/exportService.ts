import { save } from "@tauri-apps/plugin-dialog";
import { invokeCommand, isTauriRuntime } from "./ipc";

export type ExportFormat = "csv" | "json" | "html";

const FORMAT_LABELS: Record<ExportFormat, string> = {
  csv: "CSV",
  json: "JSON",
  html: "HTML",
};

/**
 * Opens the native save dialog and exports the scan report.
 * Resolves with the saved path and size, or null when the user cancels
 * (cancellation is not an error).
 */
export async function exportScanReport(
  scanId: number,
  format: ExportFormat,
): Promise<{ path: string; bytes: number } | null> {
  if (!isTauriRuntime()) {
    throw new Error("Report export requires the Tauri desktop runtime.");
  }

  const destination = await save({
    defaultPath: `duplicate-hunter-scan-${scanId}.${format}`,
    filters: [{ name: FORMAT_LABELS[format], extensions: [format] }],
  });
  if (destination === null) {
    return null;
  }

  const bytes = await invokeCommand<number>("export_scan_report", {
    scanId,
    format,
    destination,
  });
  return { path: destination, bytes };
}
