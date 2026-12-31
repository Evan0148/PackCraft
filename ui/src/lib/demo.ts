import type {
  CatalogItem,
  ConversionResult,
  JobProgressEvent,
  PresetInfo,
  Settings,
  SplitBlockTexture,
  SplitGroup,
  SplitOptions,
  TargetInfo,
  VerifyCheck,
  VerificationReport,
} from "./types";
import { LATEST_CHANGELOG_VERSION } from "./changelog";
import { defaultSettings } from "./types";
import { BLOCK_TEXTURES } from "../pages/studio/preview/mcAssets";

type Handler = (payload: unknown) => void;

const handlers = new Map<string, Set<Handler>>();
const cancelled = new Set<string>();

export function demoListen<T>(event: string, handler: (payload: T) => void): () => void {
  const set = handlers.get(event) ?? new Set<Handler>();
  set.add(handler as Handler);
  handlers.set(event, set);
  return () => set.delete(handler as Handler);
}

function emit(event: string, payload: unknown) {
  handlers.get(event)?.forEach((handler) => handler(payload));
}

const GENERATIONS: Array<[string, number, string[]]> = [
  ["1.8.9", 1, ["1.6.1", "1.7.10", "1.8.9"]],
  ["1.10.2", 2, ["1.9", "1.10.2"]],
  ["1.12.2", 3, ["1.11", "1.12.2"]],
  ["1.14.4", 4, ["1.13", "1.14.4"]],
  ["1.16.1", 5, ["1.15", "1.16.1"]],
  ["1.16.5", 6, ["1.16.2", "1.16.5"]],
  ["1.17.1", 7, ["1.17", "1.17.1"]],
  ["1.18.2", 8, ["1.18", "1.18.2"]],
  ["1.19.2", 9, ["1.19", "1.19.2"]],
  ["1.19.3", 12, ["1.19.3"]],
  ["1.19.4", 13, ["1.19.4"]],
  ["1.20.1", 15, ["1.20", "1.20.1"]],
  ["1.20.2", 18, ["1.20.2"]],
  ["1.20.4", 22, ["1.20.3", "1.20.4"]],
  ["1.20.6", 32, ["1.20.5", "1.20.6"]],
  ["1.21.1", 34, ["1.21", "1.21.1"]],
  ["1.21.3", 42, ["1.21.2", "1.21.3"]],
  ["1.21.4", 46, ["1.21.4"]],
  ["1.21.5", 55, ["1.21.5"]],
  ["1.21.6", 63, ["1.21.6"]],
  ["1.21.8", 64, ["1.21.7", "1.21.8"]],
  ["1.21.9", 69, ["1.21.9"]],
  ["1.21.10", 69, ["1.21.10"]],
  ["1.21.11", 75, ["1.21.11"]],
  ["26.1.2", 84, ["26.1", "26.1.2"]],
  ["26.2", 88, ["26.2"]],
  ["26.3", 97, ["26.3"]],
  ["26.4-snapshot-1", 98, ["26.4-snapshot-1"]],
  ["26.4-snapshot-2", 99, ["26.4-snapshot-2"]],
  ["26.4", 100, ["26.4"]],
];

const TARGETS: TargetInfo[] = GENERATIONS.map(([version, packFormat, versions]) => ({
  version,
  packFormat,
  versions,
  useItemDefinitions: packFormat >= 46,
  newShaderSystem: packFormat >= 69,
}));

function canvasUrl(size: number, draw: (ctx: CanvasRenderingContext2D) => void): string {
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext("2d");
  if (!ctx) return "";
  ctx.imageSmoothingEnabled = false;
  draw(ctx);
  return canvas.toDataURL("image/png");
}

type Pixels = Uint8ClampedArray;

function emptyPixels(): Pixels {
  return new Uint8ClampedArray(15 * 15 * 4);
}

function setPixel(pixels: Pixels, x: number, y: number, r: number, g: number, b: number, a = 255) {
  if (x < 0 || y < 0 || x >= 15 || y >= 15) return;
  const i = (y * 15 + x) * 4;
  pixels[i] = r;
  pixels[i + 1] = g;
  pixels[i + 2] = b;
  pixels[i + 3] = a;
}

function pixelsToUrl(pixels: Pixels): string {
  return canvasUrl(15, (ctx) => {
    const image = ctx.createImageData(15, 15);
    image.data.set(pixels);
    ctx.putImageData(image, 0, 0);
  });
}

function outlinePixels(pixels: Pixels): Pixels {
  const out = new Uint8ClampedArray(pixels);
  for (let y = 0; y < 15; y++) {
    for (let x = 0; x < 15; x++) {
      const i = (y * 15 + x) * 4;
      if (pixels[i + 3] > 0) continue;
      const near =
        (x > 0 && pixels[(y * 15 + x - 1) * 4 + 3] > 0) ||
        (x < 14 && pixels[(y * 15 + x + 1) * 4 + 3] > 0) ||
        (y > 0 && pixels[((y - 1) * 15 + x) * 4 + 3] > 0) ||
        (y < 14 && pixels[((y + 1) * 15 + x) * 4 + 3] > 0);
      if (near) {
        out[i] = 0;
        out[i + 1] = 0;
        out[i + 2] = 0;
        out[i + 3] = 255;
      }
    }
  }
  return out;
}

function patternPixels(kind: string, color: [number, number, number] = [255, 255, 255]): Pixels {
  const p = emptyPixels();
  const draw = (x: number, y: number) => setPixel(p, x, y, color[0], color[1], color[2], 255);
  if (kind === "cross" || kind === "long" || kind === "small") {
    const arm = kind === "long" ? 6 : kind === "small" ? 2 : 4;
    for (let i = 1; i <= arm; i++) {
      draw(7 - i, 7);
      draw(7 + i, 7);
      draw(7, 7 - i);
      draw(7, 7 + i);
    }
    draw(7, 7);
    return outlinePixels(p);
  }
  if (kind === "dot") {
    draw(7, 7);
    draw(6, 7);
    draw(7, 6);
    draw(6, 6);
    return outlinePixels(p);
  }
  if (kind === "ring") {
    for (let y = 0; y < 15; y++) {
      for (let x = 0; x < 15; x++) {
        const d = Math.hypot(x - 7, y - 7);
        if (d > 4.2 && d < 5.6) draw(x, y);
      }
    }
    return outlinePixels(p);
  }
  if (kind === "diamond") {
    for (let y = 0; y < 15; y++) {
      for (let x = 0; x < 15; x++) {
        const d = Math.abs(x - 7) + Math.abs(y - 7);
        if (d === 5) draw(x, y);
      }
    }
    return outlinePixels(p);
  }
  if (kind === "bracket") {
    for (let i = 2; i <= 6; i++) {
      draw(4, 7 - i);
      draw(4, 7 + i);
      draw(10, 7 - i);
      draw(10, 7 + i);
    }
    return outlinePixels(p);
  }
  if (kind === "chevron") {
    for (let i = 0; i <= 4; i++) {
      draw(7 - i, 4 + i);
      draw(7 + i, 4 + i);
    }
    return outlinePixels(p);
  }
  if (kind === "corner") {
    for (const [cx, cy] of [
      [3, 3],
      [11, 3],
      [3, 11],
      [11, 11],
    ]) {
      draw(cx, cy);
      draw(cx + 1, cy);
      draw(cx, cy + 1);
    }
    return outlinePixels(p);
  }
  if (kind === "t") {
    for (let i = -3; i <= 3; i++) draw(7 + i, 4);
    for (let i = 0; i <= 3; i++) draw(7, 4 + i);
    return outlinePixels(p);
  }
  if (kind === "x") {
    for (let i = 1; i <= 3; i++) {
      draw(7 - i, 7 - i);
      draw(7 + i, 7 + i);
      draw(7 - i, 7 + i);
      draw(7 + i, 7 - i);
    }
    return outlinePixels(p);
  }
  for (let i = 2; i <= 12; i++) draw(i, 7);
  return outlinePixels(p);
}

const PRESET_DEFS: Array<[string, string, string]> = [
  ["p-cross", "经典十字", "cross"],
  ["p-small", "小十字", "small"],
  ["p-long", "长十字", "long"],
  ["p-dot", "极简圆点", "dot"],
  ["p-ring", "细环", "ring"],
  ["p-diamond", "菱形", "diamond"],
  ["p-bracket", "方括号", "bracket"],
  ["p-chevron", "箭头", "chevron"],
  ["p-corner", "四角", "corner"],
  ["p-t", "T 形", "t"],
  ["p-x", "斜叉", "x"],
  ["p-bar", "横线", "bar"],
];

const PRESETS: PresetInfo[] = PRESET_DEFS.map(([id, name, kind]) => ({
  id,
  name,
  preview: pixelsToUrl(patternPixels(kind)),
}));

const ITEMS: CatalogItem[] = [
  ["diamond_sword", "Diamond Sword", "钻石剑"],
  ["netherite_sword", "Netherite Sword", "下界合金剑"],
  ["golden_sword", "Golden Sword", "金剑"],
  ["iron_sword", "Iron Sword", "铁剑"],
  ["wooden_sword", "Wooden Sword", "木剑"],
  ["stone_sword", "Stone Sword", "石剑"],
  ["diamond_axe", "Diamond Axe", "钻石斧"],
  ["netherite_axe", "Netherite Axe", "下界合金斧"],
  ["bow", "Bow", "弓"],
  ["crossbow", "Crossbow", "弩"],
  ["trident", "Trident", "三叉戟"],
  ["shield", "Shield", "盾牌"],
  ["totem_of_undying", "Totem of Undying", "不死图腾"],
  ["ender_pearl", "Ender Pearl", "末影珍珠"],
  ["golden_apple", "Golden Apple", "金苹果"],
  ["enchanted_golden_apple", "Enchanted Golden Apple", "附魔金苹果"],
  ["diamond_helmet", "Diamond Helmet", "钻石头盔"],
  ["netherite_chestplate", "Netherite Chestplate", "下界合金胸甲"],
  ["iron_leggings", "Iron Leggings", "铁护腿"],
  ["diamond_boots", "Diamond Boots", "钻石靴子"],
  ["emerald", "Emerald", "绿宝石"],
  ["diamond", "Diamond", "钻石"],
  ["netherite_ingot", "Netherite Ingot", "下界合金锭"],
  ["compass", "Compass", "指南针"],
  ["clock", "Clock", "时钟"],
  ["fishing_rod", "Fishing Rod", "钓鱼竿"],
  ["blaze_rod", "Blaze Rod", "烈焰棒"],
  ["ender_eye", "Eye of Ender", "末影之眼"],
  ["firework_rocket", "Firework Rocket", "烟花火箭"],
  ["arrow", "Arrow", "箭"],
].map(([id, english, chinese]) => ({
  id,
  english,
  chinese,
  translation: chinese,
  model: `item/${id}`,
}));

function demoAnalysis() {
  return {
    input_path: "D:\\ResourcePacks\\BedWars-1.8.9.zip",
    pack_root_found: true,
    mcmeta_present: true,
    source_pack_format: 15,
    has_optifine_cit: true,
    cit_rule_count: 12,
    cit_affected_items: ["diamond_sword", "golden_sword", "bow", "compass"],
    has_model_overrides: true,
    override_affected_items: ["shield", "compass", "clock"],
    has_core_shaders: true,
    shader_files: [
      "shaders/core/rendertype_text.vsh",
      "shaders/core/rendertype_text.fsh",
      "shaders/core/rendertype_entity_translucent_cull.vsh",
    ],
    has_font_override: true,
    has_format_version_fields: true,
    has_legacy_grass_refs: true,
    total_file_count: 412,
    warnings: ["检测到 2 个伪装为 .png 的 JPEG 贴图，将自动重编码。"],
    sound_file_count: 34,
    sound_warnings: ["sounds/lang/ 下 6 个文件不会在游戏中播放。"],
    disguised_jpeg_count: 2,
    non_square_panorama_count: 1,
    legacy_gui_detected: true,
    legacy_environment_split_needed: true,
    legacy_entity_or_block_texture_count: 18,
    optifine_ctm_count: 4,
    is_rar_input: false,
    has_min_format_only: false,
    native_item_definition_count: 0,
    custom_sky_layer_count: 2,
    custom_sky_summary: "自定义天空 2 层（主层 + 云层）",
  };
}

function demoPackIcon(): string {
  return canvasUrl(64, (ctx) => {
    const grad = ctx.createLinearGradient(0, 0, 64, 64);
    grad.addColorStop(0, "#0f2a22");
    grad.addColorStop(1, "#071018");
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, 64, 64);
    ctx.fillStyle = "#3DE8A8";
    for (let i = 0; i < 8; i++) ctx.fillRect(20 + i * 2, 46 - i * 4, 8, 4);
    ctx.fillRect(28, 44, 8, 6);
    ctx.fillStyle = "#8CF5CF";
    ctx.fillRect(20, 42, 6, 4);
  });
}

function demoSky(): string {
  const canvas = document.createElement("canvas");
  canvas.width = 768;
  canvas.height = 384;
  const ctx = canvas.getContext("2d");
  if (!ctx) return "";
  const grad = ctx.createLinearGradient(0, 0, 0, 384);
  grad.addColorStop(0, "#0b1330");
  grad.addColorStop(0.55, "#1d2a55");
  grad.addColorStop(0.78, "#5a3f6b");
  grad.addColorStop(1, "#c67c6a");
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, 768, 384);
  ctx.globalAlpha = 0.35;
  for (let i = 0; i < 90; i++) {
    const x = (i * 97) % 768;
    const y = (i * 53) % 210;
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(x, y, 1.5, 1.5);
  }
  ctx.globalAlpha = 1;
  ctx.fillStyle = "rgba(255,255,255,0.12)";
  for (let i = 0; i < 14; i++) {
    const w = 90 + ((i * 37) % 120);
    ctx.fillRect((i * 131) % 700, 220 + ((i * 29) % 90), w, 8);
  }
  return canvas.toDataURL("image/png");
}

function demoResult(outputPath: string, target: string): ConversionResult {
  return {
    output_path: outputPath,
    dry_run: false,
    report: {
      source_pack_format: 15,
      target,
      items_migrated: [
        { item: "diamond_sword", source: "optifine/cit/bedwars/diamond_sword.properties", rules: 8, condition: "enchantments + count" },
        { item: "golden_sword", source: "optifine/cit/bedwars/golden_sword.properties", rules: 4, condition: "enchantments" },
        { item: "compass", source: "assets/minecraft/models/item/compass.json", rules: 6, condition: "angle → compass" },
        { item: "shield", source: "assets/minecraft/models/item/shield.json", rules: 2, condition: "using_item" },
        { item: "bow", source: "optifine/cit/bedwars/bow.properties", rules: 3, condition: "damage + count" },
      ],
      shaders_migrated: [
        "rendertype_text.vsh",
        "rendertype_text.fsh",
        "rendertype_item_entity_translucent_cull.vsh",
      ],
      shaders_dropped: ["rendertype_entity_glint.fsh"],
      dropped_features: [
        { feature: "damageMask", item: "diamond_sword", reason: "1.21.10 items 定义无原生等价条件" },
        { feature: "nbt.CustomModelData 深度匹配", item: "bow", reason: "仅组件谓词可等价覆盖" },
      ],
      warnings: [
        "sounds/lang/ 下 6 个文件不会在游戏中播放，已列入诊断。",
        "2 个伪装为 .png 的 JPEG 贴图已重编码为真实 PNG。",
        "非正方形全景图已自动正方形化以适配 1.21.5+。",
      ],
      json_valid: true,
      output_file_count: 438,
      deleted_file_count: 21,
      textures_migrated: 64,
    },
    verification: {
      passed: true,
      checks: demoChecks(),
    },
  };
}

function demoChecks(): VerifyCheck[] {
  return [
    { id: "mcmeta", name: "pack.mcmeta 格式与描述", status: "Pass", details: ["min_format 69 / max_format 69，description 保留 § 颜色码。"] },
    { id: "json", name: "JSON 严格解析", status: "Pass", details: ["全部 214 个 JSON 文件均可解析，无 BOM。"] },
    { id: "items", name: "items 定义结构", status: "Pass", details: ["5 个 items 定义条件树结构合法。"] },
    { id: "refs", name: "引用可解析", status: "Pass", details: ["模型 / 贴图 / 音效引用全部命中。"] },
    { id: "cleanup", name: "残留清理", status: "Pass", details: ["optifine/cit 已移除，孤立 .mcmeta 已清理。"] },
    { id: "shaders", name: "着色器版本与导入", status: "Warning", details: ["1 个自定义着色器引用了已废弃 API，已回退原版。"] },
  ];
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function simulateJob(
  jobId: string,
  stages: Array<[JobProgressEvent["stage"], string, number | null]>,
  stepMs = 320,
): Promise<void> {
  for (const [stage, message, percent] of stages) {
    if (cancelled.has(jobId)) throw { kind: "cancelled", message: "任务已取消。" };
    emit("job-progress", { jobId, stage, message, percent } satisfies JobProgressEvent);
    await delay(stepMs);
  }
}

const SETTINGS_KEY = "rpc-demo-settings";

function loadDemoSettings(): Settings {
  try {
    const raw = localStorage.getItem(SETTINGS_KEY);
    if (raw) return { ...defaultSettings(), ...(JSON.parse(raw) as Settings) };
  } catch {
    /* ignore */
  }
  return defaultSettings();
}

export async function demoInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const a = (args ?? {}) as Record<string, any>;
  switch (cmd) {
    case "list_targets":
      return TARGETS as unknown as T;
    case "list_crosshair_presets":
      return PRESETS as unknown as T;
    case "search_items": {
      const query = String(a.query ?? "").toLowerCase();
      const filtered = ITEMS.filter(
        (item) =>
          !query ||
          item.id.includes(query) ||
          item.english.toLowerCase().includes(query) ||
          item.chinese.includes(query),
      );
      return filtered.slice(0, Number(a.limit ?? 35)) as unknown as T;
    }
    case "get_preview_item_texture":
      return null as unknown as T;
    case "analyze":
      return {
        analysis: demoAnalysis(),
        packIcon: demoPackIcon(),
        skyPreview: demoSky(),
        skyCaption: "天空盒全景预览 · overworld/day",
      } as unknown as T;
    case "convert": {
      const jobId = String(a.jobId ?? "demo");
      const options = a.options as { output_path: string | null; target: string };
      await simulateJob(jobId, [
        ["Analyzing", "正在分析资源包…", 4],
        ["Mcmeta", "重写 pack.mcmeta…", 10],
        ["ItemModels", "迁移 OptiFine CIT 与 overrides…", 24],
        ["Shaders", "对齐官方着色器基线…", 38],
        ["Fonts", "注入 font reference provider…", 46],
        ["BlockModels", "清理 Bedrock 遗留字段…", 54],
        ["Textures", "重编码伪装 JPEG 与图集拆分…", 68],
        ["Sounds", "诊断音效可播放性…", 78],
        ["Packing", "确定性打包 438 个条目…", 90],
        ["Verifying", "对输出 zip 再校验…", 97],
        ["Done", "转换完成", 100],
      ]);
      return demoResult(options.output_path ?? "D:\\Demo\\pack-1.21.10.zip", options.target) as unknown as T;
    }
    case "build_overlay": {
      const jobId = String(a.jobId ?? "demo");
      await simulateJob(
        jobId,
        [
          ["Analyzing", "准备覆盖包骨架…", 8],
          ["ItemModels", "合成准星与光效着色器…", 34],
          ["Textures", "绘制 HUD 与物品描边…", 62],
          ["Packing", "写入覆盖包…", 88],
          ["Verifying", "校验覆盖包…", 98],
          ["Done", "覆盖包生成完成", 100],
        ],
        260,
      );
      return demoResult(String((a.options as any)?.output_path ?? "D:\\Demo\\Custom-Overlay.zip"), "1.21.10") as unknown as T;
    }
    case "verify": {
      await delay(700);
      const report: VerificationReport = { passed: true, checks: demoChecks() };
      return report as unknown as T;
    }
    case "split_analyze": {
      await delay(550);
      const blocks = demoBlockTextures();
      const blocksBytes = blocks.reduce((sum, item) => sum + item.bytes, 0);
      const counts: Record<SplitGroup, number> = {
        crosshair: 2,
        sky: 5,
        glint: 3,
        lines: 2,
        hud: 4,
        font: 2,
        cit: 12,
        sound: 6,
        blocks: blocks.length + blocks.filter((b) => b.animated).length,
      };
      const labels: Record<SplitGroup, string> = {
        crosshair: "准星",
        sky: "天空",
        glint: "附魔流光",
        lines: "鱼竿线 / 选框",
        hud: "PVP HUD",
        font: "字体",
        cit: "CIT / 物品",
        sound: "音效",
        blocks: "方块类",
      };
      return {
        input_path: String(a.inputPath ?? "D:\\ResourcePacks\\BedWars-1.8.9.zip"),
        source_pack_format: 15,
        groups: (Object.keys(counts) as SplitGroup[]).map((group) => ({
          group,
          label: labels[group],
          files: counts[group],
          bytes: group === "blocks" ? blocksBytes : counts[group] * 4096,
        })),
        blocks,
        warnings: [],
      } as unknown as T;
    }
    case "split_block_previews": {
      await delay(140);
      const paths = (a.paths as string[]) ?? [];
      const out: Record<string, string> = {};
      for (const path of paths) {
        out[path] = demoBlockPreview(path);
      }
      return out as unknown as T;
    }
    case "split_run": {
      await delay(900);
      const options = a.options as SplitOptions;
      const selected: SplitGroup[] = options.groups.length
        ? options.groups
        : ["crosshair", "sky", "glint", "lines", "hud", "font", "cit", "sound", "blocks"];
      const outputDir = options.output_dir || "D:\\Demo";
      const blockCount = options.selected_blocks ? options.selected_blocks.length : demoBlockTextures().length;
      if (options.separate) {
        return {
          outputs: selected.map((group) => ({
            group,
            path: `${outputDir}\\demo-${group}.zip`,
            files: group === "blocks" ? blockCount : 1,
          })),
          warnings: [],
        } as unknown as T;
      }
      return {
        outputs: [{ group: null, path: `${outputDir}\\demo-overlay.zip`, files: selected.length + (selected.includes("blocks") ? blockCount - 1 : 0) }],
        warnings: [],
      } as unknown as T;
    }
    case "cancel_job":
      cancelled.add(String(a.jobId));
      return true as unknown as T;
    case "cancel_all_jobs":
      return 1 as unknown as T;
    case "active_jobs":
      return 0 as unknown as T;
    case "crosshair_load_builtin": {
      const preset = PRESET_DEFS.find(([id]) => id === a.presetId);
      const pixels = patternPixels(preset?.[2] ?? "cross");
      return { pixels: Array.from(pixels), preview: pixelsToUrl(pixels) } as unknown as T;
    }
    case "crosshair_generate": {
      const spec = a.spec as { style: string; length: number; thickness: number; gap: number; outline: boolean; color_hex: string };
      const color = /^#?([0-9a-f]{6})$/i.exec(spec.color_hex)?.[1] ?? "FFFFFF";
      const rgb: [number, number, number] = [
        parseInt(color.slice(0, 2), 16),
        parseInt(color.slice(2, 4), 16),
        parseInt(color.slice(4, 6), 16),
      ];
      const kind = spec.style.toLowerCase();
      const p = patternPixels(kind === "cross" ? "cross" : kind, rgb);
      return { pixels: Array.from(p), preview: pixelsToUrl(p) } as unknown as T;
    }
    case "crosshair_from_canvas": {
      const pixels = new Uint8ClampedArray(a.pixels as number[]);
      return { pixels: Array.from(pixels), preview: pixelsToUrl(pixels) } as unknown as T;
    }
    case "crosshair_import":
      return {
        pixels: Array.from(patternPixels("diamond")),
        preview: pixelsToUrl(patternPixels("diamond")),
      } as unknown as T;
    case "prepare_icon":
      return demoPackIcon() as unknown as T;
    case "discover_clients":
      return [
        { path: "D:\\MCLDownload\\Game\\.minecraft", version: "1.20.1" },
        { path: "D:\\Games\\MCLDownload\\Game\\.minecraft", version: "1.20.1" },
        { path: "D:\\Games\\netease_minecraft_neoforge", version: "1.21.11" },
      ] as unknown as T;
    case "deploy_client":
      return {
        deployed: true,
        summary: "已更新官方汉化映射，并写入 1 个资源包到客户端。",
        updated_files: ["zh_CN.json", "resourcepacks/Custom-Overlay.zip"],
        warnings: [],
      } as unknown as T;
    case "load_settings":
      return loadDemoSettings() as unknown as T;
    case "save_settings":
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(a.settings));
      return undefined as unknown as T;
    case "path_sizes":
      return (a.paths as string[]).map((path) => (path.toLowerCase().includes("azhe") ? 14728700 : 8578545)) as unknown as T;
    case "get_app_info":
      return {
        version: LATEST_CHANGELOG_VERSION || "0.1.0",
        settingsPath: "%AppData%\\ResourcePack-Conversion\\settings.json",
      } as unknown as T;
    case "pick_file":
      return "D:\\ResourcePacks\\BedWars-1.8.9.zip" as unknown as T;
    case "pick_files":
      return ["D:\\ResourcePacks\\BedWars-1.8.9.zip", "D:\\ResourcePacks\\AzheMVP-1.8.9.zip"] as unknown as T;
    case "pick_directory":
      return "D:\\ResourcePacks" as unknown as T;
    case "pick_save_path":
      return `D:\\ResourcePacks\\${String(a.defaultName ?? "output.zip")}` as unknown as T;
    case "save_text_file":
      return `D:\\ResourcePacks\\${String(a.defaultName ?? "report.json")}` as unknown as T;
    case "reveal_path":
    case "open_path":
      return undefined as unknown as T;
    default:
      throw { kind: "failed", message: `演示模式未实现命令 ${cmd}` };
  }
}

const DEMO_BLOCK_DEFS: Array<[string, string, string, string, string, number, number, number, boolean, string?]> = [
  ["minecraft", "diamond_ore", "ore", "矿石与金属", "钻石矿石", 812, 16, 16, false],
  ["minecraft", "deepslate_diamond_ore", "ore", "矿石与金属", "深层钻石矿石", 944, 16, 16, false],
  ["minecraft", "iron_ore", "ore", "矿石与金属", "铁矿石", 790, 16, 16, false],
  ["minecraft", "gold_ore", "ore", "矿石与金属", "金矿石", 806, 16, 16, false],
  ["minecraft", "emerald_ore", "ore", "矿石与金属", "绿宝石矿石", 825, 16, 16, false],
  ["minecraft", "sandstone_top", "stone", "石材与砖", "砂岩 · 顶部", 698, 16, 16, false, "sandstoneTop"],
  ["minecraft", "cut_sandstone", "stone", "石材与砖", "切制砂岩", 712, 16, 16, false, "cutSandstone"],
  ["minecraft", "chiseled_sandstone", "stone", "石材与砖", "雕纹砂岩", 734, 16, 16, false, "chiseledSandstone"],
  ["minecraft", "sandstone", "stone", "石材与砖", "砂岩", 726, 16, 16, false, "sandstoneSide"],
  ["minecraft", "stone_bricks", "stone", "石材与砖", "石砖", 756, 16, 16, false, "stoneBricks"],
  ["minecraft", "obsidian", "stone", "石材与砖", "黑曜石", 842, 16, 16, false, "obsidian"],
  ["minecraft", "oak_planks", "wood", "木质与木板", "橡木木板", 784, 16, 16, false, "oakPlanks"],
  ["minecraft", "birch_planks", "wood", "木质与木板", "白桦木板", 772, 16, 16, false, "birchPlanks"],
  ["minecraft", "oak_log", "wood", "木质与木板", "橡木原木", 864, 16, 16, false],
  ["minecraft", "dirt", "nature", "自然与植物", "泥土", 718, 16, 16, false, "dirt"],
  ["minecraft", "grass_block_top", "nature", "自然与植物", "草方块 · 顶部", 815, 16, 16, false],
  ["minecraft", "oak_leaves", "nature", "自然与植物", "橡树树叶", 936, 16, 16, false],
  ["minecraft", "glass", "glass", "玻璃与透明", "玻璃", 468, 16, 16, false],
  ["minecraft", "packed_ice", "glass", "玻璃与透明", "浮冰", 688, 16, 16, false],
  ["minecraft", "white_wool", "wool", "羊毛与染色", "白色羊毛", 640, 16, 16, false],
  ["minecraft", "red_wool", "wool", "羊毛与染色", "红色羊毛", 652, 16, 16, false],
  ["minecraft", "cyan_wool", "wool", "羊毛与染色", "青色羊毛", 658, 16, 16, false],
  ["minecraft", "redstone_lamp_on", "redstone", "红石与功能", "红石灯 · 开启", 892, 16, 16, false],
  ["minecraft", "tnt_side", "redstone", "红石与功能", "TNT · 侧面", 914, 16, 16, false],
  ["minecraft", "water_still", "liquid", "流体与动态", "水 · 静止", 4120, 16, 512, true],
  ["minecraft", "lava_still", "liquid", "流体与动态", "熔岩 · 静止", 5380, 16, 320, true],
  ["minecraft", "fire_0", "liquid", "流体与动态", "火焰 · 0", 3920, 16, 512, true],
  ["minecraft", "netherrack", "nether_end", "下界与末地", "下界岩", 812, 16, 16, false],
  ["minecraft", "glowstone", "nether_end", "下界与末地", "萤石", 928, 16, 16, false],
  ["minecraft", "end_stone", "nether_end", "下界与末地", "末地石", 796, 16, 16, false],
  ["optifine", "crystal_block", "other", "其他", "crystal block", 1420, 32, 32, false],
];

function demoBlockTextures(): SplitBlockTexture[] {
  return DEMO_BLOCK_DEFS.map(([namespace, id, category, category_label, label, bytes, width, height, animated]) => ({
    path: `assets/${namespace}/textures/block/${id}.png`,
    id,
    namespace,
    category,
    category_label,
    label,
    bytes,
    width,
    height,
    animated,
  }));
}

const demoThumbCache = new Map<string, string>();

const DEMO_PALETTES: Record<string, [string, string, string]> = {
  diamond_ore: ["#7d7d7d", "#636363", "#4be0e8"],
  deepslate_diamond_ore: ["#4d4d55", "#3c3c44", "#4de2ea"],
  iron_ore: ["#7d7d7d", "#626262", "#d8af93"],
  gold_ore: ["#7d7d7d", "#626262", "#f6d147"],
  emerald_ore: ["#7d7d7d", "#626262", "#26e076"],
  oak_log: ["#6b5130", "#4f3a20", "#84673f"],
  grass_block_top: ["#6ca243", "#588c34", "#82b955"],
  oak_leaves: ["#4a7c2b", "#355d1c", "#669e40"],
  glass: ["#c9edf7", "#e8fbff", "rgba(180,225,245,0.22)"],
  packed_ice: ["#8cb4f5", "#a3c6ff", "#6e9ae6"],
  white_wool: ["#e8e8e6", "#d2d2ce", "#f5f5f3"],
  red_wool: ["#a62b24", "#8c201b", "#c13d35"],
  cyan_wool: ["#168789", "#106e70", "#22a1a3"],
  redstone_lamp_on: ["#e6aa54", "#8d5324", "#ffe49e"],
  tnt_side: ["#cf3b2d", "#f0e8dc", "#333333"],
  water_still: ["#2e66d6", "#3d79ed", "#5f98ff"],
  lava_still: ["#d95516", "#f28e1c", "#ffcf4d"],
  fire_0: ["#e8631a", "#ffaa24", "#fff09c"],
  netherrack: ["#6b3030", "#542222", "#854141"],
  glowstone: ["#e0b45c", "#a1752f", "#fff0a8"],
  end_stone: ["#dedcb0", "#c2be8d", "#eeecd0"],
  crystal_block: ["#8c6ff0", "#5b3fc4", "#d1c4ff"],
};

function demoBlockPreview(path: string): string {
  const cached = demoThumbCache.get(path);
  if (cached) return cached;
  const def = DEMO_BLOCK_DEFS.find(([ns, id]) => `assets/${ns}/textures/block/${id}.png` === path);
  if (def?.[9] && def[9] in BLOCK_TEXTURES) {
    const url = BLOCK_TEXTURES[def[9] as keyof typeof BLOCK_TEXTURES];
    demoThumbCache.set(path, url);
    return url;
  }
  const id = def?.[1] ?? "stone";
  const palette = DEMO_PALETTES[id] ?? ["#808080", "#686868", "#9a9a9a"];
  const canvas = document.createElement("canvas");
  canvas.width = 16;
  canvas.height = 16;
  const ctx = canvas.getContext("2d");
  if (!ctx) return "";

  let seed = 0;
  for (let i = 0; i < id.length; i += 1) seed = (seed * 31 + id.charCodeAt(i)) >>> 0;
  const rand = () => {
    seed = (seed * 1664525 + 1013904223) >>> 0;
    return seed / 4294967296;
  };

  if (id === "glass") {
    ctx.fillStyle = palette[2];
    ctx.fillRect(0, 0, 16, 16);
    ctx.strokeStyle = palette[0];
    ctx.strokeRect(0.5, 0.5, 15, 15);
    ctx.fillStyle = palette[1];
    ctx.fillRect(3, 3, 2, 1);
    ctx.fillRect(2, 4, 1, 2);
    ctx.fillRect(11, 11, 2, 1);
    ctx.fillRect(12, 10, 1, 1);
  } else if (id === "tnt_side") {
    ctx.fillStyle = palette[0];
    ctx.fillRect(0, 0, 16, 16);
    ctx.fillStyle = palette[1];
    ctx.fillRect(0, 5, 16, 6);
    ctx.fillStyle = palette[2];
    ctx.fillRect(2, 6, 3, 1);
    ctx.fillRect(3, 7, 1, 3);
    ctx.fillRect(6, 6, 1, 4);
    ctx.fillRect(7, 7, 1, 1);
    ctx.fillRect(8, 8, 1, 1);
    ctx.fillRect(9, 6, 1, 4);
    ctx.fillRect(11, 6, 3, 1);
    ctx.fillRect(12, 7, 1, 3);
  } else {
    for (let y = 0; y < 16; y += 1) {
      for (let x = 0; x < 16; x += 1) {
        const r = rand();
        if (id.includes("leaves") && r < 0.24) continue;
        if (id.includes("ore")) {
          ctx.fillStyle = r < 0.14 ? palette[2] : r < 0.58 ? palette[0] : palette[1];
        } else if (id === "fire_0") {
          const dist = Math.abs(x - 7.5) / 8 + (15 - y) / 18;
          ctx.fillStyle = dist > 1.15 ? "transparent" : y > 11 ? palette[2] : y > 6 ? palette[1] : palette[0];
        } else if (id === "redstone_lamp_on") {
          const border = x === 0 || y === 0 || x === 15 || y === 15 || (x === y || x + y === 15) && x > 1 && x < 14;
          ctx.fillStyle = border ? palette[1] : r > 0.4 ? palette[2] : palette[0];
        } else {
          ctx.fillStyle = r < 0.22 ? palette[2] : r < 0.65 ? palette[0] : palette[1];
        }
        ctx.fillRect(x, y, 1, 1);
      }
    }
  }
  const url = canvas.toDataURL("image/png");
  demoThumbCache.set(path, url);
  return url;
}

export const demoCanvas = { pixelsToUrl, patternPixels };
