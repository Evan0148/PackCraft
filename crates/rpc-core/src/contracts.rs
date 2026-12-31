use serde::{Deserialize, Serialize};
use crate::target_profile::DEFAULT_TARGET_ID;

/// 转换流水线的阶段，用于 CLI / GUI 进度展示。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConversionStage {
    Analyzing,
    Mcmeta,
    ItemModels,
    Shaders,
    Fonts,
    BlockModels,
    Textures,
    Sounds,
    Packing,
    Verifying,
    Done,
}

/// 进度通知。`percent` 为 None 表示该阶段没有可量化的百分比。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversionProgress {
    pub stage: ConversionStage,
    pub message: String,
    pub percent: Option<f64>,
}

/// 自定义天空转换目标运行时。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SkyTargetRuntime {
    #[default]
    Preserve,
    Auto,
    Optifine,
    FabricSkyBoxes,
    Nuit,
    Vanilla,
    Interop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CrosshairStyle {
    #[default]
    Cross,
    Dot,
    Ring,
    Diamond,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GlintCustomOptions {
    pub color_hex: Option<String>,
    #[serde(default)]
    pub rainbow: bool,
    #[serde(default)]
    pub restore_vanilla: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LineCustomOptions {
    pub fishing_color_hex: Option<String>,
    pub outline_color_hex: Option<String>,
    #[serde(default)]
    pub fishing_rainbow: bool,
    #[serde(default)]
    pub outline_rainbow: bool,
    pub fishing_width: Option<f64>,
    pub outline_width: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrosshairGeneratorSpec {
    pub style: CrosshairStyle,
    pub length: i32,
    pub thickness: i32,
    pub gap: i32,
    pub outline: bool,
    pub color_hex: String,
}

impl Default for CrosshairGeneratorSpec {
    fn default() -> Self {
        Self {
            style: CrosshairStyle::Cross,
            length: 4,
            thickness: 1,
            gap: 1,
            outline: true,
            color_hex: "#FFFFFF".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrosshairCustomOptions {
    pub builtin_id: Option<String>,
    pub source_file_path: Option<String>,
    pub generator: Option<CrosshairGeneratorSpec>,
    pub custom_rgba_pixels: Option<Vec<u8>>,
    pub canvas_size: usize,
    #[serde(default)]
    pub rainbow: bool,
    pub attack_indicator: Option<bool>,
}

impl Default for CrosshairCustomOptions {
    fn default() -> Self {
        Self {
            builtin_id: None,
            source_file_path: None,
            generator: None,
            custom_rgba_pixels: None,
            canvas_size: 15,
            rainbow: false,
            attack_indicator: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BuiltinHudOptions {
    #[serde(default)]
    pub sharpness: bool,
    #[serde(default)]
    pub golden_durability: bool,
    #[serde(default)]
    pub bow_enchantments: bool,
    #[serde(default)]
    pub armor_protection: bool,
    #[serde(default)]
    pub highlight_names: bool,
    pub highlight_bg_color_hex: Option<String>,
    #[serde(default)]
    pub clear_tooltips: bool,
    #[serde(default)]
    pub rainbow_outline: bool,
}

impl BuiltinHudOptions {
    pub fn any(&self) -> bool {
        self.sharpness
            || self.golden_durability
            || self.bow_enchantments
            || self.armor_protection
            || self.highlight_names
            || self.clear_tooltips
            || self.rainbow_outline
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomItemRule {
    pub item_id: String,
    pub hand_scale: Option<f64>,
    pub gui_scale: Option<f64>,
    pub outline_color_hex: Option<String>,
    #[serde(default)]
    pub rainbow_outline: bool,
    pub custom_display_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LightningScheme {
    #[default]
    Starfield,
    Aurora,
    Void,
    PureBeam,
    GalaxyVortex,
    CrystalPrism,
    PixelStorm,
    PlasmaArc,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LightningCustomOptions {
    pub scheme: LightningScheme,
    pub preset_id: Option<String>,
    pub brightness: f64,
    pub base_brightness: f64,
    pub star_sparsity: f64,
    pub star_scale: f64,
    pub base_color_hex: String,
    pub star_color_hex: String,
    pub brighten_day_stars: bool,
    pub breathing_enabled: bool,
    pub breathing_speed: f64,
    pub breathing_amplitude: f64,
    pub translucent: bool,
    pub base_opacity: f64,
    pub overall_intensity: f64,
    pub parallax_enabled: bool,
    pub parallax_strength: f64,
    pub pitch_damping: f64,
    pub layers: u32,
    pub time_scale: f64,
    pub edge_glow: f64,
    pub twinkle_strength: f64,
    pub fog_influence: f64,
}

impl Default for LightningCustomOptions {
    fn default() -> Self {
        Self {
            scheme: LightningScheme::Starfield,
            preset_id: Some("avaritia".to_string()),
            brightness: 1.0,
            base_brightness: 0.6,
            star_sparsity: 240.0,
            star_scale: 1.0,
            base_color_hex: "#1E7E91".to_string(),
            star_color_hex: "#EEFFFF".to_string(),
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
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayPackOptions {
    pub output_path: String,
    pub target: String,
    pub description: Option<String>,
    pub icon_path: Option<String>,
    pub fix_model_integrity: bool,
    pub auto_netherite: bool,
    pub auto_netherite_sword: bool,
    pub sky_runtime: SkyTargetRuntime,
    pub glint: Option<GlintCustomOptions>,
    pub lines: Option<LineCustomOptions>,
    pub crosshair: Option<CrosshairCustomOptions>,
    pub builtin_hud: Option<BuiltinHudOptions>,
    pub custom_items: Option<Vec<CustomItemRule>>,
    #[serde(default)]
    pub lightning: Option<LightningCustomOptions>,
    pub enable_via_items: bool,
    pub enable_via_sounds: bool,
    pub dry_run: bool,
}

impl Default for OverlayPackOptions {
    fn default() -> Self {
        Self {
            output_path: String::new(),
            target: DEFAULT_TARGET_ID.to_string(),
            description: None,
            icon_path: None,
            fix_model_integrity: false,
            auto_netherite: false,
            auto_netherite_sword: false,
            sky_runtime: SkyTargetRuntime::Preserve,
            glint: None,
            lines: None,
            crosshair: None,
            builtin_hud: None,
            custom_items: None,
            lightning: None,
            enable_via_items: false,
            enable_via_sounds: false,
            dry_run: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientAudioDeployResult {
    pub deployed: bool,
    pub summary: String,
    pub updated_files: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConvertOptions {
    pub input_path: String,
    pub output_path: Option<String>,
    pub target: String,
    pub prefix: Option<String>,
    pub report_path: Option<String>,
    pub dry_run: bool,
    pub keep_optifine_cit: bool,
    pub verbose: bool,
    pub fix_model_integrity: bool,
    pub auto_netherite: bool,
    pub auto_netherite_sword: bool,
    pub sky_runtime: SkyTargetRuntime,
    pub glint: Option<GlintCustomOptions>,
    pub lines: Option<LineCustomOptions>,
    pub crosshair: Option<CrosshairCustomOptions>,
    pub builtin_hud: Option<BuiltinHudOptions>,
    pub custom_items: Option<Vec<CustomItemRule>>,
    pub enable_via_items: bool,
    pub enable_via_sounds: bool,
    pub deploy_client_audio: bool,
    pub client_directory: Option<String>,
    pub record_backups: bool,
    pub description: Option<String>,
    pub icon_path: Option<String>,
    #[serde(default)]
    pub font_size: Option<u32>,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            input_path: String::new(),
            output_path: None,
            target: DEFAULT_TARGET_ID.to_string(),
            prefix: None,
            report_path: None,
            dry_run: false,
            keep_optifine_cit: false,
            verbose: false,
            fix_model_integrity: false,
            auto_netherite: false,
            auto_netherite_sword: false,
            sky_runtime: SkyTargetRuntime::Preserve,
            glint: None,
            lines: None,
            crosshair: None,
            builtin_hud: None,
            custom_items: None,
            enable_via_items: false,
            enable_via_sounds: false,
            deploy_client_audio: false,
            client_directory: None,
            record_backups: false,
            description: None,
            icon_path: None,
            font_size: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversionResult {
    pub output_path: String,
    pub dry_run: bool,
    pub report: ConversionReport,
    pub verification: VerificationReport,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PackAnalysis {
    pub input_path: String,
    pub pack_root_found: bool,
    pub mcmeta_present: bool,
    pub source_pack_format: Option<i32>,
    pub has_optifine_cit: bool,
    pub cit_rule_count: usize,
    pub cit_affected_items: Vec<String>,
    pub has_model_overrides: bool,
    pub override_affected_items: Vec<String>,
    pub has_core_shaders: bool,
    pub shader_files: Vec<String>,
    pub has_font_override: bool,
    pub has_format_version_fields: bool,
    pub has_legacy_grass_refs: bool,
    pub total_file_count: usize,
    pub warnings: Vec<String>,
    pub sound_file_count: usize,
    pub sound_warnings: Vec<String>,
    pub disguised_jpeg_count: usize,
    pub non_square_panorama_count: usize,
    pub legacy_gui_detected: bool,
    pub legacy_environment_split_needed: bool,
    pub legacy_entity_or_block_texture_count: usize,
    pub optifine_ctm_count: usize,
    pub is_rar_input: bool,
    pub has_min_format_only: bool,
    pub native_item_definition_count: usize,
    pub custom_sky_layer_count: usize,
    pub custom_sky_summary: Option<String>,
}

impl PackAnalysis {
    /// 探测到的时代特征摘要（供 analyze 命令与 GUI 展示）。
    pub fn describe(&self) -> String {
        let mut traits = Vec::new();
        if self.is_rar_input {
            traits.push("RAR 压缩包输入".to_string());
        }
        traits.push(if self.mcmeta_present {
            let fmt = self
                .source_pack_format
                .map(|f| f.to_string())
                .unwrap_or_else(|| "?".to_string());
            format!("pack.mcmeta 存在 (pack_format={fmt})")
        } else {
            "pack.mcmeta 缺失".to_string()
        });
        if self.has_min_format_only {
            traits.push("仅声明新版 min_format".to_string());
        }
        if self.native_item_definition_count > 0 {
            traits.push(format!(
                "1.21.4+ 原生 items 定义 {} 个",
                self.native_item_definition_count
            ));
        }
        if self.has_optifine_cit {
            traits.push(format!(
                "OptiFine CIT {} 条 → {} 个物品",
                self.cit_rule_count,
                self.cit_affected_items.len()
            ));
        }
        if self.has_model_overrides {
            traits.push(format!(
                "原版 overrides → {} 个物品",
                self.override_affected_items.len()
            ));
        }
        if self.has_core_shaders {
            traits.push(format!(
                "core shader 覆写 {} 个文件",
                self.shader_files.len()
            ));
        }
        if self.has_font_override {
            traits.push("自定义 font/default.json".to_string());
        }
        if self.has_format_version_fields {
            traits.push("含 Bedrock 遗留 format_version".to_string());
        }
        if self.has_legacy_grass_refs {
            traits.push("含 grass → short_grass 重命名需求".to_string());
        }
        if self.disguised_jpeg_count > 0 {
            traits.push(format!("伪装成 PNG 的 JPEG {} 个", self.disguised_jpeg_count));
        }
        if self.non_square_panorama_count > 0 {
            traits.push(format!(
                "非正方形主菜单全景图 {} 张",
                self.non_square_panorama_count
            ));
        }
        if self.legacy_gui_detected {
            traits.push("含旧版 GUI 图集/容器（可拆分 sprites 与升级布局）".to_string());
        }
        if self.legacy_environment_split_needed {
            traits.push("含旧版日/月天体贴图（需拆分至 celestial/）".to_string());
        }
        if self.legacy_entity_or_block_texture_count > 0 {
            traits.push(format!(
                "旧版实体/装备/绘画/方块贴图 {} 项",
                self.legacy_entity_or_block_texture_count
            ));
        }
        if self.optifine_ctm_count > 0 {
            traits.push(format!(
                "OptiFine CTM/随机生物/天空 {} 项",
                self.optifine_ctm_count
            ));
        }
        if self.custom_sky_layer_count > 0 {
            traits.push(
                self.custom_sky_summary
                    .clone()
                    .unwrap_or_else(|| format!("自定义天空层 {} 层", self.custom_sky_layer_count)),
            );
        }
        if self.sound_file_count > 0 {
            traits.push(format!("音效 {} 个 .ogg", self.sound_file_count));
        }
        if !self.sound_warnings.is_empty() {
            traits.push(format!("音效诊断警告 {} 条", self.sound_warnings.len()));
        }

        if traits.is_empty() {
            "未探测到需要迁移的内容（可能已是新版包）".to_string()
        } else {
            traits.join("；")
        }
    }
}

/// 转换报告（report.json）。字段命名与知识库 §10 对齐（snake_case）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConversionReport {
    pub source_pack_format: Option<i32>,
    pub target: String,
    pub items_migrated: Vec<ItemMigrationRecord>,
    pub shaders_migrated: Vec<String>,
    pub shaders_dropped: Vec<String>,
    pub dropped_features: Vec<DroppedFeature>,
    pub warnings: Vec<String>,
    pub json_valid: bool,
    pub output_file_count: usize,
    pub deleted_file_count: usize,
    pub textures_migrated: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemMigrationRecord {
    pub item: String,
    pub source: String,
    pub rules: usize,
    pub condition: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DroppedFeature {
    pub feature: String,
    pub item: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckStatus {
    Pass,
    Fail,
    Warning,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyCheck {
    pub id: String,
    pub name: String,
    pub status: CheckStatus,
    pub details: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VerificationReport {
    pub passed: bool,
    pub checks: Vec<VerifyCheck>,
}

impl VerificationReport {
    pub fn new() -> Self {
        Self {
            passed: true,
            checks: Vec::new(),
        }
    }

    pub fn add<I, S>(&mut self, id: impl Into<String>, name: impl Into<String>, status: CheckStatus, details: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        if status == CheckStatus::Fail {
            self.passed = false;
        }
        self.checks.push(VerifyCheck {
            id: id.into(),
            name: name.into(),
            status,
            details: details.into_iter().map(Into::into).collect(),
        });
    }

    pub fn add_pass(&mut self, id: impl Into<String>, name: impl Into<String>) {
        self.add(id, name, CheckStatus::Pass, std::iter::empty::<String>());
    }

    pub fn add_one(&mut self, id: impl Into<String>, name: impl Into<String>, status: CheckStatus, detail: impl Into<String>) {
        self.add(id, name, status, std::iter::once(detail));
    }

    pub fn is_passed(&self) -> bool {
        self.checks.iter().all(|c| c.status != CheckStatus::Fail)
    }

    pub fn recompute_passed(&mut self) {
        self.passed = self.is_passed();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitGroup {
    Crosshair,
    Sky,
    Glint,
    Lines,
    Hud,
    Font,
    Cit,
    Sound,
    Blocks,
}

impl SplitGroup {
    pub const ALL: [SplitGroup; 9] = [
        SplitGroup::Crosshair,
        SplitGroup::Sky,
        SplitGroup::Glint,
        SplitGroup::Lines,
        SplitGroup::Hud,
        SplitGroup::Font,
        SplitGroup::Cit,
        SplitGroup::Sound,
        SplitGroup::Blocks,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SplitGroup::Crosshair => "准星",
            SplitGroup::Sky => "天空",
            SplitGroup::Glint => "附魔流光",
            SplitGroup::Lines => "鱼竿线 / 选框",
            SplitGroup::Hud => "PVP HUD",
            SplitGroup::Font => "字体",
            SplitGroup::Cit => "CIT / 物品",
            SplitGroup::Sound => "音效",
            SplitGroup::Blocks => "方块类",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            SplitGroup::Crosshair => "crosshair",
            SplitGroup::Sky => "sky",
            SplitGroup::Glint => "glint",
            SplitGroup::Lines => "lines",
            SplitGroup::Hud => "hud",
            SplitGroup::Font => "font",
            SplitGroup::Cit => "cit",
            SplitGroup::Sound => "sound",
            SplitGroup::Blocks => "blocks",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitOptions {
    pub input_path: String,
    pub output_dir: String,
    pub target: String,
    #[serde(default)]
    pub groups: Vec<SplitGroup>,
    #[serde(default)]
    pub separate: bool,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub icon_path: Option<String>,
    #[serde(default)]
    pub selected_blocks: Option<Vec<String>>,
}

impl Default for SplitOptions {
    fn default() -> Self {
        Self {
            input_path: String::new(),
            output_dir: String::new(),
            target: DEFAULT_TARGET_ID.to_string(),
            groups: Vec::new(),
            separate: true,
            description: None,
            icon_path: None,
            selected_blocks: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitBlockTexture {
    pub path: String,
    pub id: String,
    pub namespace: String,
    pub category: String,
    pub category_label: String,
    pub label: String,
    pub bytes: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub animated: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitGroupInfo {
    pub group: SplitGroup,
    pub label: String,
    pub files: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitAnalysis {
    pub input_path: String,
    pub source_pack_format: Option<i32>,
    pub groups: Vec<SplitGroupInfo>,
    #[serde(default)]
    pub blocks: Vec<SplitBlockTexture>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitOutput {
    pub group: Option<SplitGroup>,
    pub path: String,
    pub files: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitResult {
    pub outputs: Vec<SplitOutput>,
    pub warnings: Vec<String>,
}
