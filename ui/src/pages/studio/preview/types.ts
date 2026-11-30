import type { CatalogItem } from "../../../lib/types";
import type { HudKey } from "../model";

export type PreviewTab =
  | "all"
  | "crosshair"
  | "glint"
  | "fishing"
  | "outline"
  | "hud"
  | "item"
  | "cover";

export const PREVIEW_TABS: Array<{ value: PreviewTab; label: string }> = [
  { value: "all", label: "全部" },
  { value: "crosshair", label: "准星" },
  { value: "glint", label: "附魔" },
  { value: "fishing", label: "鱼竿线" },
  { value: "outline", label: "选框" },
  { value: "hud", label: "HUD" },
  { value: "item", label: "物品" },
  { value: "cover", label: "封面" },
];

export interface StudioPreviewState {
  crosshair: {
    enabled: boolean;
    rainbow: boolean;
    hideAttackIndicator: boolean;
    pixels: number[];
  };
  glint: {
    enabled: boolean;
    rainbow: boolean;
    color: string;
  };
  fishing: {
    enabled: boolean;
    rainbow: boolean;
    color: string;
    width: number;
  };
  outline: {
    enabled: boolean;
    rainbow: boolean;
    color: string;
    width: number;
  };
  hud: Record<HudKey, boolean>;
  hudNameBg: string;
  item: {
    item: CatalogItem | null;
    guiScale: number;
    handScale: number;
    outline: boolean;
    outlineColor: string;
    outlineRainbow: boolean;
    rename: string;
  };
  cover: {
    icon: string | null;
    description: string;
    target: string;
  };
}
