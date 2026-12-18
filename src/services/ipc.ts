import { invoke } from "@tauri-apps/api/core";

/**
 * True when the frontend runs inside the Tauri desktop shell.
 * In a plain browser preview there is no Rust backend to talk to.
 */
export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * Typed wrapper around Tauri IPC.
 * Fails explicitly instead of pretending a backend call succeeded.
 */
export async function invokeCommand<TResult>(
  command: string,
  args?: Record<string, unknown>,
): Promise<TResult> {
  if (!isTauriRuntime()) {
    throw new Error(`The "${command}" command requires the Tauri desktop runtime.`);
  }
  return invoke<TResult>(command, args);
}
