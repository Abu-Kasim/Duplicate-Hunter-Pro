import { open } from "@tauri-apps/plugin-dialog";
import { normalizeFolderSelection } from "../utils/folderSelection";
import { isTauriRuntime } from "./ipc";

/**
 * Opens the native Windows folder picker (Tauri dialog plugin).
 * Returns absolute paths; cancellation resolves to an empty list.
 */
export async function pickFolders(title: string): Promise<string[]> {
  if (!isTauriRuntime()) {
    throw new Error("The native folder picker requires the Tauri desktop runtime.");
  }
  const selection = await open({ directory: true, multiple: true, title });
  return normalizeFolderSelection(selection);
}
