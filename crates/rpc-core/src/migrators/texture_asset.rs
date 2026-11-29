use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::json;

use crate::contracts::{DroppedFeature, PackAnalysis};
use crate::error::CancellationToken;
use crate::imaging::RgbaImage;
use crate::io::{OutputEntry, PackSource};
use crate::migrators::pixel_rebuild;
use crate::target_profile::TargetProfile;

const MC: &str = "assets/minecraft/";
const TEX: &str = "assets/minecraft/textures/";

static PANORAMA_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^assets/[^/]+/textures/gui/title/background/panorama_[0-5]\.png$").unwrap()
});
static NUMERIC_MATCH_BLOCKS_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)matchBlocks\s*=\s*\d+").unwrap());

const STAINED_GLASS_COLORS: &[(&str, &str)] = &[
    ("black glass", "black"),
    ("blue glass", "blue"),
    ("brown glass", "brown"),
    ("cyan glass", "cyan"),
    ("green glass", "green"),
    ("grey glass", "gray"),
    ("gray glass", "gray"),
    ("light blue glass", "light_blue"),
    ("light grey glass", "light_gray"),
    ("light gray glass", "light_gray"),
    ("lime glass", "lime"),
    ("magenta glass", "magenta"),
    ("orange glass", "orange"),
    ("pink glass", "pink"),
    ("purple glass", "purple"),
    ("red glass", "red"),
    ("white glass", "white"),
    ("yellow glass", "yellow"),
];

const MOON_PHASES: &[(usize, usize, &str)] = &[
    (0, 0, "full_moon"),
    (1, 0, "waning_gibbous"),
    (2, 0, "third_quarter"),
    (3, 0, "waning_crescent"),
    (0, 1, "new_moon"),
    (1, 1, "waxing_crescent"),
    (2, 1, "first_quarter"),
    (3, 1, "waxing_gibbous"),
];

const PAINTINGS: &[(usize, usize, usize, usize, &str)] = &[
    (0, 0, 16, 16, "kebab"),
    (16, 0, 16, 16, "aztec"),
    (32, 0, 16, 16, "alban"),
    (48, 0, 16, 16, "aztec2"),
    (64, 0, 16, 16, "bomb"),
    (80, 0, 16, 16, "plant"),
    (96, 0, 16, 16, "wasteland"),
    (192, 0, 16, 16, "back"),
    (0, 32, 32, 16, "pool"),
    (32, 32, 32, 16, "courbet"),
    (64, 32, 32, 16, "sea"),
    (96, 32, 32, 16, "sunset"),
    (128, 32, 32, 16, "creebet"),
    (0, 64, 16, 32, "wanderer"),
    (16, 64, 16, 32, "graham"),
    (0, 96, 64, 32, "fighters"),
    (0, 128, 32, 32, "match"),
    (32, 128, 32, 32, "bust"),
    (64, 128, 32, 32, "stage"),
    (96, 128, 32, 32, "void"),
    (128, 128, 32, 32, "skull_and_roses"),
    (160, 128, 32, 32, "wither"),
    (0, 192, 64, 64, "pointer"),
    (64, 192, 64, 64, "pigscene"),
    (128, 192, 64, 64, "burning_skull"),
    (192, 64, 64, 48, "skeleton"),
    (192, 112, 64, 48, "donkey_kong"),
];

const MOB_EFFECTS: &[(usize, usize, &str)] = &[
    (0, 198, "speed"),
    (18, 198, "slowness"),
    (36, 198, "haste"),
    (54, 198, "mining_fatigue"),
    (72, 198, "strength"),
    (90, 198, "weakness"),
    (108, 198, "poison"),
    (126, 198, "regeneration"),
    (0, 216, "invisibility"),
    (18, 216, "hunger"),
    (36, 216, "jump_boost"),
    (54, 216, "nausea"),
    (72, 216, "night_vision"),
    (90, 216, "blindness"),
    (108, 216, "resistance"),
    (126, 216, "fire_resistance"),
    (0, 234, "water_breathing"),
    (18, 234, "wither"),
    (36, 234, "absorption"),
];

const SIMPLE_ENTITY_RENAMES: &[(&str, &str)] = &[
    ("arrow.png", "projectiles/arrow.png"),
    ("squid.png", "squid/squid.png"),
    ("iron_golem.png", "iron_golem/iron_golem.png"),
    ("snowman.png", "snow_golem.png"),
    ("endercrystal/endercrystal.png", "end_crystal/end_crystal.png"),
    ("endercrystal/endercrystal_beam.png", "end_crystal/end_crystal_beam.png"),
    ("cat/black.png", "cat/all_black.png"),
    ("sign.png", "signs/oak.png"),
];

const PRE_FLATTENING_BLOCK_RENAMES: &[(&str, &str)] = &[
    ("trip_wire.png", "tripwire.png"),
    ("trip_wire.png.mcmeta", "tripwire.png.mcmeta"),
    ("sapling_roofed_oak.png", "dark_oak_sapling.png"),
    ("stonebrick_cracked.png", "cracked_stone_bricks.png"),
    ("red_dust_dot.png", "redstone_dust_dot.png"),
    ("dispenser_horizontal.png", "dispenser_front.png"),
];

const PRE_FLATTENING_ITEM_RENAMES: &[(&str, &str)] = &[
    ("fish_raw.png", "cod.png"),
    ("fish_cooked.png", "cooked_cod.png"),
    ("reeds.png", "sugar_cane.png"),
    ("fireworks_charge_overlay.png", "firework_star_overlay.png"),
    ("record_11.png", "music_disc_11.png"),
    ("record_13.png", "music_disc_13.png"),
    ("record_blocks.png", "music_disc_blocks.png"),
    ("record_cat.png", "music_disc_cat.png"),
    ("record_chirp.png", "music_disc_chirp.png"),
    ("record_far.png", "music_disc_far.png"),
    ("record_mall.png", "music_disc_mall.png"),
    ("record_mellohi.png", "music_disc_mellohi.png"),
    ("record_stal.png", "music_disc_stal.png"),
    ("record_strad.png", "music_disc_strad.png"),
    ("record_wait.png", "music_disc_wait.png"),
    ("record_ward.png", "music_disc_ward.png"),
];

#[derive(Default)]
pub struct TextureMigrationResult {
    pub replacements: HashMap<String, Vec<u8>>,
    pub additions: Vec<OutputEntry>,
    pub deletions: HashSet<String>,
    pub dropped: Vec<DroppedFeature>,
    pub warnings: Vec<String>,
    pub migrated_count: usize,
}

struct TexCtx<'a> {
    source: &'a dyn PackSource,
    profile: &'a TargetProfile,
    source_pack_format: Option<i32>,
    model_texture_refs: &'a HashSet<String>,
    entries: Vec<String>,
    entry_set: HashSet<String>,
    added_paths: HashSet<String>,
    fixed_cache: HashMap<String, Vec<u8>>,
    result: TextureMigrationResult,
}

impl<'a> TexCtx<'a> {
    fn output_already_has(&self, path: &str) -> bool {
        self.added_paths.contains(path)
            || self.result.replacements.contains_key(path)
            || (self.entry_set.contains(path) && !self.result.deletions.contains(path))
    }

    fn put_generated(&mut self, path: String, data: Vec<u8>) {
        if self.entry_set.contains(&path) && !self.result.deletions.contains(&path) {
            self.result.replacements.insert(path, data);
        } else {
            self.result.deletions.remove(&path);
            if self.added_paths.insert(path.clone()) {
                self.result.additions.push(OutputEntry::Bytes { path, data });
            } else if let Some(idx) = self.result.additions.iter().position(|a| a.path() == path) {
                self.result.additions[idx] = OutputEntry::Bytes { path, data };
            }
        }
        self.result.migrated_count += 1;
    }

    fn put_png(&mut self, path: impl Into<String>, img: &RgbaImage, prefer_rgb_if_opaque: bool) {
        self.put_generated(path.into(), img.to_png_bytes(prefer_rgb_if_opaque));
    }

    fn put_png_if_missing(&mut self, path: impl Into<String>, img: &RgbaImage) {
        let p = path.into();
        if !self.output_already_has(&p) {
            self.put_png(p, img, false);
        }
    }

    fn put_json_if_missing(&mut self, path: impl Into<String>, json_bytes: Vec<u8>) {
        let p = path.into();
        if !self.output_already_has(&p) {
            self.added_paths.insert(p.clone());
            self.result.additions.push(OutputEntry::Bytes {
                path: p,
                data: json_bytes,
            });
            self.result.migrated_count += 1;
        }
    }

    fn copy_if_missing(&mut self, src_path: &str, dst_path: impl Into<String>) {
        let dst = dst_path.into();
        if !self.entry_set.contains(src_path) || self.output_already_has(&dst) {
            return;
        }
        if let Some(fixed_bytes) = self.fixed_cache.get(src_path).cloned() {
            self.put_generated(dst, fixed_bytes);
        } else {
            self.added_paths.insert(dst.clone());
            self.result.additions.push(OutputEntry::CopyFromInput {
                path: dst,
                source_path: src_path.to_string(),
            });
            self.result.migrated_count += 1;
        }
    }

    fn try_open_image(&self, path: &str) -> Option<RgbaImage> {
        if !self.entry_set.contains(path) {
            return None;
        }
        let owned;
        let raw = if let Some(fb) = self.fixed_cache.get(path) {
            fb.as_slice()
        } else {
            owned = self.source.read_entry(path).ok()?;
            owned.as_slice()
        };
        RgbaImage::try_decode(raw).map(|(img, _, _)| img)
    }
}

pub fn analyze(source: &dyn PackSource, analysis: &mut PackAnalysis, ct: &CancellationToken) {
    let entries: HashSet<String> = source.entries().iter().map(|e| e.path.clone()).collect();

    if (entries.contains(&format!("{TEX}gui/icons.png"))
        && !entries.contains(&format!("{TEX}gui/sprites/hud/crosshair.png")))
        || (entries.contains(&format!("{TEX}gui/widgets.png"))
            && !entries.contains(&format!("{TEX}gui/sprites/hud/hotbar.png")))
        || entries.contains(&format!("{TEX}gui/options_background.png"))
    {
        analysis.legacy_gui_detected = true;
    }

    if (entries.contains(&format!("{TEX}environment/sun.png"))
        && !entries.contains(&format!("{TEX}environment/celestial/sun.png")))
        || (entries.contains(&format!("{TEX}environment/moon_phases.png"))
            && !entries.contains(&format!("{TEX}environment/celestial/moon/full_moon.png")))
    {
        analysis.legacy_environment_split_needed = true;
    }

    for path in &entries {
        if ct.is_cancelled() {
            return;
        }
        if path.to_ascii_lowercase().ends_with(".png")
            && let Ok(bytes) = source.read_entry(path)
            && bytes.len() >= 8
        {
            if RgbaImage::has_jpeg_signature(&bytes) {
                analysis.disguised_jpeg_count += 1;
            } else if PANORAMA_REGEX.is_match(path)
                && let Some((w, h, _, _)) = RgbaImage::try_read_png_header(&bytes)
                && w != h
            {
                analysis.non_square_panorama_count += 1;
            }
        }

        if path.starts_with(&format!("{TEX}models/armor/"))
            || path == &format!("{TEX}map/map_icons.png")
            || path == &format!("{TEX}painting/paintings_kristoffer_zetterstrand.png")
            || path.starts_with(&format!("{TEX}block/bed_"))
            || (path.starts_with(&format!("{TEX}entity/chest/")) && path.ends_with("_double.png"))
            || path == &format!("{TEX}entity/steve.png")
            || path == &format!("{TEX}block/tallgrass.png")
            || path == &format!("{TEX}item/fish_raw.png")
        {
            analysis.legacy_entity_or_block_texture_count += 1;
        }

        if path.starts_with(&format!("{MC}optifine/ctm/"))
            || path.starts_with(&format!("{MC}optifine/sky/"))
            || path.starts_with(&format!("{MC}optifine/mob/"))
        {
            analysis.optifine_ctm_count += 1;
        }
    }
}

pub fn migrate(
    source: &dyn PackSource,
    profile: &TargetProfile,
    source_pack_format: Option<i32>,
    model_texture_refs: &HashSet<String>,
    ct: &CancellationToken,
) -> TextureMigrationResult {
    let entries: Vec<String> = source.entries().iter().map(|e| e.path.clone()).collect();
    let entry_set: HashSet<String> = entries.iter().cloned().collect();
    let mut ctx = TexCtx {
        source,
        profile,
        source_pack_format,
        model_texture_refs,
        entries: entries.clone(),
        entry_set,
        added_paths: HashSet::new(),
        fixed_cache: HashMap::new(),
        result: TextureMigrationResult::default(),
    };

    // ---- 1. 修复伪装成 .png 的 JPEG 与 optifine/sky 调色板 PNG ----
    let has_sky_dir = entries
        .iter()
        .any(|p| p.starts_with(&format!("{MC}optifine/sky/")));
    for path in &entries {
        if ct.is_cancelled() {
            return ctx.result;
        }
        if !path.to_ascii_lowercase().ends_with(".png") {
            continue;
        }
        if has_sky_dir && path.starts_with(&format!("{MC}optifine/mob/sky/")) {
            continue;
        }
        let Ok(raw) = source.read_entry(path) else {
            continue;
        };
        if raw.len() < 8 {
            continue;
        }

        if RgbaImage::has_jpeg_signature(&raw) {
            if let Some((img, _, _)) = RgbaImage::try_decode(&raw) {
                let encoded = img.to_png_bytes(path.contains("/optifine/sky/"));
                ctx.fixed_cache.insert(path.clone(), encoded.clone());
                ctx.result.replacements.insert(path.clone(), encoded);
                ctx.result.migrated_count += 1;
                ctx.result
                    .warnings
                    .push(format!("已将伪装为 .png 的 JPEG 文件重编码为真 PNG：{path}"));
            } else {
                ctx.result.dropped.push(DroppedFeature {
                    feature: "non-baseline JPEG disguised as PNG".to_string(),
                    item: Some(path.clone()),
                    reason: "文件实为渐进式或非基线 JPEG，内置解码器未覆盖，请在外部转换为真 PNG。"
                        .to_string(),
                });
                ctx.result
                    .warnings
                    .push(format!("无法重编码渐进式伪装 JPEG：{path}"));
            }
        } else if path.starts_with(&format!("{MC}optifine/sky/"))
            && let Some((_, _, _, color_type)) = RgbaImage::try_read_png_header(&raw)
            && color_type == 3
            && let Some((sky_img, _, _)) = RgbaImage::try_decode(&raw)
        {
            let encoded = sky_img.to_png_bytes(false);
            ctx.fixed_cache.insert(path.clone(), encoded.clone());
            ctx.result.replacements.insert(path.clone(), encoded);
            ctx.result.migrated_count += 1;
        }
    }

    if has_sky_dir {
        for p in &entries {
            if p.starts_with(&format!("{MC}optifine/mob/sky/")) {
                ctx.result.deletions.insert(p.clone());
            }
        }
    }

    // ---- 2. Panorama Cubemap 正方形化 (>=1.21.5 强制要求) ----
    if profile.requires_square_panorama() {
        let mut resized_any = false;
        for p in &entries {
            if ct.is_cancelled() {
                return ctx.result;
            }
            if !PANORAMA_REGEX.is_match(p) {
                continue;
            }
            let Some(pan) = ctx.try_open_image(p) else {
                continue;
            };
            if pan.width == pan.height {
                continue;
            }
            let target_size = next_power_of_two(pan.width.max(pan.height)).clamp(256, 1024);
            let squared = pan.resize_bicubic(target_size, target_size);
            ctx.put_png(p, &squared, false);
            resized_any = true;
        }
        if resized_any {
            ctx.result.warnings.push(
                "检测到非正方形主菜单全景图 panorama_0..5.png，已缩放到正方形（1.21.5+ CubeMapTexture 强制要求）。"
                    .to_string(),
            );
        }
    }

    // ---- 3. 1.21.11+ Celestials 图集拆分 ----
    if profile.split_celestials() {
        ctx.copy_if_missing(
            &format!("{TEX}environment/sun.png"),
            format!("{TEX}environment/celestial/sun.png"),
        );
        let moon_atlas = format!("{TEX}environment/moon_phases.png");
        if ctx.entry_set.contains(&moon_atlas)
            && !ctx
                .entry_set
                .contains(&format!("{TEX}environment/celestial/moon/full_moon.png"))
            && let Some(moon_sheet) = ctx.try_open_image(&moon_atlas)
            && moon_sheet.width >= 4
            && moon_sheet.height >= 2
        {
            let pw = moon_sheet.width / 4;
            let ph = moon_sheet.height / 2;
            for &(col, row, name) in MOON_PHASES {
                let cropped = moon_sheet.crop(col * pw, row * ph, pw, ph);
                ctx.put_png_if_missing(
                    format!("{TEX}environment/celestial/moon/{name}.png"),
                    &cropped,
                );
            }
        }
    }

    // ---- 4. 1.21.2+ 盔甲路径迁移 ----
    if profile.moves_equipment_armor() {
        for mat in ["chainmail", "diamond", "gold", "iron", "leather", "netherite"] {
            let l1 = format!("{TEX}models/armor/{mat}_layer_1.png");
            let l1_alt = if mat == "gold" {
                format!("{TEX}models/armor/golden_layer_1.png")
            } else {
                String::new()
            };
            let l2 = format!("{TEX}models/armor/{mat}_layer_2.png");
            let l2_alt = if mat == "gold" {
                format!("{TEX}models/armor/golden_layer_2.png")
            } else {
                String::new()
            };

            if ctx.entry_set.contains(&l1) {
                ctx.copy_if_missing(&l1, format!("{TEX}entity/equipment/humanoid/{mat}.png"));
                if !is_texture_referenced(model_texture_refs, &l1) {
                    ctx.result.deletions.insert(l1);
                }
            } else if !l1_alt.is_empty() && ctx.entry_set.contains(&l1_alt) {
                ctx.copy_if_missing(&l1_alt, format!("{TEX}entity/equipment/humanoid/{mat}.png"));
                if !is_texture_referenced(model_texture_refs, &l1_alt) {
                    ctx.result.deletions.insert(l1_alt);
                }
            }

            if ctx.entry_set.contains(&l2) {
                ctx.copy_if_missing(
                    &l2,
                    format!("{TEX}entity/equipment/humanoid_leggings/{mat}.png"),
                );
                if !is_texture_referenced(model_texture_refs, &l2) {
                    ctx.result.deletions.insert(l2);
                }
            } else if !l2_alt.is_empty() && ctx.entry_set.contains(&l2_alt) {
                ctx.copy_if_missing(
                    &l2_alt,
                    format!("{TEX}entity/equipment/humanoid_leggings/{mat}.png"),
                );
                if !is_texture_referenced(model_texture_refs, &l2_alt) {
                    ctx.result.deletions.insert(l2_alt);
                }
            }
        }

        let ov1 = format!("{TEX}models/armor/leather_layer_1_overlay.png");
        let ov2 = format!("{TEX}models/armor/leather_layer_2_overlay.png");
        if ctx.entry_set.contains(&ov1) {
            ctx.copy_if_missing(&ov1, format!("{TEX}entity/equipment/humanoid/leather_overlay.png"));
            if !is_texture_referenced(model_texture_refs, &ov1) {
                ctx.result.deletions.insert(ov1);
            }
        }
        if ctx.entry_set.contains(&ov2) {
            ctx.copy_if_missing(
                &ov2,
                format!("{TEX}entity/equipment/humanoid_leggings/leather_overlay.png"),
            );
            if !is_texture_referenced(model_texture_refs, &ov2) {
                ctx.result.deletions.insert(ov2);
            }
        }
    }

    // ---- 5. 1.20.5+ Map Decorations 拆分 ----
    let map_icons_path = format!("{TEX}map/map_icons.png");
    if profile.split_map_decorations()
        && ctx.entry_set.contains(&map_icons_path)
        && !ctx.entry_set.contains(&format!("{TEX}map/decorations/player.png"))
        && let Some(map_icons) = ctx.try_open_image(&map_icons_path)
    {
        let is_16_grid = map_icons.width >= 128
            && map_icons.region_has_visible_alpha(
                map_icons.width / 4,
                0,
                map_icons.width / 16,
                map_icons.width / 16,
            );
        let cell = if is_16_grid {
            (map_icons.width / 16).max(1)
        } else {
            (map_icons.width / 4).max(1)
        };
        for (c, r, name) in [
            (0usize, 0usize, "player"),
            (1, 0, "frame"),
            (2, 0, "red_marker"),
            (3, 0, "blue_marker"),
            (0, 1, "target_x"),
            (1, 1, "target_point"),
            (2, 1, "player_off_map"),
        ] {
            let cropped = map_icons.crop(c * cell, r * cell, cell, cell);
            ctx.put_png_if_missing(format!("{TEX}map/decorations/{name}.png"), &cropped);
        }
        ctx.result.deletions.insert(map_icons_path);
    }

    // ---- 6. 1.19+ Paintings 图集拆分 ----
    let paintings_path = format!("{TEX}painting/paintings_kristoffer_zetterstrand.png");
    if profile.split_paintings()
        && ctx.entry_set.contains(&paintings_path)
        && !ctx.entry_set.contains(&format!("{TEX}painting/kebab.png"))
        && let Some(pt_img) = ctx.try_open_image(&paintings_path)
        && pt_img.width >= 256
    {
        let sc = pt_img.width / 256;
        for &(x, y, w, h, name) in PAINTINGS {
            let cropped = pt_img.crop(x * sc, y * sc, w * sc, h * sc);
            ctx.put_png_if_missing(format!("{TEX}painting/{name}.png"), &cropped);
        }
        ctx.result.deletions.insert(paintings_path);
    }

    // ---- 7. GUI 容器与标题修复 + Sprites 拆分 ----
    migrate_gui_and_sprites(&mut ctx);

    // ---- 8. 实体贴图与 UV 升级 ----
    migrate_entities(&mut ctx);

    // ---- 9. 方块 / 物品旧 ID 重命名与冗余清理 ----
    migrate_blocks_items_and_fonts(&mut ctx);

    // ---- 10. OptiFine CTM 与随机生物路径升级 ----
    if profile.upgrade_pre_flattening_ids() {
        migrate_optifine(&mut ctx);
    }

    ctx.result
}

fn nine_slice_json(w: usize, h: usize, border: usize) -> Vec<u8> {
    let val = json!({
        "gui": {
            "scaling": {
                "type": "nine_slice",
                "width": w,
                "height": h,
                "border": border
            }
        }
    });
    serde_json::to_vec_pretty(&val).unwrap_or_default()
}

fn crop_sprite(ctx: &mut TexCtx<'_>, src: &RgbaImage, x: usize, y: usize, w: usize, h: usize, dst_rel: &str) {
    if x + w <= src.width && y + h <= src.height {
        let cropped = src.crop(x, y, w, h);
        ctx.put_png_if_missing(format!("{TEX}gui/sprites/{dst_rel}"), &cropped);
    }
}

fn crop_scaled(ctx: &mut TexCtx<'_>, src: &RgbaImage, x: usize, y: usize, w: usize, h: usize, dst_rel: &str) {
    let sc = (src.width / 256).max(1);
    crop_sprite(ctx, src, x * sc, y * sc, w * sc, h * sc, dst_rel);
}

fn migrate_gui_and_sprites(ctx: &mut TexCtx<'_>) {
    // A. 附魔台
    let enc_path = format!("{TEX}gui/container/enchanting_table.png");
    if let Some(mut enc_img) = ctx.try_open_image(&enc_path)
        && enc_img.width == 256
        && enc_img.height == 256
    {
        let bg = enc_img.get_pixel(10, 10);
        let single_slot = enc_img.get_pixel(24, 46);
        let left_slot = enc_img.get_pixel(14, 46);
        if left_slot == bg && single_slot != bg {
            enc_img.fill_rect(24, 46, 18, 18, bg);
            enc_img.draw_outline_rect(14, 46, 18, 18, single_slot);
            enc_img.draw_outline_rect(34, 46, 18, 18, single_slot);
            ctx.put_png(enc_path, &enc_img, false);
        }
    }

    // B. 锻造台 3 槽位升级
    let smith_path = format!("{TEX}gui/container/smithing.png");
    if ctx.profile.upgrade_smithing_to_3_slot()
        && !ctx
            .entry_set
            .contains(&format!("{TEX}gui/sprites/container/slot/smithing_template_armor_trim.png"))
        && let Some(mut sm_img) = ctx.try_open_image(&smith_path)
        && sm_img.width == 256
        && sm_img.height == 256
    {
        let bg = sm_img.get_pixel(10, 10);
        let template_pos = sm_img.get_pixel(7, 47);
        let old_slot_col = sm_img.get_pixel(26, 46);
        if template_pos == bg && old_slot_col != bg {
            let hammer = sm_img.crop(17, 7, 30, 30);
            let arrow = sm_img.crop(99, 48, 22, 15);
            sm_img.fill_rect(2, 2, 172, 69, bg);
            sm_img.fill_rect(176, 0, 80, 256, (0, 0, 0, 0));
            sm_img.paste(&hammer, 17, 7, true);
            sm_img.paste(&arrow, 68, 48, true);
            for sx in [7usize, 25, 43, 97] {
                sm_img.draw_outline_rect(sx, 47, 18, 18, old_slot_col);
            }
            ctx.put_png(smith_path, &sm_img, false);
        }
    }

    // C. 村民交易界面
    let vil_path = format!("{TEX}gui/container/villager.png");
    if ctx.profile.upgrade_villager_gui()
        && let Some(v_img) = ctx.try_open_image(&vil_path)
        && v_img.width == 256
        && v_img.height == 256
        && !v_img.region_has_visible_alpha(176, 45, 70, 110)
    {
        let v_outer = v_img.get_pixel(2, 0);
        let v_bg = v_img.get_pixel(10, 10);
        let mut v_slot = v_img.get_pixel(35, 52);
        let mut v_sep = v_img.get_pixel(7, 139);
        if v_slot.3 == 0 {
            v_slot = (128, 128, 128, 255);
        }
        if v_sep.3 == 0 {
            v_sep = v_slot;
        }

        let mut new_v = RgbaImage::new(512, 256).unwrap();
        new_v.fill_rect(0, 2, 276, 162, v_bg);
        new_v.fill_rect(2, 0, 272, 166, v_bg);
        new_v.draw_horizontal_line(2, 273, 0, v_outer);
        new_v.draw_horizontal_line(2, 273, 165, v_outer);
        new_v.draw_vertical_line(0, 2, 163, v_outer);
        new_v.draw_vertical_line(275, 2, 163, v_outer);
        for (cx, cy) in [(1usize, 1usize), (274, 1), (1, 164), (274, 164)] {
            new_v.set_pixel_rgba(cx, cy, v_outer);
        }
        new_v.draw_vertical_line(102, 3, 162, v_sep);
        new_v.draw_outline_rect(4, 16, 89, 141, v_slot);
        new_v.draw_outline_rect(94, 16, 7, 141, v_slot);
        new_v.draw_outline_rect(135, 36, 18, 18, v_slot);
        new_v.draw_outline_rect(161, 36, 18, 18, v_slot);
        new_v.draw_outline_rect(215, 32, 26, 26, v_slot);
        new_v.paste(&v_img.crop(86, 54, 22, 15), 186, 37, true);
        new_v.draw_horizontal_line(107, 268, 139, v_sep);
        ctx.put_png(vil_path, &new_v, false);
    }

    // D. 标题 logo
    let title_path = format!("{TEX}gui/title/minecraft.png");
    if ctx.profile.upgrade_title_banner()
        && let Some(ttl) = ctx.try_open_image(&title_path)
        && ttl.width == ttl.height
        && ttl.width >= 256
        && !ttl.region_has_visible_alpha(
            ttl.width * 160 / 256,
            0,
            ttl.width * 80 / 256,
            ttl.height * 44 / 256,
        )
        && ttl.region_has_visible_alpha(
            0,
            ttl.height * 45 / 256,
            ttl.width * 119 / 256,
            ttl.height * 44 / 256,
        )
    {
        let sc = ttl.width / 256;
        let mut combined = RgbaImage::new(274 * sc, 44 * sc).unwrap();
        combined.paste(&ttl.crop(0, 0, 155 * sc, 44 * sc), 0, 0, false);
        combined.paste(&ttl.crop(0, 45 * sc, 119 * sc, 44 * sc), 155 * sc, 0, false);
        let scaled = combined.resize_bicubic(1024, 165);
        let mut canvas = RgbaImage::new(1024, 256).unwrap();
        canvas.paste(&scaled, 0, 5, false);
        ctx.put_png(title_path, &canvas, false);
    }

    // E. 1.20.5+ options_background -> menu_background / menu_list_background
    let opt_bg = format!("{TEX}gui/options_background.png");
    if ctx.profile.menu_background_rename() && ctx.entry_set.contains(&opt_bg) {
        ctx.copy_if_missing(&opt_bg, format!("{TEX}gui/menu_background.png"));
        ctx.copy_if_missing(&opt_bg, format!("{TEX}gui/menu_list_background.png"));
        ctx.result.deletions.insert(opt_bg);
    }

    // F. 1.20.2+ GUI Sprites 拆分
    if !ctx.profile.split_gui_sprites() {
        return;
    }

    let icons_path = format!("{TEX}gui/icons.png");
    if let Some(ic) = ctx.try_open_image(&icons_path) {
        crop_scaled(ctx, &ic, 0, 0, 15, 15, "hud/crosshair.png");
        crop_scaled(ctx, &ic, 16, 0, 9, 9, "hud/heart/container.png");
        crop_scaled(ctx, &ic, 25, 0, 9, 9, "hud/heart/container_blinking.png");
        crop_scaled(ctx, &ic, 34, 0, 9, 9, "hud/heart/container_hardcore.png");
        crop_scaled(ctx, &ic, 43, 0, 9, 9, "hud/heart/container_hardcore_blinking.png");

        let heart_cols = [
            (52usize, "full"),
            (61, "half"),
            (70, "full_blinking"),
            (79, "half_blinking"),
            (88, "poisoned_full"),
            (97, "poisoned_half"),
            (106, "poisoned_full_blinking"),
            (115, "poisoned_half_blinking"),
            (124, "withered_full"),
            (133, "withered_half"),
            (142, "withered_full_blinking"),
            (151, "withered_half_blinking"),
            (160, "absorbing_full"),
            (169, "absorbing_half"),
            (178, "frozen_full"),
            (187, "frozen_half"),
        ];
        for (hx, name) in heart_cols {
            crop_scaled(ctx, &ic, hx, 0, 9, 9, &format!("hud/heart/{name}.png"));
            let hc_name = if name.starts_with("poisoned_")
                || name.starts_with("withered_")
                || name.starts_with("absorbing_")
                || name.starts_with("frozen_")
            {
                let u = name.find('_').unwrap();
                format!("{}_hardcore_{}", &name[..u], &name[u + 1..])
            } else {
                format!("hardcore_{name}")
            };
            crop_scaled(ctx, &ic, hx, 45, 9, 9, &format!("hud/heart/{hc_name}.png"));
        }

        crop_scaled(ctx, &ic, 52, 9, 9, 9, "hud/heart/vehicle_container.png");
        crop_scaled(ctx, &ic, 88, 9, 9, 9, "hud/heart/vehicle_full.png");
        crop_scaled(ctx, &ic, 97, 9, 9, 9, "hud/heart/vehicle_half.png");

        crop_scaled(ctx, &ic, 16, 9, 9, 9, "hud/armor_empty.png");
        crop_scaled(ctx, &ic, 25, 9, 9, 9, "hud/armor_half.png");
        crop_scaled(ctx, &ic, 34, 9, 9, 9, "hud/armor_full.png");
        crop_scaled(ctx, &ic, 16, 18, 9, 9, "hud/air.png");
        crop_scaled(ctx, &ic, 25, 18, 9, 9, "hud/air_bursting.png");

        crop_scaled(ctx, &ic, 16, 27, 9, 9, "hud/food_empty.png");
        crop_scaled(ctx, &ic, 133, 27, 9, 9, "hud/food_empty_hunger.png");
        crop_scaled(ctx, &ic, 52, 27, 9, 9, "hud/food_full.png");
        crop_scaled(ctx, &ic, 61, 27, 9, 9, "hud/food_half.png");
        crop_scaled(ctx, &ic, 70, 27, 9, 9, "hud/food_full_blinking.png");
        crop_scaled(ctx, &ic, 79, 27, 9, 9, "hud/food_half_blinking.png");
        crop_scaled(ctx, &ic, 88, 27, 9, 9, "hud/food_full_hunger.png");
        crop_scaled(ctx, &ic, 97, 27, 9, 9, "hud/food_half_hunger.png");
        crop_scaled(ctx, &ic, 106, 27, 9, 9, "hud/food_full_hunger_blinking.png");
        crop_scaled(ctx, &ic, 115, 27, 9, 9, "hud/food_half_hunger_blinking.png");

        crop_scaled(ctx, &ic, 0, 64, 182, 5, "hud/experience_bar_background.png");
        crop_scaled(ctx, &ic, 0, 69, 182, 5, "hud/experience_bar_progress.png");
        crop_scaled(ctx, &ic, 0, 84, 182, 5, "hud/jump_bar_background.png");
        crop_scaled(ctx, &ic, 0, 89, 182, 5, "hud/jump_bar_progress.png");
        crop_scaled(ctx, &ic, 0, 94, 18, 18, "hud/hotbar_attack_indicator_background.png");
        crop_scaled(ctx, &ic, 18, 94, 18, 18, "hud/hotbar_attack_indicator_progress.png");
        crop_scaled(ctx, &ic, 36, 94, 16, 7, "hud/crosshair_attack_indicator_background.png");
        crop_scaled(ctx, &ic, 52, 94, 16, 7, "hud/crosshair_attack_indicator_progress.png");
        crop_scaled(ctx, &ic, 68, 94, 16, 16, "hud/crosshair_attack_indicator_full.png");

        let levels = [5, 4, 3, 2, 1];
        for (idx, lvl) in levels.iter().enumerate() {
            let py = 176 + idx * 8;
            crop_scaled(ctx, &ic, 0, py, 10, 8, &format!("server_list/ping_{lvl}.png"));
            crop_scaled(ctx, &ic, 0, py, 10, 8, &format!("icon/ping_{lvl}.png"));
            crop_scaled(ctx, &ic, 10, py, 10, 8, &format!("server_list/pinging_{}.png", idx + 1));
        }
        crop_scaled(ctx, &ic, 0, 216, 10, 8, "server_list/unreachable.png");
        ctx.result.deletions.insert(icons_path);
    }

    let widgets_path = format!("{TEX}gui/widgets.png");
    if let Some(wg) = ctx.try_open_image(&widgets_path) {
        let sc = (wg.width / 256).max(1);
        crop_scaled(ctx, &wg, 0, 0, 182, 22, "hud/hotbar.png");
        crop_scaled(ctx, &wg, 0, 22, 24, 23, "hud/hotbar_selection.png");
        crop_scaled(ctx, &wg, 24, 22, 29, 24, "hud/hotbar_offhand_left.png");
        crop_scaled(ctx, &wg, 53, 22, 29, 24, "hud/hotbar_offhand_right.png");
        for (by, bname) in [(46usize, "button_disabled"), (66, "button"), (86, "button_highlighted")] {
            crop_scaled(ctx, &wg, 0, by, 200, 20, &format!("widget/{bname}.png"));
            ctx.put_json_if_missing(
                format!("{TEX}gui/sprites/widget/{bname}.png.mcmeta"),
                nine_slice_json(200 * sc, 20 * sc, 4 * sc),
            );
        }
        crop_scaled(ctx, &wg, 2, 108, 16, 16, "icon/language.png");
        ctx.result.deletions.insert(widgets_path);
    }

    if let Some(anv) = ctx.try_open_image(&format!("{TEX}gui/container/anvil.png")) {
        let sc = (anv.width / 256).max(1);
        crop_scaled(ctx, &anv, 0, 166, 110, 16, "container/anvil/text_field.png");
        ctx.put_json_if_missing(
            format!("{TEX}gui/sprites/container/anvil/text_field.png.mcmeta"),
            nine_slice_json(110 * sc, 16 * sc, sc),
        );
        crop_scaled(ctx, &anv, 0, 182, 110, 16, "container/anvil/text_field_disabled.png");
        ctx.put_json_if_missing(
            format!("{TEX}gui/sprites/container/anvil/text_field_disabled.png.mcmeta"),
            nine_slice_json(110 * sc, 16 * sc, sc),
        );
        crop_scaled(ctx, &anv, 176, 0, 28, 21, "container/anvil/error.png");
    }

    if let Some(bea) = ctx.try_open_image(&format!("{TEX}gui/container/beacon.png")) {
        crop_scaled(ctx, &bea, 0, 219, 22, 22, "container/beacon/button.png");
        crop_scaled(ctx, &bea, 22, 219, 22, 22, "container/beacon/button_disabled.png");
        crop_scaled(ctx, &bea, 44, 219, 22, 22, "container/beacon/button_selected.png");
        crop_scaled(ctx, &bea, 66, 219, 22, 22, "container/beacon/button_highlighted.png");
        crop_scaled(ctx, &bea, 90, 220, 18, 18, "container/beacon/confirm.png");
        crop_scaled(ctx, &bea, 112, 220, 18, 18, "container/beacon/cancel.png");
    }

    if let Some(brw) = ctx.try_open_image(&format!("{TEX}gui/container/brewing_stand.png")) {
        crop_scaled(ctx, &brw, 176, 0, 9, 28, "container/brewing_stand/brew_progress.png");
        crop_scaled(ctx, &brw, 185, 0, 12, 29, "container/brewing_stand/bubbles.png");
        crop_scaled(ctx, &brw, 176, 29, 18, 4, "container/brewing_stand/fuel_length.png");
    }

    if let Some(car) = ctx.try_open_image(&format!("{TEX}gui/container/cartography_table.png"))
        && car.width >= 256
        && car.height >= 256
    {
        let sc = car.width / 256;
        let map_bg = car.crop(176 * sc, 0, 66 * sc, 66 * sc);
        ctx.put_png_if_missing(format!("{TEX}gui/sprites/container/cartography_table/map.png"), &map_bg);
        crop_scaled(ctx, &car, 176, 66, 66, 66, "container/cartography_table/scaled_map.png");

        let dup_single = car.crop(176 * sc, 132 * sc, 50 * sc, 50 * sc);
        let mut dup_comp = RgbaImage::new(66 * sc, 66 * sc).unwrap();
        dup_comp.paste(&dup_single, 16 * sc, 0, true);
        dup_comp.paste(&dup_single, 0, 16 * sc, true);
        ctx.put_png_if_missing(
            format!("{TEX}gui/sprites/container/cartography_table/duplicated_map.png"),
            &dup_comp,
        );

        crop_scaled(ctx, &car, 226, 132, 28, 21, "container/cartography_table/error.png");
        let lock_overlay = car.crop(0, 166 * sc, 66 * sc, 66 * sc);
        let mut locked_comp = map_bg;
        locked_comp.paste(&lock_overlay, 0, 0, true);
        ctx.put_png_if_missing(
            format!("{TEX}gui/sprites/container/cartography_table/locked.png"),
            &locked_comp,
        );
    }

    if let Some(enc2) = ctx.try_open_image(&format!("{TEX}gui/container/enchanting_table.png")) {
        crop_scaled(ctx, &enc2, 0, 166, 108, 19, "container/enchanting_table/enchantment_slot_disabled.png");
        crop_scaled(ctx, &enc2, 0, 185, 108, 19, "container/enchanting_table/enchantment_slot.png");
        crop_scaled(ctx, &enc2, 0, 204, 108, 19, "container/enchanting_table/enchantment_slot_highlighted.png");
    }

    for sm_name in ["furnace", "blast_furnace", "smoker"] {
        if let Some(sm) = ctx.try_open_image(&format!("{TEX}gui/container/{sm_name}.png")) {
            crop_scaled(ctx, &sm, 176, 0, 14, 14, &format!("container/{sm_name}/lit_progress.png"));
            crop_scaled(ctx, &sm, 176, 14, 24, 16, &format!("container/{sm_name}/burn_progress.png"));
        }
    }

    if let Some(grd) = ctx.try_open_image(&format!("{TEX}gui/container/grindstone.png")) {
        crop_scaled(ctx, &grd, 176, 0, 28, 21, "container/grindstone/error.png");
    }
    if let Some(hrs) = ctx.try_open_image(&format!("{TEX}gui/container/horse.png")) {
        crop_scaled(ctx, &hrs, 1, 221, 16, 16, "container/slot/saddle.png");
    }

    if let Some(inv) = ctx.try_open_image(&format!("{TEX}gui/container/inventory.png"))
        && inv.width >= 256
        && inv.height >= 256
    {
        let sc = inv.width / 256;
        if inv.region_has_visible_alpha(0, 166 * sc, 120 * sc, 32 * sc) {
            let eff_lg = inv.crop(0, 166 * sc, 120 * sc, 32 * sc);
            ctx.put_png_if_missing(
                format!("{TEX}gui/sprites/container/inventory/effect_background_large.png"),
                &eff_lg,
            );
            ctx.put_json_if_missing(
                format!("{TEX}gui/sprites/container/inventory/effect_background_large.png.mcmeta"),
                nine_slice_json(120 * sc, 32 * sc, 4 * sc),
            );

            let mut eff_sm = RgbaImage::new(32 * sc, 32 * sc).unwrap();
            eff_sm.paste(&eff_lg.crop(0, 0, 16 * sc, 32 * sc), 0, 0, false);
            eff_sm.paste(&eff_lg.crop(104 * sc, 0, 16 * sc, 32 * sc), 16 * sc, 0, false);
            ctx.put_png_if_missing(
                format!("{TEX}gui/sprites/container/inventory/effect_background_small.png"),
                &eff_sm,
            );
            ctx.put_json_if_missing(
                format!("{TEX}gui/sprites/container/inventory/effect_background_small.png.mcmeta"),
                nine_slice_json(32 * sc, 32 * sc, 4 * sc),
            );
        }

        if ctx.profile.moves_mob_effects_to_sprites()
            && inv.region_has_visible_alpha(0, 198 * sc, 144 * sc, 54 * sc)
        {
            for &(ex, ey, ename) in MOB_EFFECTS {
                crop_scaled(ctx, &inv, ex, ey, 18, 18, &format!("mob_effect/{ename}.png"));
            }
        }
    }

    if let Some(lom) = ctx.try_open_image(&format!("{TEX}gui/container/loom.png")) {
        let sc = (lom.width / 256).max(1);
        crop_scaled(ctx, &lom, 0, 166, 14, 14, "container/loom/pattern.png");
        crop_scaled(ctx, &lom, 0, 180, 14, 14, "container/loom/pattern_selected.png");
        crop_scaled(ctx, &lom, 0, 194, 14, 14, "container/loom/pattern_highlighted.png");
        crop_scaled(ctx, &lom, 232, 0, 12, 15, "container/loom/scroller.png");
        crop_scaled(ctx, &lom, 244, 0, 12, 15, "container/loom/scroller_disabled.png");
        for (lx, sname) in [(176usize, "banner"), (192, "dye"), (208, "banner_pattern")] {
            let mut sl = lom.crop(lx * sc, 0, 16 * sc, 16 * sc);
            sl.replace_exact_color((139, 139, 139, 255), (0, 0, 0, 0));
            ctx.put_png_if_missing(format!("{TEX}gui/sprites/container/slot/{sname}.png"), &sl);
        }
    }

    if let Some(smi2) = ctx.try_open_image(&format!("{TEX}gui/container/smithing.png")) {
        let sc = (smi2.width / 256).max(1);
        if smi2.region_has_visible_alpha(176 * sc, 0, 28 * sc, 21 * sc) {
            crop_scaled(ctx, &smi2, 176, 0, 28, 21, "container/smithing/error.png");
        }
    }

    if let Some(stn) = ctx.try_open_image(&format!("{TEX}gui/container/stonecutter.png")) {
        crop_scaled(ctx, &stn, 176, 0, 12, 15, "container/stonecutter/scroller.png");
        crop_scaled(ctx, &stn, 188, 0, 12, 15, "container/stonecutter/scroller_disabled.png");
        crop_scaled(ctx, &stn, 0, 166, 16, 18, "container/stonecutter/recipe.png");
        crop_scaled(ctx, &stn, 0, 184, 16, 18, "container/stonecutter/recipe_selected.png");
        crop_scaled(ctx, &stn, 0, 202, 16, 18, "container/stonecutter/recipe_highlighted.png");
    }

    if let Some(vil) = ctx.try_open_image(&format!("{TEX}gui/container/villager.png"))
        && vil.width == 256
        && vil.height == 256
    {
        if vil.region_has_visible_alpha(212, 0, 28, 21) {
            crop_sprite(ctx, &vil, 212, 0, 28, 21, "container/villager/out_of_stock.png");
            crop_sprite(ctx, &vil, 212, 0, 28, 21, "container/villager/trade_arrow_out_of_stock.png");
        }
        if vil.region_has_visible_alpha(86, 54, 22, 15) {
            crop_sprite(ctx, &vil, 86, 54, 22, 15, "container/villager/trade_arrow.png");
        }
    }

    if let Some(bk) = ctx.try_open_image(&format!("{TEX}gui/book.png")) {
        crop_scaled(ctx, &bk, 3, 194, 23, 13, "widget/page_forward.png");
        crop_scaled(ctx, &bk, 26, 194, 23, 13, "widget/page_forward_highlighted.png");
        crop_scaled(ctx, &bk, 3, 207, 23, 13, "widget/page_backward.png");
        crop_scaled(ctx, &bk, 26, 207, 23, 13, "widget/page_backward_highlighted.png");
    }

    if let Some(st_icons) = ctx.try_open_image(&format!("{TEX}gui/container/stats_icons.png"))
        && st_icons.width >= 128
        && st_icons.height >= 128
    {
        let sc = st_icons.width / 128;
        crop_sprite(ctx, &st_icons, 0, 0, 18 * sc, 18 * sc, "statistics/slot.png");
        crop_sprite(ctx, &st_icons, 0, 18 * sc, 18 * sc, 18 * sc, "statistics/header.png");
        crop_sprite(ctx, &st_icons, 18 * sc, 0, 18 * sc, 18 * sc, "statistics/sort_down.png");
        crop_sprite(ctx, &st_icons, 36 * sc, 0, 18 * sc, 18 * sc, "statistics/sort_up.png");
        crop_sprite(ctx, &st_icons, 18 * sc, 18 * sc, 18 * sc, 18 * sc, "statistics/item_crafted.png");
        crop_sprite(ctx, &st_icons, 36 * sc, 18 * sc, 18 * sc, 18 * sc, "statistics/item_used.png");
        crop_sprite(ctx, &st_icons, 54 * sc, 18 * sc, 18 * sc, 18 * sc, "statistics/block_mined.png");
        crop_sprite(ctx, &st_icons, 72 * sc, 18 * sc, 18 * sc, 18 * sc, "statistics/item_broken.png");
    }

    for piece in ["helmet", "chestplate", "leggings", "boots"] {
        let old_item_slot = format!("{TEX}item/empty_armor_slot_{piece}.png");
        if ctx.entry_set.contains(&old_item_slot) {
            ctx.copy_if_missing(&old_item_slot, format!("{TEX}gui/sprites/container/slot/{piece}.png"));
            if !is_texture_referenced(ctx.model_texture_refs, &old_item_slot) {
                ctx.result.deletions.insert(old_item_slot);
            }
        }
    }
}

fn migrate_entities(ctx: &mut TexCtx<'_>) {
    // 1. 玩家皮肤 2:1 -> 1:1 转换 + 1.19.3+ player/wide|slim 路径迁移
    for (old_rel, modern_rel) in [
        ("steve.png", "player/wide/steve.png"),
        ("alex.png", "player/slim/alex.png"),
    ] {
        let old_path = format!("{TEX}entity/{old_rel}");
        let dst_path = if ctx.profile.use_player_wide_path() {
            format!("{TEX}entity/{modern_rel}")
        } else {
            old_path.clone()
        };
        if let Some(skin) = ctx.try_open_image(&old_path) {
            if skin.width == skin.height * 2 {
                let converted = convert_skin_17_to_18(&skin);
                if ctx.profile.use_player_wide_path() {
                    ctx.put_png_if_missing(dst_path, &converted);
                    ctx.result.deletions.insert(old_path);
                } else {
                    ctx.put_png(dst_path, &converted, false);
                }
            } else if ctx.profile.use_player_wide_path() {
                ctx.copy_if_missing(&old_path, dst_path);
                ctx.result.deletions.insert(old_path);
            }
        }
    }

    // 2. pre-1.12 床贴图拼接 -> entity/bed/red.png
    if ctx.profile.upgrade_bed_to_entity()
        && !ctx.entry_set.contains(&format!("{TEX}entity/bed/red.png"))
        && let (Some(ht), Some(hs), Some(he), Some(ft), Some(fs), Some(fe)) = (
            ctx.try_open_image(&format!("{TEX}block/bed_head_top.png")),
            ctx.try_open_image(&format!("{TEX}block/bed_head_side.png")),
            ctx.try_open_image(&format!("{TEX}block/bed_head_end.png")),
            ctx.try_open_image(&format!("{TEX}block/bed_feet_top.png")),
            ctx.try_open_image(&format!("{TEX}block/bed_feet_side.png")),
            ctx.try_open_image(&format!("{TEX}block/bed_feet_end.png")),
        )
        && ht.width == hs.width
        && ht.width >= 16
    {
        let bed = assemble_bed_112(&ht, &hs, &he, &ft, &fs, &fe);
        ctx.put_png_if_missing(format!("{TEX}entity/bed/red.png"), &bed);
        for b in [
            "bed_head_top",
            "bed_head_side",
            "bed_head_end",
            "bed_feet_top",
            "bed_feet_side",
            "bed_feet_end",
        ] {
            ctx.result.deletions.insert(format!("{TEX}block/{b}.png"));
        }
    }

    // 3. >=1.15 箱子格式
    if ctx.profile.split_chest_format() {
        for ch_type in ["normal", "trapped", "ender", "christmas"] {
            let single_path = format!("{TEX}entity/chest/{ch_type}.png");
            if let Some(single_img) = ctx.try_open_image(&single_path)
                && single_img.width == single_img.height
                && single_img.width >= 64
            {
                let sc = single_img.width / 64;
                let lum_left = single_img.region_mean_luminance(14 * sc, 19 * sc, 14 * sc, 14 * sc);
                let lum_right = single_img.region_mean_luminance(28 * sc, 19 * sc, 14 * sc, 14 * sc);
                if lum_left < 10.0 && lum_right > 15.0 {
                    let converted = convert_chest_114_to_115_single(&single_img);
                    ctx.put_png(single_path, &converted, false);
                }
            }
        }

        for ch_type in ["normal", "trapped", "christmas"] {
            let dbl_path = format!("{TEX}entity/chest/{ch_type}_double.png");
            if let Some(dbl) = ctx.try_open_image(&dbl_path)
                && dbl.width == dbl.height * 2
                && dbl.width >= 128
            {
                if !ctx.entry_set.contains(&format!("{TEX}entity/chest/{ch_type}_left.png"))
                    && !ctx.entry_set.contains(&format!("{TEX}entity/chest/{ch_type}_right.png"))
                {
                    let (left, right) = convert_chest_114_to_115_double(&dbl);
                    ctx.put_png_if_missing(format!("{TEX}entity/chest/{ch_type}_left.png"), &left);
                    ctx.put_png_if_missing(format!("{TEX}entity/chest/{ch_type}_right.png"), &right);
                }
                ctx.result.deletions.insert(dbl_path);
            }
        }
    }

    // 4. >=1.13 实体路径重命名
    if ctx.profile.upgrade_pre_flattening_ids() {
        for &(old_rel, new_rel) in SIMPLE_ENTITY_RENAMES {
            let old_path = format!("{TEX}entity/{old_rel}");
            if ctx.entry_set.contains(&old_path) {
                ctx.copy_if_missing(&old_path, format!("{TEX}entity/{new_rel}"));
                ctx.result.deletions.insert(old_path);
            }
        }
    }

    // 5. >=1.21.5 农场动物变体与猪鞍装备路径
    if ctx.profile.uses_modern_animal_variants() {
        let chicken = format!("{TEX}entity/chicken.png");
        if ctx.entry_set.contains(&chicken) {
            ctx.copy_if_missing(&chicken, format!("{TEX}entity/chicken/temperate_chicken.png"));
            ctx.result.deletions.insert(chicken);
        }
        let sheep_fur = format!("{TEX}entity/sheep/sheep_fur.png");
        if ctx.entry_set.contains(&sheep_fur) {
            ctx.copy_if_missing(&sheep_fur, format!("{TEX}entity/sheep/sheep_wool.png"));
            ctx.result.deletions.insert(sheep_fur);
        }
        let pig_path = format!("{TEX}entity/pig/pig.png");
        if let Some(pig) = ctx.try_open_image(&pig_path) {
            let img = if pig.width == pig.height * 2 {
                pad_top_half_square(&pig)
            } else {
                pig
            };
            ctx.put_png_if_missing(format!("{TEX}entity/pig/temperate_pig.png"), &img);
            ctx.result.deletions.insert(pig_path);
        }
        let p_sad_path = format!("{TEX}entity/pig/pig_saddle.png");
        if let Some(p_sad) = ctx.try_open_image(&p_sad_path) {
            let img = if p_sad.width == p_sad.height * 2 {
                pad_top_half_square(&p_sad)
            } else {
                p_sad
            };
            ctx.put_png_if_missing(format!("{TEX}entity/equipment/pig_saddle/saddle.png"), &img);
            ctx.result.deletions.insert(p_sad_path);
        }

        let is_261 = ctx.profile.pack_format >= 84;
        for (old_rel, mod_rel, rec_rel) in [
            ("entity/cow/cow.png", "entity/cow/temperate_cow.png", "entity/cow/cow_temperate.png"),
            ("entity/cow/red_mooshroom.png", "entity/cow/red_mooshroom.png", "entity/cow/mooshroom_red.png"),
            ("entity/cow/brown_mooshroom.png", "entity/cow/brown_mooshroom.png", "entity/cow/mooshroom_brown.png"),
            ("entity/cow/mooshroom.png", "entity/cow/red_mooshroom.png", "entity/cow/mooshroom_red.png"),
        ] {
            let src_path = format!("{TEX}{old_rel}");
            let dst_path = format!("{TEX}{}", if is_261 { rec_rel } else { mod_rel });
            if let Some(cow) = ctx.try_open_image(&src_path) {
                if cow.width == cow.height * 2 && cow.width >= 64 && cow.width % 64 == 0 {
                    let rebuilt = pixel_rebuild::convert_animal_frame(&cow, true, true);
                    ctx.put_png(dst_path.clone(), &rebuilt, false);
                    if src_path != dst_path {
                        ctx.result.deletions.insert(src_path);
                    }
                } else if src_path != dst_path {
                    ctx.copy_if_missing(&src_path, dst_path);
                    ctx.result.deletions.insert(src_path);
                }
            }
        }
    }

    // 6. 仅当源明确为旧时代包时，清理彻底重构过 UV 模型的上古生物贴图
    if ctx.profile.pack_format >= 4 && ctx.source_pack_format.is_some_and(|s| s <= 18) {
        let bat = format!("{TEX}entity/bat.png");
        if ctx.entry_set.contains(&bat) {
            ctx.result.deletions.insert(bat.clone());
            ctx.result.dropped.push(DroppedFeature {
                feature: "pre-1.20.3 bat UV".to_string(),
                item: Some(bat),
                reason: "1.20.3 重写了蝙蝠几何与 UV，pre-1.20.3 旧贴图已放弃以回退原版。"
                    .to_string(),
            });
        }
        let pigman = format!("{TEX}entity/zombie_pigman.png");
        if ctx.entry_set.contains(&pigman) {
            ctx.result.deletions.insert(pigman.clone());
            ctx.result.dropped.push(DroppedFeature {
                feature: "zombie_pigman entity".to_string(),
                item: Some(pigman),
                reason: "1.16 起僵尸猪人重构为僵尸猪灵，已放弃旧路径贴图。".to_string(),
            });
        }
        let boat = format!("{TEX}entity/boat.png");
        if ctx.entry_set.contains(&boat) {
            ctx.result.deletions.insert(boat);
        }
        let expl = format!("{TEX}entity/explosion.png");
        if ctx.entry_set.contains(&expl) {
            ctx.result.deletions.insert(expl);
        }

        for v_old in [
            "villager/butcher.png",
            "villager/farmer.png",
            "villager/librarian.png",
            "villager/priest.png",
            "villager/smith.png",
            "zombie_villager/zombie_butcher.png",
            "zombie_villager/zombie_farmer.png",
            "zombie_villager/zombie_librarian.png",
            "zombie_villager/zombie_priest.png",
            "zombie_villager/zombie_smith.png",
        ] {
            let vp = format!("{TEX}entity/{v_old}");
            if ctx.entry_set.contains(&vp) {
                ctx.result.deletions.insert(vp);
            }
        }
    }
}

fn migrate_blocks_items_and_fonts(ctx: &mut TexCtx<'_>) {
    if ctx.profile.upgrade_pre_flattening_ids() {
        let tallgrass = format!("{TEX}block/tallgrass.png");
        if ctx.profile.rename_grass_to_short_grass && ctx.entry_set.contains(&tallgrass) {
            ctx.copy_if_missing(&tallgrass, format!("{TEX}block/short_grass.png"));
            if !is_texture_referenced(ctx.model_texture_refs, &tallgrass) {
                ctx.result.deletions.insert(tallgrass);
            }
        }

        for &(old_blk, new_blk) in PRE_FLATTENING_BLOCK_RENAMES {
            let old_path = format!("{TEX}block/{old_blk}");
            if ctx.entry_set.contains(&old_path) {
                ctx.copy_if_missing(&old_path, format!("{TEX}block/{new_blk}"));
                if old_blk.ends_with(".mcmeta")
                    || !is_texture_referenced(ctx.model_texture_refs, &old_path)
                {
                    ctx.result.deletions.insert(old_path);
                }
            }
        }

        let cmd_blk = format!("{TEX}block/command_block.png");
        if ctx.entry_set.contains(&cmd_blk) {
            for side in ["back", "front", "side"] {
                ctx.copy_if_missing(&cmd_blk, format!("{TEX}block/command_block_{side}.png"));
            }
            if !is_texture_referenced(ctx.model_texture_refs, &cmd_blk) {
                ctx.result.deletions.insert(cmd_blk);
            }
        }

        for &(old_itm, new_itm) in PRE_FLATTENING_ITEM_RENAMES {
            let old_path = format!("{TEX}item/{old_itm}");
            if ctx.entry_set.contains(&old_path) {
                ctx.copy_if_missing(&old_path, format!("{TEX}item/{new_itm}"));
                if !is_texture_referenced(ctx.model_texture_refs, &old_path) {
                    ctx.result.deletions.insert(old_path);
                }
            }
        }

        if ctx.source_pack_format.is_some_and(|s| s <= 18) {
            for obsolete_rel in [
                "block/redstone_dust_cross.png",
                "block/redstone_dust_line.png",
                "block/redstone_dust_line_overlay.png",
                "block/flower_paeonia.png",
                "block/dropper_top_vertical.png",
                "block/piston_stop_sticky.png",
                "block/leaves_acacia_opaque.png",
                "block/leaves_big_oak_opaque.png",
                "block/leaves_birch_opaque.png",
                "block/leaves_jungle_opaque.png",
                "block/leaves_oak_opaque.png",
                "block/leaves_spruce_opaque.png",
                "item/bed.png",
                "item/ruby.png",
                "item/quiver.png",
                "item/skull_creeper.png",
                "item/skull_skeleton.png",
                "item/skull_steve.png",
                "item/skull_wither.png",
                "item/skull_zombie.png",
            ] {
                let obsolete = format!("{TEX}{obsolete_rel}");
                if ctx.entry_set.contains(&obsolete)
                    && !is_texture_referenced(ctx.model_texture_refs, &obsolete)
                {
                    ctx.result.deletions.insert(obsolete);
                }
            }
        }
    }

    if ctx.profile.uses_modern_animal_variants() {
        for rel in ["item/spawn_egg.png", "item/spawn_egg_overlay.png"] {
            let egg = format!("{TEX}{rel}");
            if ctx.entry_set.contains(&egg)
                && !is_texture_referenced(ctx.model_texture_refs, &egg)
            {
                ctx.result.deletions.insert(egg);
            }
        }
    }

    let ascii_exists = ctx.entry_set.contains(&format!("{TEX}font/ascii.png"));
    for path in &ctx.entries {
        let file_name = Path::new(path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let lower_name = file_name.to_ascii_lowercase();
        if file_name.contains("OLD.png")
            || lower_name.ends_with(" - kopie.png")
            || lower_name.ends_with(" copy.png")
        {
            ctx.result.deletions.insert(path.clone());
            continue;
        }

        if let Some(paired_png) = path.strip_suffix(".mcmeta")
            && path.ends_with(".png.mcmeta")
            && !ctx.entry_set.contains(paired_png)
        {
            ctx.result.deletions.insert(path.clone());
        }

        if ctx.profile.pack_format >= 15 {
            if path.starts_with(&format!("{TEX}font/unicode_page_"))
                || path == &format!("{MC}font/glyph_sizes.bin")
                || (path.starts_with(&format!("{MC}font/"))
                    && path.ends_with(".png")
                    && ascii_exists)
                || path.starts_with(&format!("{MC}optifine/font/"))
            {
                ctx.result.deletions.insert(path.clone());
                ctx.result.migrated_count += 1;
            }
        }
    }

    let glint_ent = format!("{TEX}misc/enchanted_glint_entity.png");
    if ctx.profile.pack_format >= 55 && ctx.entry_set.contains(&glint_ent) {
        ctx.copy_if_missing(&glint_ent, format!("{TEX}misc/enchanted_glint_armor.png"));
        ctx.result.deletions.insert(glint_ent);
    }
}

fn migrate_optifine(ctx: &mut TexCtx<'_>) {
    let entries = ctx.entries.clone();
    let has_borderless_normal = entries
        .iter()
        .any(|p| p.starts_with(&format!("{MC}optifine/ctm/glass/Normal/")));
    for path in &entries {
        if !path.starts_with(&format!("{MC}optifine/ctm/")) {
            continue;
        }
        let lower = path.to_ascii_lowercase();

        if has_borderless_normal {
            let ctm_glass_root = format!("{MC}optifine/ctm/glass/");
            let is_root_legacy_tile = lower
                .strip_prefix(&ctm_glass_root)
                .is_some_and(|rest| !rest.contains('/'));
            let is_space_legacy_dir = lower.starts_with(&format!("{MC}optifine/ctm/glass "));
            if is_root_legacy_tile || is_space_legacy_dir {
                ctx.result.deletions.insert(path.clone());
                ctx.result.migrated_count += 1;
                continue;
            }
        }

        if !lower.ends_with(".properties") {
            continue;
        }
        let Ok(raw) = ctx.source.read_entry(path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&raw);
        let text_lower = text.to_ascii_lowercase();
        let has_metadata = text_lower.contains("metadata=");
        let has_match_blocks = text_lower.contains("matchblocks=");
        let has_numeric_match = NUMERIC_MATCH_BLOCKS_REGEX.is_match(&text);
        if !has_metadata && has_match_blocks && !has_numeric_match {
            continue;
        }

        let dir_orig = Path::new(path)
            .parent()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let dir_lower = dir_orig.to_ascii_lowercase();
        let mut block_expr: Option<String> = None;
        if dir_lower.ends_with("/normal") || dir_lower.ends_with("/glass") {
            block_expr = Some("minecraft:glass minecraft:glass_pane".to_string());
        } else {
            for &(suffix, mc_color) in STAINED_GLASS_COLORS {
                let short_color = suffix.replace(" glass", "");
                if dir_lower.ends_with(&format!("/{suffix}"))
                    || dir_lower.ends_with(&format!("/glass {short_color}"))
                    || dir_lower.ends_with(&format!("/{mc_color}_stained_glass"))
                {
                    block_expr = Some(format!(
                        "minecraft:{mc_color}_stained_glass minecraft:{mc_color}_stained_glass_pane"
                    ));
                    break;
                }
            }
        }
        let Some(block_expr) = block_expr else {
            continue;
        };

        let is_method_ctm = text_lower.contains("method=ctm");
        let mut kept_lines: Vec<String> = text
            .replace("\r\n", "\n")
            .split('\n')
            .filter_map(|l| {
                let ts = l.trim_start();
                let ts_low = ts.to_ascii_lowercase();
                if ts_low.starts_with("metadata=")
                    || ts_low.starts_with("matchblocks=")
                    || ts_low.starts_with("connect=")
                {
                    return None;
                }
                let tr = l.trim();
                if tr.is_empty() {
                    return None;
                }
                if is_method_ctm && tr.eq_ignore_ascii_case("tiles=0-47") {
                    Some("tiles=0-46".to_string())
                } else {
                    Some(tr.to_string())
                }
            })
            .collect();
        kept_lines.push(format!("matchBlocks={block_expr}"));
        kept_lines.push("connect=block".to_string());
        let out = kept_lines.join("\n") + "\n";
        ctx.result.replacements.insert(path.clone(), out.into_bytes());
        ctx.result.migrated_count += 1;
    }

    let has_random_entity = entries
        .iter()
        .any(|p| p.starts_with(&format!("{MC}optifine/random/entity/")));
    if !has_random_entity {
        let mob_prefix = format!("{MC}optifine/mob/");
        let mob_sky_prefix = format!("{MC}optifine/mob/sky/");
        for path in &entries {
            if !path.starts_with(&mob_prefix)
                || path.starts_with(&mob_sky_prefix)
                || !path.to_ascii_lowercase().ends_with(".png")
            {
                continue;
            }
            let rel = &path[mob_prefix.len()..];
            let dst_rel: Option<String> = if rel.starts_with("blaze") && rel.ends_with(".png") {
                Some(format!("blaze/{rel}"))
            } else if rel.starts_with("iron_golem") {
                Some(format!("iron_golem/{rel}"))
            } else if rel.starts_with("silverfish") {
                Some(format!("silverfish/{rel}"))
            } else if rel.starts_with("squid") {
                Some(format!("squid/{rel}"))
            } else if rel.starts_with("witch") {
                Some(format!("witch/{rel}"))
            } else if rel.starts_with("spider_eyes") {
                Some(rel.to_string())
            } else if rel.starts_with("chicken") {
                Some(if ctx.profile.uses_modern_animal_variants() {
                    format!("chicken/temperate_{rel}")
                } else {
                    format!("chicken/{rel}")
                })
            } else if let Some(suf) = rel.strip_prefix("pig/pig") {
                if ctx.profile.uses_modern_animal_variants()
                    && let Some(pig_var) = ctx.try_open_image(path)
                {
                    let img = if pig_var.width == pig_var.height * 2 {
                        pad_top_half_square(&pig_var)
                    } else {
                        pig_var
                    };
                    ctx.put_png_if_missing(
                        format!("{MC}optifine/random/entity/pig/temperate_pig{suf}"),
                        &img,
                    );
                    None
                } else {
                    Some(rel.to_string())
                }
            } else if rel.starts_with("creeper/")
                || rel.starts_with("enderman/")
                || rel.starts_with("ghast/")
                || rel.starts_with("skeleton/")
                || rel.starts_with("slime/")
                || rel.starts_with("spider/")
                || rel.starts_with("wolf/")
                || rel.starts_with("zombie/")
            {
                Some(rel.to_string())
            } else {
                None
            };

            if let Some(d) = dst_rel {
                ctx.copy_if_missing(path, format!("{MC}optifine/random/entity/{d}"));
            }
        }
    }
}

fn is_texture_referenced(refs: &HashSet<String>, full_png_path: &str) -> bool {
    refs.contains(full_png_path)
}

fn next_power_of_two(v: usize) -> usize {
    let mut p = 1usize;
    while p < v && p < 4096 {
        p <<= 1;
    }
    p
}

pub fn pad_top_half_square(src: &RgbaImage) -> RgbaImage {
    let mut out_img = RgbaImage::new(src.width, src.width).unwrap();
    out_img.paste(src, 0, 0, false);
    out_img
}

pub fn convert_skin_17_to_18(src: &RgbaImage) -> RgbaImage {
    let sc = (src.width / 64).max(1);
    let mut out_img = RgbaImage::new(64 * sc, 64 * sc).unwrap();
    out_img.paste(src, 0, 0, false);

    let copy_box_flip_h = |out: &mut RgbaImage, sx: usize, sy: usize, sw: usize, sh: usize, dx: usize, dy: usize| {
        let patch = src.crop(sx * sc, sy * sc, sw * sc, sh * sc).flip_horizontal();
        out.paste(&patch, dx * sc, dy * sc, false);
    };

    copy_box_flip_h(&mut out_img, 4, 16, 4, 4, 20, 48);
    copy_box_flip_h(&mut out_img, 8, 16, 4, 4, 24, 48);
    for (fx, dx) in [(0usize, 24usize), (4, 20), (8, 16), (12, 28)] {
        copy_box_flip_h(&mut out_img, fx, 20, 4, 12, dx, 52);
    }

    copy_box_flip_h(&mut out_img, 44, 16, 4, 4, 36, 48);
    copy_box_flip_h(&mut out_img, 48, 16, 4, 4, 40, 48);
    for (fx, dx) in [(40usize, 40usize), (44, 36), (48, 32), (52, 44)] {
        copy_box_flip_h(&mut out_img, fx, 20, 4, 12, dx, 52);
    }

    out_img
}

pub fn assemble_bed_112(
    ht: &RgbaImage,
    hs: &RgbaImage,
    he: &RgbaImage,
    ft: &RgbaImage,
    fs: &RgbaImage,
    fe: &RgbaImage,
) -> RgbaImage {
    let sc = (ht.width / 16).max(1);
    let mut out_img = RgbaImage::new(64 * sc, 64 * sc).unwrap();

    out_img.paste(&ht.rotate_90_ccw(), 6 * sc, 6 * sc, false);
    out_img.paste(&ft.rotate_90_ccw(), 6 * sc, 28 * sc, false);

    let hs_strip = hs.crop(0, 7 * sc, 16 * sc, 6 * sc);
    out_img.paste(&hs_strip.rotate_90_ccw(), 0, 6 * sc, false);
    out_img.paste(&hs_strip.flip_horizontal().rotate_90_cw(), 22 * sc, 6 * sc, false);

    let fs_strip = fs.crop(0, 7 * sc, 16 * sc, 6 * sc);
    out_img.paste(&fs_strip.rotate_90_ccw(), 0, 28 * sc, false);
    out_img.paste(&fs_strip.flip_horizontal().rotate_90_cw(), 22 * sc, 28 * sc, false);

    out_img.paste(&he.crop(0, 7 * sc, 16 * sc, 6 * sc).flip_vertical(), 6 * sc, 0, false);
    out_img.paste(&fe.crop(0, 7 * sc, 16 * sc, 6 * sc).flip_vertical(), 6 * sc, 22 * sc, false);

    let wood_col = he.get_pixel(0, 12 * sc);
    out_img.fill_rect(28 * sc, 6 * sc, 16 * sc, 16 * sc, wood_col);
    out_img.fill_rect(28 * sc, 28 * sc, 16 * sc, 16 * sc, wood_col);

    let leg_h = he.crop(0, 13 * sc, 3 * sc, 3 * sc);
    let mut leg_f = RgbaImage::new(3 * sc, 3 * sc).unwrap();
    leg_f.paste(&fe.crop(0, 14 * sc, 3 * sc, sc), 0, 0, false);
    leg_f.paste(&fe.crop(0, 14 * sc, 3 * sc, 2 * sc), 0, sc, false);

    let leg_ys = [0usize, 6, 12, 18];
    for (i, &ly_base) in leg_ys.iter().enumerate() {
        let lp = if i < 2 { &leg_h } else { &leg_f };
        let ly = ly_base * sc;
        for lx in (0..=9).step_by(3) {
            out_img.paste(lp, (50 + lx) * sc, ly + 3 * sc, false);
        }
        out_img.paste(lp, 53 * sc, ly, false);
        out_img.paste(lp, 56 * sc, ly, false);
    }

    out_img
}

pub fn convert_chest_114_to_115_single(src: &RgbaImage) -> RgbaImage {
    let sc = (src.width / 64).max(1);
    let mut out_img = RgbaImage::new(src.width, src.height).unwrap();

    let put = |out: &mut RgbaImage,
               sx: usize,
               sy: usize,
               sw: usize,
               sh: usize,
               dx: usize,
               dy: usize,
               flip_v: bool,
               flip_h: bool| {
        let mut patch = src.crop(sx * sc, sy * sc, sw * sc, sh * sc);
        if flip_v {
            patch = patch.flip_vertical();
        }
        if flip_h {
            patch = patch.flip_horizontal();
        }
        out.paste(&patch, dx * sc, dy * sc, false);
    };

    put(&mut out_img, 0, 0, 6, 1, 0, 0, false, false);
    put(&mut out_img, 0, 1, 6, 4, 0, 1, true, false);

    put(&mut out_img, 14, 0, 14, 14, 28, 0, true, false);
    put(&mut out_img, 28, 0, 14, 14, 14, 0, true, false);
    put(&mut out_img, 0, 14, 14, 5, 0, 14, true, true);
    put(&mut out_img, 42, 14, 14, 5, 14, 14, true, true);
    put(&mut out_img, 28, 14, 14, 5, 28, 14, true, true);
    put(&mut out_img, 14, 14, 14, 5, 42, 14, true, true);

    put(&mut out_img, 14, 19, 14, 14, 28, 19, true, false);
    put(&mut out_img, 28, 19, 14, 14, 14, 19, true, false);
    put(&mut out_img, 0, 33, 14, 10, 0, 33, true, true);
    put(&mut out_img, 42, 33, 14, 10, 14, 33, true, true);
    put(&mut out_img, 28, 33, 14, 10, 28, 33, true, true);
    put(&mut out_img, 14, 33, 14, 10, 42, 33, true, true);

    out_img
}

pub fn convert_chest_114_to_115_double(src: &RgbaImage) -> (RgbaImage, RgbaImage) {
    let sc = (src.width / 128).max(1);
    let mut left = RgbaImage::new(64 * sc, 64 * sc).unwrap();
    let mut right = RgbaImage::new(64 * sc, 64 * sc).unwrap();

    let put = |target: &mut RgbaImage,
               sx: usize,
               sy: usize,
               sw: usize,
               sh: usize,
               dx: usize,
               dy: usize,
               flip_v: bool,
               flip_h: bool| {
        let mut patch = src.crop(sx * sc, sy * sc, sw * sc, sh * sc);
        if flip_v {
            patch = patch.flip_vertical();
        }
        if flip_h {
            patch = patch.flip_horizontal();
        }
        target.paste(&patch, dx * sc, dy * sc, false);
    };

    let lock_has_back = src.get_pixel(4 * sc, 2 * sc).3 > 0;

    // Left half
    put(&mut left, 0, 0, 2, 1, 0, 0, false, false);
    put(&mut left, 2, 0, 2, 1, 2, 0, false, false);
    put(&mut left, 0, 1, 2, 4, 0, 1, true, false);
    put(&mut left, if lock_has_back { 3 } else { 1 }, 1, 2, 4, 2, 1, true, false);
    put(&mut left, 14, 0, 15, 14, 29, 0, true, false);
    put(&mut left, 44, 0, 15, 14, 14, 0, true, false);
    put(&mut left, 0, 14, 14, 5, 0, 14, true, true);
    put(&mut left, 73, 14, 15, 5, 14, 14, true, true);
    put(&mut left, 14, 14, 15, 5, 43, 14, true, true);
    put(&mut left, 14, 19, 15, 14, 29, 19, true, false);
    put(&mut left, 44, 19, 15, 14, 14, 19, true, false);
    put(&mut left, 0, 33, 14, 10, 0, 33, true, true);
    put(&mut left, 73, 33, 15, 10, 14, 33, true, true);
    put(&mut left, 14, 33, 15, 10, 43, 33, true, true);

    // Right half
    put(&mut right, 0, 0, 2, 1, 0, 0, false, false);
    put(&mut right, 2, 0, 2, 1, 2, 0, false, false);
    put(&mut right, 1, 1, 2, 4, 0, 1, true, false);
    put(&mut right, if lock_has_back { 4 } else { 2 }, 1, 2, 4, 2, 1, true, false);
    put(&mut right, 29, 0, 15, 14, 29, 0, true, false);
    put(&mut right, 59, 0, 15, 14, 14, 0, true, false);
    put(&mut right, 58, 14, 15, 5, 14, 14, true, true);
    put(&mut right, 44, 14, 14, 5, 29, 14, true, true);
    put(&mut right, 29, 14, 15, 5, 43, 14, true, true);
    put(&mut right, 29, 19, 15, 14, 29, 19, true, false);
    put(&mut right, 59, 19, 15, 14, 14, 19, true, false);
    put(&mut right, 58, 33, 15, 10, 14, 33, true, true);
    put(&mut right, 44, 33, 14, 10, 29, 33, true, true);
    put(&mut right, 29, 33, 15, 10, 43, 33, true, true);

    (left, right)
}
