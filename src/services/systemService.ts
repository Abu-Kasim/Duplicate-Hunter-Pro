import type { AppInfo } from "../types/app";
import { invokeCommand } from "./ipc";

/** Reads application and platform information from the Rust backend. */
export function getAppInfo(): Promise<AppInfo> {
  return invokeCommand<AppInfo>("get_app_info");
}
