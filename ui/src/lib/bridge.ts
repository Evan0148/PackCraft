import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen as tauriListen } from "@tauri-apps/api/event";
import { demoInvoke, demoListen } from "./demo";
import type { JobFailure } from "./types";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauri) return tauriInvoke<T>(cmd, args);
  return demoInvoke<T>(cmd, args);
}

export function listen<T>(event: string, handler: (payload: T) => void): Promise<() => void> {
  if (isTauri) return tauriListen<T>(event, (e) => handler(e.payload));
  return Promise.resolve(demoListen<T>(event, handler));
}

export function toJobFailure(err: unknown): JobFailure {
  if (typeof err === "object" && err !== null && "kind" in err && "message" in err) {
    const failure = err as JobFailure;
    if (failure.kind === "cancelled" || failure.kind === "invalid" || failure.kind === "failed") {
      return failure;
    }
  }
  if (typeof err === "string") return { kind: "failed", message: err };
  return { kind: "failed", message: err instanceof Error ? err.message : String(err) };
}

export async function windowControl(action: "minimize" | "toggle-maximize" | "close"): Promise<void> {
  if (!isTauri) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const win = getCurrentWindow();
  if (action === "minimize") await win.minimize();
  else if (action === "toggle-maximize") await win.toggleMaximize();
  else await win.close();
}
