import { useEffect, useState } from "react";
import { getAppInfo } from "../services/systemService";
import { isTauriRuntime } from "../services/ipc";
import type { AppInfo } from "../types/app";

export type AppInfoState =
  | { status: "loading" }
  | { status: "ready"; info: AppInfo }
  | { status: "unavailable" }
  | { status: "error"; message: string };

/**
 * Loads backend application info once on mount.
 * Outside the Tauri runtime it resolves to `unavailable` instead of failing.
 */
export function useAppInfo(): AppInfoState {
  const [state, setState] = useState<AppInfoState>({ status: "loading" });

  useEffect(() => {
    if (!isTauriRuntime()) {
      setState({ status: "unavailable" });
      return;
    }

    let cancelled = false;
    getAppInfo()
      .then((info) => {
        if (!cancelled) setState({ status: "ready", info });
      })
      .catch((error: unknown) => {
        if (!cancelled) {
          setState({
            status: "error",
            message: error instanceof Error ? error.message : String(error),
          });
        }
      });

    return () => {
      cancelled = true;
    };
  }, []);

  return state;
}
