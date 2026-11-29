import {
  Crosshair,
  Eye,
  Heart,
  Palette,
  Shield,
  Sword,
  User,
  type LucideIcon,
} from "lucide-react";
import { normalizeHex } from "../../lib/format";
import type { CrosshairStyle, CustomItemRule, SkyTargetRuntime } from "../../lib/types";

export const CANVAS_SIZE = 15;
export const PIXEL_COUNT = CANVAS_SIZE * CANVAS_SIZE * 4;

export const EASE: [number, number, number, number] = [0.22, 1, 0.36, 1];

export const RAINBOW_GRADIENT =
  "linear-gradient(90deg,#ff4d6d,#ffd166,#3de8a8,#4cc9f0,#a78bfa,#ff4d6d)";

export type HudKey =
  | "sharpness"
  | "goldenDurability"
  | "bowEnchantments"
  | "armorProtection"
  | "highlightNames"
  | "clearTooltips"
  | "rainbowOutline";

export interface HudTileDef {
  key: HudKey;
  label: string;
  tag: string;
  icon: LucideIcon;
}

export const HUD_TILES: HudTileDef[] = [
  { key: "sharpness", label: "剑锋利等级数字", tag: "Sharpness", icon: Sword },
  { key: "goldenDurability", label: "金剑剩余耐久", tag: "Golden", icon: Heart },
  { key: "bowEnchantments", label: "弓附魔等级", tag: "Bow", icon: Crosshair },
  { key: "armorProtection", label: "护甲保护等级", tag: "Armor", icon: Shield },
  { key: "highlightNames", label: "高亮玩家昵称", tag: "NameTag", icon: User },
  { key: "clearTooltips", label: "透明提示框底色", tag: "Tooltips", icon: Eye },
  { key: "rainbowOutline", label: "彩虹方块选框", tag: "Rainbow", icon: Palette },
];

export const CROSSHAIR_STYLE_OPTIONS: Array<{ value: CrosshairStyle; label: string }> = [
  { value: "Cross", label: "十字" },
  { value: "Dot", label: "圆点" },
  { value: "Ring", label: "圆环" },
  { value: "Diamond", label: "菱形" },
];

export const SKY_OPTIONS: Array<{ value: SkyTargetRuntime; label: string }> = [
  { value: "Preserve", label: "保持原样" },
  { value: "Auto", label: "自动适配" },
  { value: "Optifine", label: "OptiFine" },
  { value: "FabricSkyBoxes", label: "FabricSkyBoxes" },
  { value: "Nuit", label: "Nuit (26.1+)" },
];

export function emptyPixels(): number[] {
  return new Array<number>(PIXEL_COUNT).fill(0);
}

export function pixelsToDataUrl(pixels: number[]): string {
  const canvas = document.createElement("canvas");
  canvas.width = CANVAS_SIZE;
  canvas.height = CANVAS_SIZE;
  const ctx = canvas.getContext("2d");
  if (!ctx) return "";
  const data = new Uint8ClampedArray(PIXEL_COUNT);
  for (let i = 0; i < PIXEL_COUNT; i++) data[i] = pixels[i] ?? 0;
  ctx.putImageData(new ImageData(data, CANVAS_SIZE, CANVAS_SIZE), 0, 0);
  return canvas.toDataURL("image/png");
}

export function hexToRgb(hex: string): [number, number, number] {
  const safe = normalizeHex(hex);
  return [
    parseInt(safe.slice(1, 3), 16),
    parseInt(safe.slice(3, 5), 16),
    parseInt(safe.slice(5, 7), 16),
  ];
}

export function ruleSummary(rule: CustomItemRule): string {
  let text = `${rule.item_id} | GUI ${(rule.gui_scale ?? 1).toFixed(2)}× · 手持 ${(rule.hand_scale ?? 1).toFixed(2)}×`;
  if (rule.rainbow_outline) text += " · 彩虹描边";
  else if (rule.outline_color_hex) text += ` · 描边 ${rule.outline_color_hex}`;
  if (rule.custom_display_name) text += ` · 改名「${rule.custom_display_name}」`;
  return text;
}
