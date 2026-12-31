import type { LightningCustomOptions, LightningScheme } from "../../../lib/types";

export interface LightningSchemeMeta {
  value: LightningScheme;
  label: string;
  hint: string;
}

export interface LightningColorPreset {
  id: string;
  label: string;
  baseColor: string;
  starColor: string;
  swatch: string;
  patch?: Partial<LightningCustomOptions>;
}

export const LIGHTNING_SCHEMES: LightningSchemeMeta[] = [
  { value: "Starfield", label: "无尽贪婪·星空闪电", hint: "多层星海与闪烁十字星点" },
  { value: "Aurora", label: "极光星云闪电", hint: "流动极光丝带与轻盈星屑" },
  { value: "Void", label: "虚空裂隙闪电", hint: "深邃暗域配裂纹亮边与星芒" },
  { value: "GalaxyVortex", label: "银河漩涡闪电", hint: "螺旋星臂卷动与高密星核" },
  { value: "CrystalPrism", label: "棱镜晶簇闪电", hint: "多面菱格折射与棱镜色散" },
  { value: "PixelStorm", label: "复古像素雷暴", hint: "Minecraft 像素风噪点与方块星" },
  { value: "PlasmaArc", label: "电弧能量闪电", hint: "高频跃动电弧 filament 与微星" },
  { value: "PureBeam", label: "纯净光柱闪电", hint: "柔光能量柱，去噪简洁通透" },
];

export const LIGHTNING_PRESETS: LightningColorPreset[] = [
  {
    id: "avaritia",
    label: "无尽贪婪原版",
    baseColor: "#1E7E91",
    starColor: "#EEFFFF",
    swatch: "linear-gradient(135deg,#092431,#1e7e91 58%,#dcffff)",
    patch: {
      base_brightness: 0.6,
      brightness: 1.0,
      breathing_enabled: true,
      breathing_speed: 2.0,
      breathing_amplitude: 1.0,
    },
  },
  {
    id: "end_amethyst",
    label: "末地紫晶",
    baseColor: "#7E4FD6",
    starColor: "#F6E7FF",
    swatch: "linear-gradient(135deg,#20103a,#7e4fd6 60%,#f6e7ff)",
  },
  {
    id: "deep_cobalt",
    label: "深空苍蓝",
    baseColor: "#2F6EE8",
    starColor: "#DCEEFF",
    swatch: "linear-gradient(135deg,#0d1d47,#2f6ee8 60%,#dceeff)",
  },
  {
    id: "solar_corona",
    label: "赤焰日冕",
    baseColor: "#E06A2E",
    starColor: "#FFF3C4",
    swatch: "linear-gradient(135deg,#3b150c,#e06a2e 60%,#fff3c4)",
  },
  {
    id: "emerald_rift",
    label: "翠绿翡翠",
    baseColor: "#1FA67A",
    starColor: "#E6FFF4",
    swatch: "linear-gradient(135deg,#0c2f27,#1fa67a 60%,#e6fff4)",
  },
  {
    id: "sakura_dream",
    label: "樱粉幻梦",
    baseColor: "#DF6DA8",
    starColor: "#FFF0F8",
    swatch: "linear-gradient(135deg,#3c1630,#df6da8 60%,#fff0f8)",
  },
  {
    id: "ice_crystal",
    label: "极昼冰晶",
    baseColor: "#5EB8E5",
    starColor: "#FFFFFF",
    swatch: "linear-gradient(135deg,#1d415c,#5eb8e5 60%,#ffffff)",
    patch: { brighten_day_stars: true },
  },
  {
    id: "rainbow_prism",
    label: "彩虹霓虹",
    baseColor: "#35C4B6",
    starColor: "#FFFFFF",
    swatch: "linear-gradient(135deg,#ff4d6d,#ffd166,#3de8a8,#4cc9f0,#a78bfa)",
    patch: {
      breathing_enabled: true,
      breathing_speed: 3.4,
      breathing_amplitude: 1.0,
    },
  },
  {
    id: "obsidian_gold",
    label: "黑金耀斑",
    baseColor: "#C9962E",
    starColor: "#FFF4B8",
    swatch: "linear-gradient(135deg,#1c160b,#c9962e 62%,#fff4b8)",
    patch: { base_brightness: 0.48, edge_glow: 0.8 },
  },
  {
    id: "crimson_moon",
    label: "猩红血月",
    baseColor: "#C92E42",
    starColor: "#FFD6DC",
    swatch: "linear-gradient(135deg,#2e0b12,#c92e42 60%,#ffd6dc)",
  },
  {
    id: "wither_soul",
    label: "灵魂幽火",
    baseColor: "#1FB0C9",
    starColor: "#C9FFFF",
    swatch: "linear-gradient(135deg,#072730,#1fb0c9 58%,#c9ffff)",
  },
  {
    id: "warden_sculk",
    label: "幽匿深暗",
    baseColor: "#0F5C6E",
    starColor: "#64F4E6",
    swatch: "linear-gradient(135deg,#041319,#0f5c6e 60%,#64f4e6)",
    patch: { base_brightness: 0.42, brightness: 1.15 },
  },
  {
    id: "nebula_sunset",
    label: "落日星云",
    baseColor: "#C8558A",
    starColor: "#FFE199",
    swatch: "linear-gradient(135deg,#2a1236,#c8558a 52%,#ffe199)",
  },
  {
    id: "mint_aurora",
    label: "薄荷极光",
    baseColor: "#32D49B",
    starColor: "#E6FFF9",
    swatch: "linear-gradient(135deg,#0a2f2a,#32d49b 58%,#e6fff9)",
  },
  {
    id: "violet_storm",
    label: "雷霆紫电",
    baseColor: "#8C3DFF",
    starColor: "#EAD8FF",
    swatch: "linear-gradient(135deg,#1d0d3d,#8c3dff 60%,#ead8ff)",
  },
  {
    id: "nether_lava",
    label: "下界熔火",
    baseColor: "#D9461C",
    starColor: "#FFD970",
    swatch: "linear-gradient(135deg,#331008,#d9461c 58%,#ffd970)",
  },
  {
    id: "moonlight_silver",
    label: "银月霜华",
    baseColor: "#788BA8",
    starColor: "#F2F7FF",
    swatch: "linear-gradient(135deg,#1d2433,#788ba8 58%,#f2f7ff)",
    patch: { brighten_day_stars: true },
  },
  {
    id: "cyber_cyan",
    label: "赛博电青",
    baseColor: "#00D4FF",
    starColor: "#FF9CEE",
    swatch: "linear-gradient(135deg,#071a2f,#00d4ff 55%,#ff9cee)",
    patch: { breathing_enabled: true, breathing_speed: 2.8, breathing_amplitude: 0.9 },
  },
];

export function defaultLightningOptions(): LightningCustomOptions {
  return {
    scheme: "Starfield",
    preset_id: "avaritia",
    brightness: 1.0,
    base_brightness: 0.6,
    star_sparsity: 240,
    star_scale: 1.0,
    base_color_hex: "#1E7E91",
    star_color_hex: "#EEFFFF",
    brighten_day_stars: false,
    breathing_enabled: true,
    breathing_speed: 2.0,
    breathing_amplitude: 1.0,
    translucent: true,
    base_opacity: 1.0,
    overall_intensity: 3.0,
    parallax_enabled: true,
    parallax_strength: 0.3,
    pitch_damping: 0.6,
    layers: 3,
    time_scale: 1.0,
    edge_glow: 0.55,
    twinkle_strength: 0.65,
    fog_influence: 1.0,
  };
}

export function lightningSchemeLabel(scheme: LightningScheme): string {
  return LIGHTNING_SCHEMES.find((item) => item.value === scheme)?.label ?? scheme;
}

export function lightningPresetLabel(presetId: string | null): string {
  if (!presetId) return "自定义配色";
  return LIGHTNING_PRESETS.find((item) => item.id === presetId)?.label ?? "自定义配色";
}

export function parseRgbNorm(hex: string, fallback: [number, number, number]): [number, number, number] {
  const clean = hex.trim().replace(/^#/, "");
  if (clean.length === 3) {
    const r = parseInt(clean[0] + clean[0], 16);
    const g = parseInt(clean[1] + clean[1], 16);
    const b = parseInt(clean[2] + clean[2], 16);
    if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) {
      return [r / 255, g / 255, b / 255];
    }
  }
  if (clean.length === 6) {
    const r = parseInt(clean.slice(0, 2), 16);
    const g = parseInt(clean.slice(2, 4), 16);
    const b = parseInt(clean.slice(4, 6), 16);
    if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) {
      return [r / 255, g / 255, b / 255];
    }
  }
  return fallback;
}

export function hueShiftRgb(
  rgb: [number, number, number],
  angle: number,
): [number, number, number] {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const k = 0.57735027;
  const dot = k * (rgb[0] + rgb[1] + rgb[2]);
  const cross0 = k * (rgb[2] - rgb[1]);
  const cross1 = k * (rgb[0] - rgb[2]);
  const cross2 = k * (rgb[1] - rgb[0]);
  return [
    Math.max(0, Math.min(1, rgb[0] * c + cross0 * s + k * dot * (1 - c))),
    Math.max(0, Math.min(1, rgb[1] * c + cross1 * s + k * dot * (1 - c))),
    Math.max(0, Math.min(1, rgb[2] * c + cross2 * s + k * dot * (1 - c))),
  ];
}

export function rgbCss(rgb: [number, number, number], alpha = 1): string {
  const r = Math.round(Math.max(0, Math.min(1, rgb[0])) * 255);
  const g = Math.round(Math.max(0, Math.min(1, rgb[1])) * 255);
  const b = Math.round(Math.max(0, Math.min(1, rgb[2])) * 255);
  return `rgba(${r},${g},${b},${Math.max(0, Math.min(1, alpha)).toFixed(3)})`;
}
