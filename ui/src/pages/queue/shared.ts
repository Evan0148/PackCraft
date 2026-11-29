import type { BadgeTone } from "../../components/ui";
import type { ConvertOptions, SkyTargetRuntime } from "../../lib/types";
import type { QueueState } from "../../store/queue";

/** Shared grid template so the header and every row stay pixel-aligned. */
export const QUEUE_GRID =
  "grid grid-cols-[minmax(0,1fr)_88px_84px_104px_72px_minmax(0,1.1fr)_36px] items-center gap-3";

export const STATUS_META: Record<QueueState, { label: string; tone: BadgeTone; pulse: boolean }> = {
  waiting: { label: "等待", tone: "neutral", pulse: false },
  analyzing: { label: "分析中", tone: "info", pulse: true },
  converting: { label: "转换中", tone: "accent", pulse: true },
  success: { label: "成功", tone: "success", pulse: false },
  failed: { label: "失败", tone: "danger", pulse: false },
  cancelled: { label: "已取消", tone: "warn", pulse: false },
};

export interface OverridableFields {
  target: string | null;
  prefix: string | null;
  outputPath: string | null;
  keepCit: boolean | null;
}

export function hasOverrides(item: OverridableFields): boolean {
  return (
    item.target !== null ||
    item.prefix !== null ||
    (item.outputPath !== null && item.outputPath.trim() !== "") ||
    item.keepCit !== null
  );
}

export interface QueueAdvancedOptions {
  skyRuntime: SkyTargetRuntime;
  fixIntegrity: boolean;
  netherite: boolean;
  netheriteSword: boolean;
  viaItems: boolean;
  viaSounds: boolean;
  backups: boolean;
}

export const DEFAULT_QUEUE_ADVANCED: QueueAdvancedOptions = {
  skyRuntime: "Preserve",
  fixIntegrity: false,
  netherite: false,
  netheriteSword: false,
  viaItems: false,
  viaSounds: false,
  backups: false,
};

export interface ResolvedConversion {
  filePath: string;
  outputPath: string;
  target: string;
  prefix: string | null;
  keepCit: boolean;
  advanced: QueueAdvancedOptions;
}

/** Build the snake_case ConvertOptions payload with the batch tool's options. */
export function buildConvertOptions(input: ResolvedConversion): ConvertOptions {
  const advanced = input.advanced;
  return {
    input_path: input.filePath,
    output_path: input.outputPath,
    target: input.target,
    prefix: input.prefix,
    report_path: null,
    dry_run: false,
    keep_optifine_cit: input.keepCit,
    verbose: false,
    fix_model_integrity: advanced.fixIntegrity,
    auto_netherite: advanced.netherite || advanced.netheriteSword,
    auto_netherite_sword: advanced.netheriteSword,
    sky_runtime: advanced.skyRuntime,
    glint: null,
    lines: null,
    crosshair: null,
    builtin_hud: null,
    custom_items: null,
    enable_via_items: advanced.viaItems,
    enable_via_sounds: advanced.viaSounds,
    deploy_client_audio: false,
    client_directory: null,
    record_backups: advanced.backups,
    description: null,
    icon_path: null,
    font_size: null,
  };
}
