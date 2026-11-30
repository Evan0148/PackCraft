import type { AnalyzeResponse, SkyTargetRuntime, TargetInfo } from "../../lib/types";

export interface PlanOptions {
  target: string;
  targetInfo: TargetInfo | undefined;
  keepCit: boolean;
  dryRun: boolean;
  skyMode: SkyTargetRuntime;
  fixIntegrity: boolean;
  netherite: boolean;
  netheriteSword: boolean;
  viaItems: boolean;
  viaSounds: boolean;
  fontSize: number | "";
}

export function describePlan(analysis: AnalyzeResponse | null, options: PlanOptions): string[] {
  if (!analysis) {
    return [
      "选择并分析资源包后，这里会按包体内容列出实际会执行的操作。",
      "输出条目排序固定、时间戳固定，可复现",
      "降级项写入报告，绝不静默丢弃",
    ];
  }

  const pack = analysis.analysis;
  const lines: string[] = [];
  const sourceFormat = pack.source_pack_format ?? "未知";
  const targetFormat = options.targetInfo?.packFormat;

  lines.push(
    `重写 pack.mcmeta：format ${sourceFormat} → ${targetFormat ?? "?"}（目标 ${options.target}，min/max_format）`,
  );

  if (!pack.pack_root_found) {
    lines.push("未找到资源包根目录，请确认选择的是 pack.mcmeta 所在层级");
  }

  if (pack.has_optifine_cit) {
    const itemCount = pack.cit_affected_items.length;
    const scope = itemCount > 0 ? `，涉及 ${itemCount} 个物品` : "";
    lines.push(
      options.keepCit
        ? `保留 optifine/cit：${pack.cit_rule_count} 条规则${scope}`
        : `将 ${pack.cit_rule_count} 条 CIT 规则转为 items 条件树${scope}`,
    );
  }

  if (pack.has_model_overrides) {
    const itemCount = pack.override_affected_items.length;
    lines.push(`迁移 ${itemCount > 0 ? `${itemCount} 个物品的` : "已有"} overrides 分支到 items 定义`);
  }

  if (pack.has_core_shaders) {
    lines.push(`升级 ${pack.shader_files.length} 个 core shader，无法等价时写入降级报告`);
  }

  if (pack.has_font_override) {
    lines.push(
      options.fontSize === ""
        ? "迁移字体 provider，保留原字号"
        : `迁移字体 provider，并覆盖字号为 ${options.fontSize}px`,
    );
  } else if (options.fontSize !== "") {
    lines.push(`覆盖自定义字体字号为 ${options.fontSize}px`);
  }

  const textureParts: string[] = [];
  if (pack.disguised_jpeg_count > 0) textureParts.push(`${pack.disguised_jpeg_count} 张伪装 JPEG 重编码`);
  if (pack.non_square_panorama_count > 0) textureParts.push(`${pack.non_square_panorama_count} 张非正方形全景正方形化`);
  if (pack.legacy_entity_or_block_texture_count > 0) {
    textureParts.push(`${pack.legacy_entity_or_block_texture_count} 张旧版实体/方块贴图按代升级`);
  }
  if (pack.legacy_gui_detected) textureParts.push("GUI 精灵拆分");
  if (pack.optifine_ctm_count > 0) textureParts.push(`${pack.optifine_ctm_count} 个 CTM 规则升级`);
  if (textureParts.length > 0) lines.push(`贴图处理：${textureParts.join("、")}`);

  if (pack.sound_file_count > 0) {
    const warnings = pack.sound_warnings.length;
    lines.push(`保留 ${pack.sound_file_count} 个音效文件${warnings > 0 ? `，${warnings} 条可播放性警告` : ""}`);
  }

  if (pack.custom_sky_layer_count > 0) {
    lines.push(`迁移 ${pack.custom_sky_layer_count} 层自定义天空（运行时：${options.skyMode}）`);
  }

  if (options.netherite || options.netheriteSword) {
    lines.push(`从钻石装备调色合成下界合金外观${options.netheriteSword ? "（含下界合金剑）" : ""}`);
  }
  if (options.viaItems) lines.push("补齐 ViaItems 高版物品模型");
  if (options.viaSounds) lines.push("补齐 ViaSounds 高版音效");
  if (options.fixIntegrity) lines.push("清理模型指纹、修复断链与图集补全");

  if (options.dryRun) lines.push("Dry-run：只分析并校验，不写入任何文件");

  lines.push("输出条目排序固定、时间戳固定，可复现");
  lines.push("降级项写入报告，绝不静默丢弃");

  return lines;
}
