export type ConversionStage =
  | "Analyzing"
  | "Mcmeta"
  | "ItemModels"
  | "Shaders"
  | "Fonts"
  | "BlockModels"
  | "Textures"
  | "Sounds"
  | "Packing"
  | "Verifying"
  | "Done";

export type SkyTargetRuntime =
  | "Preserve"
  | "Auto"
  | "Optifine"
  | "FabricSkyBoxes"
  | "Nuit"
  | "Vanilla"
  | "Interop";

export type CrosshairStyle = "Cross" | "Dot" | "Ring" | "Diamond";

export interface TargetInfo {
  version: string;
  packFormat: number;
  versions: string[];
  useItemDefinitions: boolean;
  newShaderSystem: boolean;
}

export interface PackAnalysis {
  input_path: string;
  pack_root_found: boolean;
  mcmeta_present: boolean;
  source_pack_format: number | null;
  has_optifine_cit: boolean;
  cit_rule_count: number;
  cit_affected_items: string[];
  has_model_overrides: boolean;
  override_affected_items: string[];
  has_core_shaders: boolean;
  shader_files: string[];
  has_font_override: boolean;
  has_format_version_fields: boolean;
  has_legacy_grass_refs: boolean;
  total_file_count: number;
  warnings: string[];
  sound_file_count: number;
  sound_warnings: string[];
  disguised_jpeg_count: number;
  non_square_panorama_count: number;
  legacy_gui_detected: boolean;
  legacy_environment_split_needed: boolean;
  legacy_entity_or_block_texture_count: number;
  optifine_ctm_count: number;
  is_rar_input: boolean;
  has_min_format_only: boolean;
  native_item_definition_count: number;
  custom_sky_layer_count: number;
  custom_sky_summary: string | null;
}

export interface AnalyzeResponse {
  analysis: PackAnalysis;
  packIcon: string | null;
  skyPreview: string | null;
  skyCaption: string | null;
}

export interface ItemMigrationRecord {
  item: string;
  source: string;
  rules: number;
  condition: string;
}

export interface DroppedFeature {
  feature: string;
  item: string | null;
  reason: string;
}

export interface ConversionReport {
  source_pack_format: number | null;
  target: string;
  items_migrated: ItemMigrationRecord[];
  shaders_migrated: string[];
  shaders_dropped: string[];
  dropped_features: DroppedFeature[];
  warnings: string[];
  json_valid: boolean;
  output_file_count: number;
  deleted_file_count: number;
  textures_migrated: number;
}

export type CheckStatus = "Pass" | "Fail" | "Warning";

export interface VerifyCheck {
  id: string;
  name: string;
  status: CheckStatus;
  details: string[];
}

export interface VerificationReport {
  passed: boolean;
  checks: VerifyCheck[];
}

export interface ConversionResult {
  output_path: string;
  dry_run: boolean;
  report: ConversionReport;
  verification: VerificationReport;
}

export interface GlintCustomOptions {
  color_hex: string | null;
  rainbow: boolean;
  restore_vanilla: boolean;
}

export interface LineCustomOptions {
  fishing_color_hex: string | null;
  outline_color_hex: string | null;
  fishing_rainbow: boolean;
  outline_rainbow: boolean;
  fishing_width: number | null;
  outline_width: number | null;
}

export interface CrosshairGeneratorSpec {
  style: CrosshairStyle;
  length: number;
  thickness: number;
  gap: number;
  outline: boolean;
  color_hex: string;
}

export interface CrosshairCustomOptions {
  builtin_id: string | null;
  source_file_path: string | null;
  generator: CrosshairGeneratorSpec | null;
  custom_rgba_pixels: number[] | null;
  canvas_size: number;
  rainbow: boolean;
  attack_indicator: boolean | null;
}

export interface BuiltinHudOptions {
  sharpness: boolean;
  golden_durability: boolean;
  bow_enchantments: boolean;
  armor_protection: boolean;
  highlight_names: boolean;
  highlight_bg_color_hex: string | null;
  clear_tooltips: boolean;
  rainbow_outline: boolean;
}

export interface CustomItemRule {
  item_id: string;
  hand_scale: number | null;
  gui_scale: number | null;
  outline_color_hex: string | null;
  rainbow_outline: boolean;
  custom_display_name: string | null;
}

export interface ConvertOptions {
  input_path: string;
  output_path: string | null;
  target: string;
  prefix: string | null;
  report_path: string | null;
  dry_run: boolean;
  keep_optifine_cit: boolean;
  verbose: boolean;
  fix_model_integrity: boolean;
  auto_netherite: boolean;
  auto_netherite_sword: boolean;
  sky_runtime: SkyTargetRuntime;
  glint: GlintCustomOptions | null;
  lines: LineCustomOptions | null;
  crosshair: CrosshairCustomOptions | null;
  builtin_hud: BuiltinHudOptions | null;
  custom_items: CustomItemRule[] | null;
  enable_via_items: boolean;
  enable_via_sounds: boolean;
  deploy_client_audio: boolean;
  client_directory: string | null;
  record_backups: boolean;
  description: string | null;
  icon_path: string | null;
  font_size?: number | null;
}

export type LightningScheme =
  | "Starfield"
  | "Aurora"
  | "Void"
  | "PureBeam"
  | "GalaxyVortex"
  | "CrystalPrism"
  | "PixelStorm"
  | "PlasmaArc";

export interface LightningCustomOptions {
  scheme: LightningScheme;
  preset_id: string | null;
  brightness: number;
  base_brightness: number;
  star_sparsity: number;
  star_scale: number;
  base_color_hex: string;
  star_color_hex: string;
  brighten_day_stars: boolean;
  breathing_enabled: boolean;
  breathing_speed: number;
  breathing_amplitude: number;
  translucent: boolean;
  base_opacity: number;
  overall_intensity: number;
  parallax_enabled: boolean;
  parallax_strength: number;
  pitch_damping: number;
  layers: number;
  time_scale: number;
  edge_glow: number;
  twinkle_strength: number;
  fog_influence: number;
}

export interface OverlayPackOptions {
  output_path: string;
  target: string;
  description: string | null;
  icon_path: string | null;
  fix_model_integrity: boolean;
  auto_netherite: boolean;
  auto_netherite_sword: boolean;
  sky_runtime: SkyTargetRuntime;
  glint: GlintCustomOptions | null;
  lines: LineCustomOptions | null;
  crosshair: CrosshairCustomOptions | null;
  builtin_hud: BuiltinHudOptions | null;
  custom_items: CustomItemRule[] | null;
  lightning: LightningCustomOptions | null;
  enable_via_items: boolean;
  enable_via_sounds: boolean;
  dry_run: boolean;
}

export interface Settings {
  defaultOutputDirectory: string;
  target: string;
  keepOptifineCit: boolean;
  logLevel: string;
  theme: "" | "Light" | "Dark";
  lastPrefix: string;
  lastSeenVersion: string;
  oobeCompleted?: boolean;
}

export interface AppInfo {
  version: string;
  settingsPath: string;
}

export interface PresetInfo {
  id: string;
  name: string;
  preview: string;
}

export interface CanvasResponse {
  pixels: number[];
  preview: string;
}

export interface CatalogItem {
  id: string;
  english: string;
  chinese: string;
  translation: string;
  model: string;
}

export interface PreviewItemTexture {
  texture: string;
  sideTexture: string | null;
  isBlock: boolean;
  isHandheld: boolean;
}

export interface ClientCandidate {
  path: string;
  version: string;
}

export interface ClientAudioDeployResult {
  deployed: boolean;
  summary: string;
  updated_files: string[];
  warnings: string[];
}

export interface JobProgressEvent {
  jobId: string;
  stage: ConversionStage;
  message: string;
  percent: number | null;
}

export interface JobFailure {
  kind: "cancelled" | "invalid" | "failed";
  message: string;
}

export const STAGE_LABEL: Record<ConversionStage, string> = {
  Analyzing: "分析输入包",
  Mcmeta: "重写 pack.mcmeta",
  ItemModels: "迁移物品模型",
  Shaders: "迁移着色器",
  Fonts: "迁移字体",
  BlockModels: "迁移方块模型",
  Textures: "迁移贴图与图集",
  Sounds: "诊断音效",
  Packing: "确定性打包",
  Verifying: "校验输出",
  Done: "完成",
};

export const STAGE_ORDER: ConversionStage[] = [
  "Analyzing",
  "Mcmeta",
  "ItemModels",
  "Shaders",
  "Fonts",
  "BlockModels",
  "Textures",
  "Sounds",
  "Packing",
  "Verifying",
  "Done",
];

export const SKY_MODE_LABEL: Record<SkyTargetRuntime, string> = {
  Preserve: "保持原样",
  Auto: "自动适配 (OptiFine / FSB / Nuit)",
  Optifine: "OptiFine / MCPatcher",
  FabricSkyBoxes: "FabricSkyBoxes",
  Nuit: "Nuit (26.1+)",
  Vanilla: "原版天空",
  Interop: "互操作模式",
};

export const CROSSHAIR_STYLE_LABEL: Record<CrosshairStyle, string> = {
  Cross: "十字",
  Dot: "圆点",
  Ring: "圆环",
  Diamond: "菱形",
};

export function defaultSettings(): Settings {
  return {
    defaultOutputDirectory: "",
    target: "1.21.10",
    keepOptifineCit: false,
    logLevel: "Info",
    theme: "Dark",
    lastPrefix: "",
    lastSeenVersion: "",
    oobeCompleted: false,
  };
}


export type SplitGroup = "crosshair" | "sky" | "glint" | "lines" | "hud" | "font" | "cit" | "sound" | "blocks";

export interface SplitBlockTexture {
  path: string;
  id: string;
  namespace: string;
  category: string;
  category_label: string;
  label: string;
  bytes: number;
  width: number | null;
  height: number | null;
  animated: boolean;
}

export interface SplitGroupInfo {
  group: SplitGroup;
  label: string;
  files: number;
  bytes: number;
}

export interface SplitAnalysis {
  input_path: string;
  source_pack_format: number | null;
  groups: SplitGroupInfo[];
  blocks: SplitBlockTexture[];
  warnings: string[];
}

export interface SplitOptions {
  input_path: string;
  output_dir: string;
  target: string;
  groups: SplitGroup[];
  separate: boolean;
  description: string | null;
  icon_path: string | null;
  selected_blocks: string[] | null;
}

export interface SplitOutput {
  group: SplitGroup | null;
  path: string;
  files: number;
}

export interface SplitResult {
  outputs: SplitOutput[];
  warnings: string[];
}
