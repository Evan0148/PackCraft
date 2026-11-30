import { create } from "zustand";
import { invoke } from "../lib/bridge";
import type { ConversionResult, PresetInfo, Settings, TargetInfo } from "../lib/types";
import { defaultSettings } from "../lib/types";
import { normalizePath } from "../lib/format";

export type ToastTone = "success" | "error" | "info";

export interface Toast {
  id: number;
  tone: ToastTone;
  title: string;
  description?: string;
}

interface AppStore {
  ready: boolean;
  settings: Settings;
  targets: TargetInfo[];
  presets: PresetInfo[];
  lastResult: ConversionResult | null;
  toasts: Toast[];
  resolvedTheme: "dark" | "light";
  init: () => Promise<void>;
  patchSettings: (patch: Partial<Settings>) => void;
  persistSettings: () => Promise<void>;
  setLastResult: (result: ConversionResult | null) => void;
  toast: (tone: ToastTone, title: string, description?: string) => void;
  dismiss: (id: number) => void;
  applyTheme: (theme: Settings["theme"]) => void;
  toggleTheme: () => void;
}

let toastSeq = 0;

function resolveTheme(theme: Settings["theme"]): "dark" | "light" {
  if (theme === "Light") return "light";
  if (theme === "Dark") return "dark";
  if (typeof window !== "undefined" && window.matchMedia?.("(prefers-color-scheme: light)").matches) {
    return "light";
  }
  return "dark";
}

function applyThemeToDom(theme: Settings["theme"]): "dark" | "light" {
  const resolved = resolveTheme(theme);
  document.documentElement.dataset.theme = resolved;
  return resolved;
}

export const useApp = create<AppStore>((set, get) => ({
  ready: false,
  settings: defaultSettings(),
  targets: [],
  presets: [],
  lastResult: null,
  toasts: [],
  resolvedTheme: "dark",

  init: async () => {
    try {
      const [targets, presets, settings] = await Promise.all([
        invoke<TargetInfo[]>("list_targets"),
        invoke<PresetInfo[]>("list_crosshair_presets"),
        invoke<Settings>("load_settings"),
      ]);
      const resolvedTheme = applyThemeToDom(settings.theme);
      const normalizedSettings = { ...settings, defaultOutputDirectory: normalizePath(settings.defaultOutputDirectory) };
      set({ targets, presets, settings: normalizedSettings, resolvedTheme, ready: true });
    } catch (err) {
      set({ ready: true });
      get().toast("error", "初始化失败", err instanceof Error ? err.message : String(err));
    }
  },

  patchSettings: (patch) => set({ settings: { ...get().settings, ...patch, ...(patch.defaultOutputDirectory !== undefined ? { defaultOutputDirectory: normalizePath(patch.defaultOutputDirectory) } : {}) } }),

  persistSettings: async () => {
    try {
      const settings = get().settings;
      await invoke("save_settings", { settings: { ...settings, defaultOutputDirectory: normalizePath(settings.defaultOutputDirectory) } });
    } catch (err) {
      get().toast("error", "设置保存失败", err instanceof Error ? err.message : String(err));
    }
  },

  setLastResult: (lastResult) => set({ lastResult }),

  toast: (tone, title, description) => {
    const id = ++toastSeq;
    set({ toasts: [...get().toasts, { id, tone, title, description }] });
    window.setTimeout(() => {
      set({ toasts: get().toasts.filter((t) => t.id !== id) });
    }, tone === "error" ? 6500 : 4200);
  },

  dismiss: (id) => set({ toasts: get().toasts.filter((t) => t.id !== id) }),

  applyTheme: (theme) => {
    const resolvedTheme = applyThemeToDom(theme);
    set({ resolvedTheme });
    get().patchSettings({ theme });
    void get().persistSettings();
  },

  toggleTheme: () => {
    const next = get().resolvedTheme === "dark" ? "Light" : "Dark";
    get().applyTheme(next);
  },
}));
