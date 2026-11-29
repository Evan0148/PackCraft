import { create } from "zustand";

export type QueueState = "waiting" | "analyzing" | "converting" | "success" | "failed" | "cancelled";

export interface QueueItem {
  id: string;
  filePath: string;
  sizeBytes: number;
  target: string | null;
  prefix: string | null;
  outputPath: string | null;
  keepCit: boolean | null;
  state: QueueState;
  detail: string;
  durationMs: number | null;
  progress: number | null;
  stage: string | null;
}

interface QueueStore {
  items: QueueItem[];
  busy: boolean;
  add: (paths: string[], sizeOf: (path: string) => number) => void;
  remove: (id: string) => void;
  update: (id: string, patch: Partial<QueueItem>) => void;
  resetFinished: () => void;
  setBusy: (busy: boolean) => void;
}

let seq = 0;

export const useQueue = create<QueueStore>((set, get) => ({
  items: [],
  busy: false,
  add: (paths, sizeOf) => {
    const existing = new Set(get().items.map((item) => item.filePath.toLowerCase()));
    const next = paths
      .filter((path) => !existing.has(path.toLowerCase()))
      .map((path) => ({
        id: `q-${++seq}`,
        filePath: path,
        sizeBytes: sizeOf(path),
        target: null,
        prefix: null,
        outputPath: null,
        keepCit: null,
        state: "waiting" as QueueState,
        detail: "",
        durationMs: null,
        progress: null,
        stage: null,
      }));
    if (next.length) set({ items: [...get().items, ...next] });
  },
  remove: (id) => set({ items: get().items.filter((item) => item.id !== id) }),
  update: (id, patch) =>
    set({ items: get().items.map((item) => (item.id === id ? { ...item, ...patch } : item)) }),
  resetFinished: () =>
    set({
      items: get().items.filter(
        (item) => item.state === "waiting" || item.state === "converting" || item.state === "analyzing",
      ),
    }),
  setBusy: (busy) => set({ busy }),
}));
