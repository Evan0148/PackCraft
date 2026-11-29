import { Channel } from "@tauri-apps/api/core";
import { create } from "zustand";
import { invoke, toJobFailure } from "../lib/bridge";

type Offer = { readonly kind: "available"; readonly version: string };
type CheckResult = { readonly kind: "disabled" } | { readonly kind: "current" } | Offer;
type Progress =
  | { readonly kind: "downloading"; readonly received: number; readonly total: number | null }
  | { readonly kind: "installing" };
type UpdateState = CheckResult | Progress
  | { readonly kind: "idle" | "checking" }
  | { readonly kind: "error"; readonly message: string; readonly offer?: Offer };

type UpdateStore = {
  readonly state: UpdateState;
  readonly check: () => Promise<void>;
  readonly install: () => Promise<void>;
};

export function updatePending(state: UpdateState): boolean {
  return state.kind === "checking" || state.kind === "downloading" || state.kind === "installing";
}

export const useUpdate = create<UpdateStore>((set, get) => ({
  state: { kind: "idle" },
  async check() {
    if (updatePending(get().state)) return;
    set({ state: { kind: "checking" } });
    try {
      set({ state: await invoke<CheckResult>("check_update") });
    } catch (error) {
      set({ state: { kind: "error", message: toJobFailure(error).message } });
    }
  },
  async install() {
    const { state } = get();
    const offer = state.kind === "available" ? state : state.kind === "error" ? state.offer : undefined;
    if (!offer) return;
    const progress = new Channel<Progress>((event) => set({ state: event }));
    set({ state: { kind: "downloading", received: 0, total: null } });
    try {
      await invoke("install_update", { version: offer.version, progress });
      set({ state: { kind: "installing" } });
    } catch (error) {
      set({ state: { kind: "error", message: toJobFailure(error).message, offer } });
    }
  },
}));
