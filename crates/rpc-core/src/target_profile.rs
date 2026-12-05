use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use crate::error::{RpcError, RpcResult};

pub const DEFAULT_TARGET_ID: &str = "1.21.10";
pub const TRIM_PALETTE_OLD_PREFIX: &str = "textures/trims/color_palettes/";
pub const TRIM_PALETTE_NEW_PREFIX: &str = "textures/palettes/trim/";

#[derive(Debug, Clone)]
pub struct TargetProfile {
    pub id: String,
    pub aliases: Vec<String>,
    pub pack_format: i32,
    pub format_minor: i32,
    pub use_item_definitions: bool,
    pub remove_shader_program_json: bool,
    pub new_shader_system: bool,
    pub use_font_reference: bool,
    pub rename_grass_to_short_grass: bool,
    pub shader_baseline: String,
    pub moves_trim_palettes: bool,
    pub min_format: [i32; 2],
    pub shader_renames: HashMap<String, String>,
    pub removed_shaders: HashSet<String>,
}

impl TargetProfile {
    pub fn use_min_max_format(&self) -> bool {
        self.new_shader_system
    }

    pub fn max_format(&self) -> i32 {
        self.pack_format
    }

    /// 1.12–26.1：pre-1.12 方块床贴图应合并为 entity/bed/*.png。
    pub fn upgrade_bed_to_entity(&self) -> bool {
        (3..88).contains(&self.pack_format)
    }

    /// 1.13+：扁平化前旧贴图/实体路径与 CTM metadata 迁移。
    pub fn upgrade_pre_flattening_ids(&self) -> bool {
        self.pack_format >= 4
    }

    /// 1.14+：villager.png 扩宽至 276x166（512x256 画布）。
    pub fn upgrade_villager_gui(&self) -> bool {
        self.pack_format >= 4
    }

    /// 1.15+：箱子拆分为 *_left/_right 且调整垂直翻转/面映射。
    pub fn split_chest_format(&self) -> bool {
        self.pack_format >= 5
    }

    /// 1.19+：画作图集拆分为 painting/*.png。
    pub fn split_paintings(&self) -> bool {
        self.pack_format >= 9
    }

    /// 1.19.3+：玩家皮肤迁移到 entity/player/wide/。
    pub fn use_player_wide_path(&self) -> bool {
        self.pack_format >= 12
    }

    /// 1.19.4+：主菜单标题 logo 从两行折叠升级为单行 1024x256 横幅。
    pub fn upgrade_title_banner(&self) -> bool {
        self.pack_format >= 13
    }

    /// 1.20+：锻造台升级为 3 输入槽位布局。
    pub fn upgrade_smithing_to_3_slot(&self) -> bool {
        self.pack_format >= 15
    }

    /// 1.20.2+：icons/widgets/容器组件拆分为 gui/sprites/*。
    pub fn split_gui_sprites(&self) -> bool {
        self.pack_format >= 18
    }

    /// 1.20.5+：map_icons.png 拆分为 map/decorations/*.png。
    pub fn split_map_decorations(&self) -> bool {
        self.pack_format >= 32
    }

    /// 1.20.5+：options_background.png 迁移为 menu_background/menu_list_background.png。
    pub fn menu_background_rename(&self) -> bool {
        self.pack_format >= 32
    }

    /// 1.21.2+：models/armor/*_layer_{1,2} 迁移至 entity/equipment/humanoid*。
    pub fn moves_equipment_armor(&self) -> bool {
        self.pack_format >= 42
    }

    /// 1.21.5+：主菜单全景图 CubeMapTexture 强制校验正方形尺寸。
    pub fn requires_square_panorama(&self) -> bool {
        self.pack_format >= 55
    }

    /// 1.21.5+：猪/鸡/羊变体与猪鞍装备路径重命名，spawn_egg 旧贴图移除。
    pub fn uses_modern_animal_variants(&self) -> bool {
        self.pack_format >= 55
    }

    /// 1.21.6+：inventory.png 底部状态效果图标迁入 gui/sprites/mob_effect/*.png。
    pub fn moves_mob_effects_to_sprites(&self) -> bool {
        self.pack_format >= 63
    }

    /// 1.21.11+：太阳/月相迁入 environment/celestial/* 图集。
    pub fn split_celestials(&self) -> bool {
        self.pack_format >= 75
    }
}

struct GenerationDef {
    aliases: &'static [&'static str],
    format: i32,
    minor: i32,
    item_defs: bool,
    remove_shader_json: bool,
    new_shaders: bool,
    font_ref: bool,
    grass_rename: bool,
    baseline: &'static str,
    palettes_rename: bool,
}

const GENERATIONS: &[GenerationDef] = &[
    GenerationDef { aliases: &["1.6.1", "1.6.2", "1.7.2", "1.7.3", "1.7.4", "1.7.5", "1.7.6", "1.7.7", "1.7.8", "1.7.9", "1.7.10", "1.8", "1.8.1", "1.8.2", "1.8.3", "1.8.4", "1.8.5", "1.8.6", "1.8.7", "1.8.8", "1.8.9"], format: 1, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: false, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.9", "1.9.1", "1.9.2", "1.9.3", "1.9.4", "1.10", "1.10.1", "1.10.2"], format: 2, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: false, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.11", "1.11.1", "1.11.2", "1.12", "1.12.1", "1.12.2"], format: 3, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: false, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.13", "1.13.1", "1.13.2", "1.14", "1.14.1", "1.14.2", "1.14.3", "1.14.4"], format: 4, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: false, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.15", "1.15.1", "1.15.2", "1.16", "1.16.1"], format: 5, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: false, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.16.2", "1.16.3", "1.16.4", "1.16.5"], format: 6, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: false, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.17", "1.17.1"], format: 7, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: false, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.18", "1.18.1", "1.18.2"], format: 8, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: false, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.19", "1.19.1", "1.19.2"], format: 9, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: false, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.19.3"], format: 12, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: false, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.19.4"], format: 13, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: false, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.20", "1.20.1"], format: 15, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: false, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.20.2"], format: 18, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: false, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.20.3", "1.20.4"], format: 22, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: true, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.20.5", "1.20.6"], format: 32, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: true, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.21", "1.21.1"], format: 34, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: true, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.21.2", "1.21.3"], format: 42, minor: 0, item_defs: false, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: true, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.21.4"], format: 46, minor: 0, item_defs: true, remove_shader_json: false, new_shaders: false, font_ref: false, grass_rename: true, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.21.5"], format: 55, minor: 0, item_defs: true, remove_shader_json: true, new_shaders: false, font_ref: false, grass_rename: true, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.21.6"], format: 63, minor: 0, item_defs: true, remove_shader_json: true, new_shaders: false, font_ref: false, grass_rename: true, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.21.7", "1.21.8"], format: 64, minor: 0, item_defs: true, remove_shader_json: true, new_shaders: false, font_ref: false, grass_rename: true, baseline: "", palettes_rename: false },
    GenerationDef { aliases: &["1.21.9"], format: 69, minor: 0, item_defs: true, remove_shader_json: true, new_shaders: true, font_ref: true, grass_rename: true, baseline: "1.21.10", palettes_rename: false },
    GenerationDef { aliases: &["1.21.10"], format: 69, minor: 0, item_defs: true, remove_shader_json: true, new_shaders: true, font_ref: true, grass_rename: true, baseline: "1.21.10", palettes_rename: false },
    GenerationDef { aliases: &["1.21.11"], format: 75, minor: 0, item_defs: true, remove_shader_json: true, new_shaders: true, font_ref: true, grass_rename: true, baseline: "1.21.11", palettes_rename: false },
    GenerationDef { aliases: &["26.1", "26.1.1", "26.1.2"], format: 84, minor: 0, item_defs: true, remove_shader_json: true, new_shaders: true, font_ref: true, grass_rename: true, baseline: "26.1", palettes_rename: false },
    GenerationDef { aliases: &["26.2"], format: 88, minor: 0, item_defs: true, remove_shader_json: true, new_shaders: true, font_ref: true, grass_rename: true, baseline: "26.2", palettes_rename: false },
    GenerationDef { aliases: &["26.3"], format: 97, minor: 1, item_defs: true, remove_shader_json: true, new_shaders: true, font_ref: true, grass_rename: true, baseline: "26.3", palettes_rename: true },
    GenerationDef { aliases: &["26.4-snapshot-1"], format: 98, minor: 0, item_defs: true, remove_shader_json: true, new_shaders: true, font_ref: true, grass_rename: true, baseline: "26.3", palettes_rename: true },
    GenerationDef { aliases: &["26.4-snapshot-2"], format: 99, minor: 0, item_defs: true, remove_shader_json: true, new_shaders: true, font_ref: true, grass_rename: true, baseline: "26.3", palettes_rename: true },
    GenerationDef { aliases: &["26.4", "26.4-snapshot-3"], format: 100, minor: 0, item_defs: true, remove_shader_json: true, new_shaders: true, font_ref: true, grass_rename: true, baseline: "26.3", palettes_rename: true },
];

pub struct TargetProfiles;

impl TargetProfiles {
    fn profiles() -> &'static Vec<TargetProfile> {
        static ALL: OnceLock<Vec<TargetProfile>> = OnceLock::new();
        ALL.get_or_init(|| {
            GENERATIONS
                .iter()
                .map(|g| {
                    let mut shader_renames = HashMap::new();
                    let mut removed_shaders = HashSet::new();
                    if g.new_shaders
                        && !g.baseline.is_empty()
                        && g.baseline != "1.21.10"
                        && g.baseline != "1.21.11"
                    {
                        shader_renames.insert("rendertype_entity_translucent_cull".to_string(), "item".to_string());
                        shader_renames.insert("rendertype_item_entity_translucent_cull".to_string(), "item".to_string());
                        removed_shaders.insert("rendertype_entity_alpha".to_string());
                        removed_shaders.insert("rendertype_entity_decal".to_string());
                        removed_shaders.insert("rendertype_translucent_moving_block".to_string());
                        if g.baseline != "26.1" {
                            shader_renames.insert("rendertype_text".to_string(), "text".to_string());
                            shader_renames.insert("rendertype_text_background".to_string(), "text_background".to_string());
                            removed_shaders.insert("rendertype_text_background_see_through".to_string());
                            removed_shaders.insert("rendertype_text_intensity".to_string());
                            removed_shaders.insert("rendertype_text_intensity_see_through".to_string());
                            removed_shaders.insert("rendertype_text_see_through".to_string());
                        }
                        if g.baseline == "26.3" {
                            shader_renames.insert("rendertype_clouds".to_string(), "clouds".to_string());
                            shader_renames.insert("rendertype_world_border".to_string(), "world_border".to_string());
                        }
                    } else if g.new_shaders {
                        shader_renames.insert(
                            "rendertype_entity_translucent_cull".to_string(),
                            "rendertype_item_entity_translucent_cull".to_string(),
                        );
                    }

                    TargetProfile {
                        id: g.aliases[0].to_string(),
                        aliases: g.aliases.iter().map(|s| s.to_string()).collect(),
                        pack_format: g.format,
                        format_minor: g.minor,
                        use_item_definitions: g.item_defs,
                        remove_shader_program_json: g.remove_shader_json,
                        new_shader_system: g.new_shaders,
                        use_font_reference: g.font_ref,
                        rename_grass_to_short_grass: g.grass_rename,
                        shader_baseline: g.baseline.to_string(),
                        moves_trim_palettes: g.palettes_rename,
                        min_format: [g.format, g.minor],
                        shader_renames,
                        removed_shaders,
                    }
                })
                .collect()
        })
    }

    pub fn all() -> &'static [TargetProfile] {
        Self::profiles().as_slice()
    }

    pub fn supported_ids() -> &'static [String] {
        static IDS: OnceLock<Vec<String>> = OnceLock::new();
        IDS.get_or_init(|| {
            Self::profiles()
                .iter()
                .flat_map(|p| p.aliases.iter().cloned())
                .collect()
        })
    }

    pub fn get(id: &str) -> RpcResult<&'static TargetProfile> {
        let normalized = id.trim();
        for profile in Self::profiles() {
            if profile.id.eq_ignore_ascii_case(normalized)
                || profile.aliases.iter().any(|a| a.eq_ignore_ascii_case(normalized))
            {
                return Ok(profile);
            }
        }
        Err(RpcError::UnsupportedTarget(format!(
            "{id}（当前支持 1.6.1–26.4 含快照，默认 {DEFAULT_TARGET_ID}，共 {} 个）",
            Self::supported_ids().len()
        )))
    }
}
