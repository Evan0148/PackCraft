use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde_json::{Map, Value};

use crate::error::CancellationToken;
use crate::imaging::RgbaImage;
use crate::io::PackWorkspace;
use crate::resources::PackAssetCatalog;

// ============= 1.21.5+ 牛/哞菇口鼻 3D UV 像素投影与双向转换 =============

/// 1.21.5+ 将 64x32 旧牛/猪/哞菇贴图按原像素坐标扩展到 64x64（不拉伸画布），
/// 并为牛/哞菇投影构建新增的 6x3x1 口鼻立体 UV 块。`to_modern=false` 时压缩回 64x32。
/// 支持整张动画长图（与可选 `.png.mcmeta`）。
pub fn convert_animal_sheet(
    src: &RgbaImage,
    to_modern: bool,
    has_muzzle: bool,
    mut mcmeta: Option<&mut Map<String, Value>>,
) -> Option<RgbaImage> {
    let w = src.width;
    if w < 64 || w % 64 != 0 {
        return None;
    }

    let explicit_h = mcmeta
        .as_ref()
        .and_then(|m| m.get("animation"))
        .and_then(|a| a.get("height"))
        .and_then(|v| v.as_u64())
        .map(|v| v as usize);
    let frame_h = explicit_h.unwrap_or(src.height);
    if frame_h == 0 || frame_h > src.height || src.height % frame_h != 0 {
        return None;
    }
    if frame_h != w && frame_h != w / 2 {
        return None;
    }

    let target_frame_h = if to_modern { w } else { w / 2 };
    if frame_h == target_frame_h {
        return None;
    }

    let count = src.height / frame_h;
    let mut out_img = RgbaImage::new(w, target_frame_h * count).ok()?;
    for idx in 0..count {
        let src_frame = src.crop(0, idx * frame_h, w, frame_h);
        let dst_frame = convert_animal_frame(&src_frame, to_modern, has_muzzle);
        out_img.paste(&dst_frame, 0, idx * target_frame_h, false);
    }
    if let Some(meta) = mcmeta.as_deref_mut()
        && let Some(Value::Object(anim_obj)) = meta.get_mut("animation")
        && anim_obj.contains_key("height")
    {
        anim_obj.insert("height".to_string(), Value::from(target_frame_h));
    }
    Some(out_img)
}

pub fn convert_animal_frame(src: &RgbaImage, to_modern: bool, has_muzzle: bool) -> RgbaImage {
    let scale = src.width / 64;
    let out_h = (if to_modern { 64 } else { 32 }) * scale;
    let mut out_img = RgbaImage::new(src.width, out_h).unwrap();
    let copy_h = src.height.min(out_img.height);
    let top = src.crop(0, 0, src.width, copy_h);
    out_img.paste(&top, 0, 0, false);

    if has_muzzle {
        if to_modern {
            // 6x3x1 口鼻在 UV (1,33)，把旧头部正面的 (7,11)..(13,14) 投影至前/后、左/右、上/下六个面
            for y in 0..3 * scale {
                for x in 0..6 * scale {
                    let pixel = src.get_pixel(7 * scale + x, 11 * scale + y);
                    out_img.set_pixel_rgba(2 * scale + x, 34 * scale + y, pixel);
                    out_img.set_pixel_rgba(9 * scale + x, 34 * scale + y, pixel);
                }
                for x in 0..scale {
                    out_img.set_pixel_rgba(scale + x, 34 * scale + y, src.get_pixel(7 * scale, 11 * scale + y));
                    out_img.set_pixel_rgba(8 * scale + x, 34 * scale + y, src.get_pixel(13 * scale - 1, 11 * scale + y));
                }
            }
            for y in 0..scale {
                for x in 0..6 * scale {
                    out_img.set_pixel_rgba(2 * scale + x, 33 * scale + y, src.get_pixel(7 * scale + x, 11 * scale));
                    out_img.set_pixel_rgba(8 * scale + x, 33 * scale + y, src.get_pixel(7 * scale + x, 14 * scale - 1));
                }
            }
        } else {
            let muzzle_face = src.crop(2 * scale, 34 * scale, 6 * scale, 3 * scale);
            out_img.paste(&muzzle_face, 7 * scale, 11 * scale, false);
        }
    }
    out_img
}

pub fn migrate_all(
    ws: &mut PackWorkspace<'_>,
    source_format: i32,
    target_format: i32,
    warnings: &mut Vec<String>,
    ct: &CancellationToken,
) {
    migrate_animals(ws, source_format, target_format, warnings, ct);
    migrate_boats_and_patterns(ws, source_format, target_format, warnings, ct);
    migrate_downgrade_rebuilds(ws, source_format, target_format, warnings, ct);
    migrate_versioned_entity_and_trim_paths(ws, source_format, target_format, ct);
    migrate_creative_tabs_and_gui(ws, source_format, target_format, warnings, ct);
    migrate_legacy_unicode_fonts(ws, source_format, target_format, warnings, ct);
}

struct AnimalFamily {
    legacy: &'static [&'static str],
    modern: &'static str,
    recent: &'static str,
    muzzle: bool,
}

impl AnimalFamily {
    fn pick_name(&self, fmt: i32) -> &'static str {
        if fmt >= 84 {
            self.recent
        } else if fmt >= 55 {
            self.modern
        } else if fmt >= 4 && self.legacy.len() > 1 {
            self.legacy[1]
        } else {
            self.legacy[0]
        }
    }
}

fn migrate_animals(
    ws: &mut PackWorkspace<'_>,
    source_format: i32,
    target_format: i32,
    warnings: &mut Vec<String>,
    ct: &CancellationToken,
) {
    if source_format < 55 && target_format < 55 {
        return;
    }
    const TEX_ENT: &str = "assets/minecraft/textures/entity/";
    const FAMILIES: &[AnimalFamily] = &[
        AnimalFamily {
            legacy: &["pig/pig"],
            modern: "pig/temperate_pig",
            recent: "pig/pig_temperate",
            muzzle: false,
        },
        AnimalFamily {
            legacy: &["cow/cow"],
            modern: "cow/temperate_cow",
            recent: "cow/cow_temperate",
            muzzle: true,
        },
        AnimalFamily {
            legacy: &["cow/mooshroom", "cow/red_mooshroom"],
            modern: "cow/red_mooshroom",
            recent: "cow/mooshroom_red",
            muzzle: true,
        },
        AnimalFamily {
            legacy: &["cow/brown_mooshroom"],
            modern: "cow/brown_mooshroom",
            recent: "cow/mooshroom_brown",
            muzzle: true,
        },
        AnimalFamily {
            legacy: &["pig/pig_saddle"],
            modern: "equipment/pig_saddle/saddle",
            recent: "equipment/pig_saddle/saddle",
            muzzle: false,
        },
    ];

    let mut converted_count = 0usize;
    for fam in FAMILIES {
        if ct.is_cancelled() {
            return;
        }
        let cem_model = if fam.legacy[0].contains("mooshroom") {
            "mooshroom"
        } else if fam.legacy[0].starts_with("pig/") {
            "pig"
        } else {
            "cow"
        };
        if ws.exists(&format!("assets/minecraft/optifine/cem/{cem_model}.jem"))
            || ws.exists(&format!("assets/minecraft/mcpatcher/cem/{cem_model}.jem"))
        {
            continue;
        }

        let tgt_base = fam.pick_name(target_format);
        let src_pref = fam.pick_name(source_format);

        for suffix in ["", "_e", "_n", "_s"] {
            let out_path = format!("{TEX_ENT}{tgt_base}{suffix}.png");
            let mut candidates = vec![tgt_base, src_pref];
            candidates.extend_from_slice(fam.legacy);
            candidates.push(fam.modern);
            candidates.push(fam.recent);

            let mut seen = HashSet::new();
            let mut in_path = None;
            for c in candidates {
                if !seen.insert(c) {
                    continue;
                }
                let p = format!("{TEX_ENT}{c}{suffix}.png");
                if ws.exists(&p) {
                    in_path = Some(p);
                    break;
                }
            }
            let Some(in_path) = in_path else {
                continue;
            };
            let Some(img) = ws.try_open_image(&in_path) else {
                continue;
            };

            let meta_path = format!("{in_path}.mcmeta");
            let mut meta_obj = if ws.exists(&meta_path) {
                ws.try_parse_json(&meta_path).and_then(|v| v.as_object().cloned())
            } else {
                None
            };
            let to_modern = target_format >= 55;
            let rebuilt = if fam.legacy[0] != "pig/pig_saddle" {
                convert_animal_sheet(&img, to_modern, fam.muzzle, meta_obj.as_mut())
            } else {
                None
            };
            let changed_file = in_path != out_path;

            if rebuilt.is_some() || changed_file {
                if let Some(ref r_img) = rebuilt {
                    ws.write_png(&out_path, r_img, true);
                } else if !ws.exists(&out_path) {
                    ws.copy(&in_path, &out_path, true);
                }

                if let Some(ref meta) = meta_obj {
                    ws.write_json(&format!("{out_path}.mcmeta"), &Value::Object(meta.clone()), true, true);
                } else if ws.exists(&meta_path) && in_path != out_path {
                    ws.copy(&meta_path, &format!("{out_path}.mcmeta"), true);
                }

                if changed_file && (target_format >= 55 || source_format >= 55) {
                    ws.delete(&in_path, true);
                    if ws.exists(&meta_path) {
                        ws.delete(&meta_path, true);
                    }
                }
                converted_count += 1;
            }
        }
    }
    if converted_count > 0 {
        warnings.push(format!(
            "动物贴图 UV 与版本命名：处理 {converted_count} 张动物/鞍具贴图（含 1.21.5+ 牛口鼻 3D 像素投影与 26.x temperate 命名）。"
        ));
    }
}

// ============= 1.9 船与桨 UV 拆分/还原、1.15 旗帜盾牌掩码、龙翼底面 =============

fn migrate_boats_and_patterns(
    ws: &mut PackWorkspace<'_>,
    source_format: i32,
    target_format: i32,
    warnings: &mut Vec<String>,
    ct: &CancellationToken,
) {
    const TEX: &str = "assets/minecraft/textures/entity/";
    let woods = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak"];

    // 1.8 boat.png -> 1.9+ boat/*.png
    let boat_png = format!("{TEX}boat.png");
    if target_format >= 2 && ws.exists(&boat_png) {
        if let Some(old_boat) = ws.try_open_image(&boat_png)
            && old_boat.width % 64 == 0
            && old_boat.height * 2 == old_boat.width
        {
            let modern_boat = convert_boat_18_to_19(&old_boat);
            for wood in woods {
                for dst in [format!("{TEX}boat/{wood}.png"), format!("{TEX}boat/boat_{wood}.png")] {
                    if !ws.exists(&dst) {
                        ws.write_png(&dst, &modern_boat, true);
                    }
                }
            }
            ws.delete(&boat_png, true);
            warnings.push("船贴图升级：1.8 boat.png 已按 1.9+ UV 重建船体并补齐木桨。".to_string());
        }
    } else if target_format < 2 && source_format >= 2 && !ws.exists(&boat_png) {
        let oak_path = [format!("{TEX}boat/oak.png"), format!("{TEX}boat/boat_oak.png")]
            .into_iter()
            .find(|p| ws.exists(p));
        if let Some(oak_p) = oak_path
            && let Some(mod_boat) = ws.try_open_image(&oak_p)
            && mod_boat.width >= 128
            && mod_boat.width % 128 == 0
            && mod_boat.height * 2 == mod_boat.width
        {
            let scale = mod_boat.width / 128;
            let mut leg = RgbaImage::new(64 * scale, 32 * scale).unwrap();
            reproject_box(&mod_boat, &mut leg, (0, 0, 28, 16, 3), (0, 8, 24, 16, 4), scale);
            reproject_box(&mod_boat, &mut leg, (0, 35, 28, 6, 2), (0, 0, 20, 6, 2), scale);
            ws.write_png(&boat_png, &leg, true);
            warnings.push("船贴图降级：从橡木船反向重建 1.8.9 boat.png UV。".to_string());
        }
    }

    // boat_wood.png -> wood.png (>=1.13)
    if target_format >= 4 {
        for wood in woods {
            let old = format!("{TEX}boat/boat_{wood}.png");
            let modern = format!("{TEX}boat/{wood}.png");
            if ws.exists(&old) && !ws.exists(&modern) {
                ws.copy(&old, &modern, true);
            }
        }
        for (old, modern) in [
            ("iron_golem.png", "iron_golem/iron_golem.png"),
            ("endercrystal/endercrystal.png", "end_crystal/end_crystal.png"),
        ] {
            let op = format!("{TEX}{old}");
            let np = format!("{TEX}{modern}");
            if ws.exists(&op) && !ws.exists(&np) {
                ws.copy(&op, &np, true);
            }
        }
    }

    // >=26.1 minecart / banner_base 目录化及降级恢复
    if target_format >= 84 && source_format < 84 {
        for (old_rel, new_rel) in [
            ("minecart.png", "minecart/minecart.png"),
            ("banner_base.png", "banner/banner_base.png"),
        ] {
            let op = format!("{TEX}{old_rel}");
            let np = format!("{TEX}{new_rel}");
            if ws.exists(&op) && !ws.exists(&np) {
                ws.copy(&op, &np, true);
            }
        }
    } else if target_format < 84 && source_format >= 84 {
        for (old_rel, new_rel) in [
            ("minecart.png", "minecart/minecart.png"),
            ("banner_base.png", "banner/banner_base.png"),
        ] {
            let op = format!("{TEX}{old_rel}");
            let np = format!("{TEX}{new_rel}");
            if ws.exists(&np) && !ws.exists(&op) {
                ws.copy(&np, &op, true);
            }
        }
    }

    // 1.15 旗帜/盾牌图案透明度掩码 <-> Alpha 通道 & 末影龙翼底面清理
    if (source_format < 5 && target_format >= 5) || (target_format < 5 && source_format >= 5) {
        let reverse = target_format < 5;
        for family in ["banner", "shield"] {
            let base_img = ws.try_open_image(&format!("{TEX}{family}_base.png"));
            let dir = format!("{TEX}{family}/");
            for pat_path in ws.list_files(Some(&dir), Some(".png")) {
                if ct.is_cancelled() {
                    return;
                }
                if pat_path.ends_with("banner_base.png") {
                    continue;
                }
                let Some(pat_img) = ws.try_open_image(&pat_path) else {
                    continue;
                };
                if pat_img.width < 64 || pat_img.width % 64 != 0 {
                    continue;
                }
                let converted = convert_alpha_pattern(
                    &pat_img,
                    base_img.as_ref(),
                    family == "shield",
                    reverse,
                );
                ws.write_png(&pat_path, &converted, true);
            }
        }
        if !reverse {
            for d in ["dragon.png", "dragon_exploding.png"] {
                let d_path = format!("{TEX}enderdragon/{d}");
                if let Some(mut dragon) = ws.try_open_image(&d_path)
                    && dragon.width >= 256
                {
                    let sc = dragon.width / 256;
                    if dragon.height > 88 * sc {
                        let fill_h = (112 * sc).min(dragon.height - 88 * sc);
                        dragon.fill_rect(56 * sc, 88 * sc, 56 * sc, fill_h, (0, 0, 0, 0));
                        ws.write_png(&d_path, &dragon, true);
                    }
                }
            }
        }
    }
}

pub fn convert_boat_18_to_19(src: &RgbaImage) -> RgbaImage {
    let scale = src.width / 64;
    let mut out_img = RgbaImage::new(128 * scale, 64 * scale).unwrap();
    reproject_box(src, &mut out_img, (0, 8, 24, 16, 4), (0, 0, 28, 16, 3), scale);
    for n in [
        (0, 19, 18, 6, 2),
        (0, 27, 16, 6, 2),
        (0, 35, 28, 6, 2),
        (0, 43, 28, 6, 2),
    ] {
        reproject_box(src, &mut out_img, (0, 0, 20, 6, 2), n, scale);
    }
    for y in [0usize, 20] {
        reproject_box(src, &mut out_img, (0, 0, 20, 6, 2), (62, y, 2, 2, 18), scale);
        reproject_box(src, &mut out_img, (0, 0, 20, 6, 2), (62, y, 1, 6, 7), scale);
    }
    out_img
}

fn reproject_box(
    src: &RgbaImage,
    dst: &mut RgbaImage,
    old_box: (usize, usize, usize, usize, usize),
    new_box: (usize, usize, usize, usize, usize),
    scale: usize,
) {
    let o = box_regions(old_box.0, old_box.1, old_box.2, old_box.3, old_box.4);
    let n = box_regions(new_box.0, new_box.1, new_box.2, new_box.3, new_box.4);
    for i in 0..6 {
        let patch = src
            .crop(o[i].0 * scale, o[i].1 * scale, o[i].2 * scale, o[i].3 * scale)
            .resize_nearest(n[i].2 * scale, n[i].3 * scale);
        dst.paste(&patch, n[i].0 * scale, n[i].1 * scale, false);
    }
}

fn box_regions(u: usize, v: usize, x: usize, y: usize, z: usize) -> [(usize, usize, usize, usize); 6] {
    [
        (u + z, v, x, z),
        (u + z + x, v, x, z),
        (u, v + z, z, y),
        (u + z, v + z, x, y),
        (u + z + x, v + z, z, y),
        (u + z + x + z, v + z, x, y),
    ]
}

pub fn convert_alpha_pattern(
    pattern: &RgbaImage,
    base_img: Option<&RgbaImage>,
    is_shield: bool,
    reverse: bool,
) -> RgbaImage {
    let scale = pattern.width / 64;
    let mut out_img = RgbaImage::new(pattern.width, pattern.height).unwrap();
    let (rx, ry, rw, rh) = if is_shield {
        (2, 2, 12, 22)
    } else {
        (0, 0, 42, 41)
    };
    let max_y = (rh * scale).min(pattern.height);
    let max_x = (rw * scale).min(pattern.width);
    for y in (ry * scale)..max_y {
        for x in (rx * scale)..max_x {
            let p = pattern.get_pixel(x, y);
            if reverse {
                out_img.set_pixel(x, y, p.3, p.3, p.3, 255);
            } else {
                let rgb = if let Some(b) = base_img {
                    let bx = (x * b.width) / pattern.width;
                    let by = (y * b.height) / pattern.height;
                    b.get_pixel(bx, by)
                } else {
                    (255, 255, 255, 255)
                };
                let alpha = ((p.0 as u16 * p.3 as u16) / 255) as u8;
                out_img.set_pixel(x, y, rgb.0, rgb.1, rgb.2, alpha);
            }
        }
    }
    out_img
}

// ============= 高->低反向降级：胸箱、月相拼合、天体 =============

fn migrate_downgrade_rebuilds(
    ws: &mut PackWorkspace<'_>,
    source_format: i32,
    target_format: i32,
    warnings: &mut Vec<String>,
    _ct: &CancellationToken,
) {
    if source_format < 5 || target_format >= source_format {
        return;
    }
    const TEX: &str = "assets/minecraft/textures/";

    // <1.15 箱子降级（基于 chest-regions.json 精准逐区域逆向映射）
    if target_format < 5
        && let Some(cr_bytes) = PackAssetCatalog::try_read_catalog_bytes("chest-regions.json")
        && let Ok(regions) = serde_json::from_slice::<HashMap<String, Vec<Vec<i32>>>>(cr_bytes)
    {
        for name in ["normal", "trapped", "christmas", "ender"] {
            let single_path = format!("{TEX}entity/chest/{name}.png");
            if let Some(single_img) = ws.try_open_image(&single_path)
                && single_img.height >= 64
                && single_img.height % 64 == 0
                && single_img.width == single_img.height
                && let Some(r_single) = regions.get("single")
            {
                let rebuilt = apply_chest_regions(&single_img, r_single, true, true);
                ws.write_png(&single_path, &rebuilt, true);
            }
            if name != "ender" {
                let left_path = format!("{TEX}entity/chest/{name}_left.png");
                let right_path = format!("{TEX}entity/chest/{name}_right.png");
                if let (Some(l_img), Some(r_img)) = (ws.try_open_image(&left_path), ws.try_open_image(&right_path))
                    && l_img.width == r_img.width
                    && l_img.height == r_img.height
                    && let (Some(r_left), Some(r_right)) = (regions.get("left"), regions.get("right"))
                {
                    let mut a = apply_chest_regions(&l_img, r_left, false, true);
                    let b = apply_chest_regions(&r_img, r_right, false, true);
                    for y in 0..b.height {
                        for x in 0..b.width {
                            let px = b.get_pixel(x, y);
                            if px.3 > 0 {
                                a.set_pixel_rgba(x, y, px);
                            }
                        }
                    }
                    ws.write_png(&format!("{TEX}entity/chest/{name}_double.png"), &a, true);
                }
            }
        }
    }

    // <1.21.11 月相反向拼合
    if target_format < 75 && !ws.exists(&format!("{TEX}environment/moon_phases.png")) {
        let names = [
            "full_moon",
            "waning_gibbous",
            "third_quarter",
            "waning_crescent",
            "new_moon",
            "waxing_crescent",
            "first_quarter",
            "waxing_gibbous",
        ];
        let imgs: Vec<Option<RgbaImage>> = names
            .iter()
            .map(|n| ws.try_open_image(&format!("{TEX}environment/celestial/moon/{n}.png")))
            .collect();
        if let Some(Some(first)) = imgs.first()
            && imgs
                .iter()
                .all(|i| i.as_ref().is_some_and(|x| x.width == first.width && x.height == first.height))
        {
            let w = first.width;
            let h = first.height;
            let mut atlas = RgbaImage::new(w * 4, h * 2).unwrap();
            for (i, img_opt) in imgs.iter().enumerate() {
                if let Some(img) = img_opt {
                    atlas.paste(img, (i % 4) * w, (i / 4) * h, false);
                }
            }
            ws.write_png(&format!("{TEX}environment/moon_phases.png"), &atlas, true);
            warnings.push("月相降级：已将 8 张独立 celestial/moon 贴图拼合回 environment/moon_phases.png。".to_string());
        }
        let sun_cel = format!("{TEX}environment/celestial/sun.png");
        let sun_old = format!("{TEX}environment/sun.png");
        if ws.exists(&sun_cel) && !ws.exists(&sun_old) {
            ws.copy(&sun_cel, &sun_old, true);
        }
    }
}

fn apply_chest_regions(
    src: &RgbaImage,
    recipes: &[Vec<i32>],
    single: bool,
    reverse: bool,
) -> RgbaImage {
    let scale = src.height / 64;
    let out_width = if reverse && !single { 128 * scale } else { 64 * scale };
    let mut dst = RgbaImage::new(out_width, 64 * scale).unwrap();
    for r in recipes {
        if r.len() < 9 {
            continue;
        }
        let (sx, sy, dx, dy, w, h, fx, fy) = (
            r[0] as usize,
            r[1] as usize,
            r[2] as usize,
            r[3] as usize,
            r[4] as usize,
            r[5] as usize,
            r[7],
            r[8],
        );
        for y in 0..h * scale {
            for x in 0..w * scale {
                let rx = sx * scale + if fx == 1 { w * scale - 1 - x } else { x };
                let ry = sy * scale + if fy == 1 { h * scale - 1 - y } else { y };
                if reverse {
                    dst.set_pixel_rgba(rx, ry, src.get_pixel(dx * scale + x, dy * scale + y));
                } else {
                    dst.set_pixel_rgba(dx * scale + x, dy * scale + y, src.get_pixel(rx, ry));
                }
            }
        }
    }
    dst
}

// ============= 1.21.2+ 鞘翅/马铠/羊驼纹饰/盔甲纹饰图集路径双向迁移 =============

fn migrate_versioned_entity_and_trim_paths(
    ws: &mut PackWorkspace<'_>,
    source_format: i32,
    target_format: i32,
    _ct: &CancellationToken,
) {
    const TEX: &str = "assets/minecraft/textures/";
    let mut pairs: Vec<(i32, String, String)> = vec![
        (42, "entity/elytra".to_string(), "entity/equipment/wings/elytra".to_string()),
        (55, "entity/strider/strider_saddle".to_string(), "entity/equipment/strider_saddle/saddle".to_string()),
    ];
    for mat in ["leather", "iron", "gold", "diamond"] {
        pairs.push((
            42,
            format!("entity/horse/armor/horse_armor_{mat}"),
            format!("entity/equipment/horse_body/{mat}"),
        ));
    }
    for col in [
        "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
        "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black", "trader_llama",
    ] {
        pairs.push((
            42,
            format!("entity/llama/decor/{col}"),
            format!("entity/equipment/llama_body/{col}"),
        ));
    }

    let mut trim_names = HashSet::new();
    for f in ws.list_files(Some(&format!("{TEX}trims/")), Some(".png")) {
        let mut stem = Path::new(&f)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        if let Some(stripped) = stem.strip_suffix("_leggings") {
            stem = stripped.to_string();
        }
        if !stem.is_empty() {
            trim_names.insert(stem);
        }
    }
    for t in trim_names {
        pairs.push((
            42,
            format!("trims/models/armor/{t}"),
            format!("trims/entity/humanoid/{t}"),
        ));
        pairs.push((
            42,
            format!("trims/models/armor/{t}_leggings"),
            format!("trims/entity/humanoid_leggings/{t}"),
        ));
    }

    for (boundary, old_rel, new_rel) in pairs {
        let (from, to) = if source_format < boundary && target_format >= boundary {
            (old_rel, new_rel)
        } else if source_format >= boundary && target_format < boundary {
            (new_rel, old_rel)
        } else {
            continue;
        };

        let from_png = format!("{TEX}{from}.png");
        let to_png = format!("{TEX}{to}.png");
        if ws.exists(&from_png) && !ws.exists(&to_png) {
            ws.copy(&from_png, &to_png, true);
            let from_meta = format!("{from_png}.mcmeta");
            let to_meta = format!("{to_png}.mcmeta");
            if ws.exists(&from_meta) && !ws.exists(&to_meta) {
                ws.copy(&from_meta, &to_meta, true);
            }
        }
    }

    if (source_format < 42 && target_format >= 42) || (source_format >= 42 && target_format < 42) {
        const TRIM_ATLAS: &str = "assets/minecraft/atlases/armor_trims.json";
        if let Some(mut atlas_node) = ws.try_parse_json(TRIM_ATLAS)
            && rewrite_armor_trim_refs(&mut atlas_node, target_format >= 42)
        {
            ws.write_json(TRIM_ATLAS, &atlas_node, true, true);
        }
    }
}

fn rewrite_armor_trim_refs(node: &mut Value, upgrade: bool) -> bool {
    let mut changed = false;
    match node {
        Value::Object(obj) => {
            let keys: Vec<String> = obj.keys().cloned().collect();
            for k in keys {
                if let Some(raw) = obj.get(&k).and_then(|v| v.as_str()).map(str::to_string) {
                    let colon = raw.find(':');
                    let ns = colon.map(|i| &raw[..i]).unwrap_or("minecraft");
                    let name = colon.map(|i| &raw[i + 1..]).unwrap_or(raw.as_str());
                    if ns != "minecraft" {
                        continue;
                    }
                    let mapped = if upgrade && let Some(leaf) = name.strip_prefix("trims/models/armor/") {
                        if let Some(base) = leaf.strip_suffix("_leggings") {
                            Some(format!("trims/entity/humanoid_leggings/{base}"))
                        } else {
                            Some(format!("trims/entity/humanoid/{leaf}"))
                        }
                    } else if !upgrade && let Some(base) = name.strip_prefix("trims/entity/humanoid/") {
                        Some(format!("trims/models/armor/{base}"))
                    } else if !upgrade && let Some(base) = name.strip_prefix("trims/entity/humanoid_leggings/") {
                        Some(format!("trims/models/armor/{base}_leggings"))
                    } else {
                        None
                    };
                    if let Some(m) = mapped {
                        obj.insert(k, Value::String(format!("{ns}:{m}")));
                        changed = true;
                    }
                } else if let Some(child) = obj.get_mut(&k) {
                    changed |= rewrite_armor_trim_refs(child, upgrade);
                }
            }
        }
        Value::Array(arr) => {
            for item in arr {
                changed |= rewrite_armor_trim_refs(item, upgrade);
            }
        }
        _ => {}
    }
    changed
}

// ============= 创造背包 6<->7 列标签页重建、背包槽位移动、1.18 窄效果边框 =============

fn migrate_creative_tabs_and_gui(
    ws: &mut PackWorkspace<'_>,
    source_format: i32,
    target_format: i32,
    warnings: &mut Vec<String>,
    _ct: &CancellationToken,
) {
    const TEX: &str = "assets/minecraft/textures/";

    // 1. >=1.18 (pack_format >= 8) 自动用 120x32 效果面板切九宫格生成 32x32 窄列表边框
    if source_format < 8 && target_format >= 8 {
        let inv_path = format!("{TEX}gui/container/inventory.png");
        if let Some(mut inv) = ws.try_open_image(&inv_path)
            && inv.width >= 256
            && inv.width % 256 == 0
        {
            let sc = inv.width / 256;
            if inv.height >= 230 * sc {
                let old_panel = inv.crop(0, 166 * sc, 120 * sc, 32 * sc);
                let narrow = old_panel.nine_slice(32 * sc, 32 * sc, 2 * sc);
                inv.paste(&narrow, 0, 198 * sc, false);
                ws.write_png(&inv_path, &inv, true);
            }
        }
    }

    // 2. 创造模式物品栏 tabs 6<->7 列
    let sprites_dir = format!("{TEX}gui/sprites/container/creative_inventory/");
    let tabs_atlas_path = format!("{TEX}gui/container/creative_inventory/tabs.png");
    let has_tabs_atlas = ws.exists(&tabs_atlas_path);
    let mut provided_tabs: HashMap<String, RgbaImage> = HashMap::new();
    for side in ["top", "bottom"] {
        for state in ["unselected", "selected"] {
            for idx in 1..=7 {
                let key = format!("tab_{side}_{state}_{idx}");
                if let Some(ti) = ws.try_open_image(&format!("{sprites_dir}{key}.png")) {
                    provided_tabs.insert(key, ti);
                }
            }
        }
    }

    let rows = [
        ("top", "unselected", 0usize),
        ("top", "selected", 32),
        ("bottom", "unselected", 64),
        ("bottom", "selected", 96),
    ];

    if target_format >= 12 && source_format < target_format && (has_tabs_atlas || !provided_tabs.is_empty()) {
        let mut atlas = ws.try_open_image(&tabs_atlas_path);
        if let Some(ref a) = atlas
            && a.width > 0
            && a.width < 256
        {
            let new_h = (a.height * 256 / a.width).max(1);
            atlas = Some(a.resize_nearest(256, new_h));
        }

        let scale = atlas
            .as_ref()
            .map(|a| a.width / 256)
            .or_else(|| provided_tabs.values().map(|i| (i.height / 32).max(1)).next())
            .unwrap_or(0);
        if scale > 0
            && atlas
                .as_ref()
                .is_none_or(|a| a.width % 256 == 0 && a.height >= 128 * scale)
        {
            let src_cols = if source_format < 12 { 6 } else { 7 };
            let src_width = if source_format < 12 { 28 } else { 26 };
            let mut rebuilt_atlas = atlas
                .clone()
                .unwrap_or_else(|| RgbaImage::new(256 * scale, 256 * scale).unwrap());
            let mut count = 0usize;

            for (side, state, y) in rows {
                for idx in 1..=7 {
                    let key = format!("tab_{side}_{state}_{idx}");
                    let out_path = format!("{sprites_dir}{key}.png");
                    if target_format >= 18 && provided_tabs.contains_key(&key) {
                        continue;
                    }
                    let Some(ref a) = atlas else {
                        continue;
                    };
                    if source_format >= 18 {
                        continue;
                    }

                    let col = if idx == 7 {
                        src_cols - 1
                    } else {
                        (idx - 1).min(src_cols - 2)
                    };
                    let tile = a
                        .crop(col * src_width * scale, y * scale, src_width * scale, 32 * scale)
                        .nine_slice(26 * scale, 32 * scale, 2 * scale);
                    if target_format >= 18 {
                        ws.write_png(&out_path, &tile, true);
                    } else if source_format < 12 {
                        rebuilt_atlas.paste(&tile, (idx - 1) * 26 * scale, y * scale, false);
                    }
                    count += 1;
                }
            }
            if target_format < 18 && source_format < 12 && count > 0 {
                rebuilt_atlas.fill_rect(182 * scale, 0, (232 - 182) * scale, 128 * scale, (0, 0, 0, 0));
                ws.write_png(&tabs_atlas_path, &rebuilt_atlas, true);
            }
            if count > 0 {
                warnings.push(format!(
                    "创造背包升级：按真实列宽重排 {count} 个创造标签页（适配 7 列 26px 与独立精灵）。"
                ));
            }
        }
    } else if target_format < 12 && (has_tabs_atlas || !provided_tabs.is_empty()) {
        if provided_tabs.is_empty()
            && let Some(atlas) = ws.try_open_image(&tabs_atlas_path)
            && atlas.width >= 256
            && atlas.width % 256 == 0
        {
            let sc = atlas.width / 256;
            if atlas.height >= 128 * sc {
                for (side, state, y) in rows {
                    for i in 1..=7 {
                        provided_tabs.insert(
                            format!("tab_{side}_{state}_{i}"),
                            atlas.crop((i - 1) * 26 * sc, y * sc, 26 * sc, 32 * sc),
                        );
                    }
                }
                provided_tabs.insert("scroller".to_string(), atlas.crop(232 * sc, 0, 12 * sc, 15 * sc));
                provided_tabs.insert(
                    "scroller_disabled".to_string(),
                    atlas.crop(244 * sc, 0, 12 * sc, 15 * sc),
                );
            }
        }
        if !provided_tabs.is_empty() {
            let sc = provided_tabs
                .values()
                .map(|i| (i.height / 32).max(1))
                .max()
                .unwrap_or(1)
                .max(1);
            let mut out_atlas = RgbaImage::new(256 * sc, 256 * sc).unwrap();
            for (side, state, y) in rows {
                for col in 0..6 {
                    let idx = if col == 5 { 7 } else { col + 1 };
                    let t = provided_tabs
                        .get(&format!("tab_{side}_{state}_{idx}"))
                        .or_else(|| provided_tabs.get(&format!("tab_{side}_{state}_1")));
                    if let Some(img) = t {
                        let unit = img
                            .resize_nearest(26 * sc, 32 * sc)
                            .nine_slice(28 * sc, 32 * sc, 2 * sc);
                        out_atlas.paste(&unit, col * 28 * sc, y * sc, false);
                    }
                }
            }
            if let Some(s1) = provided_tabs.get("scroller") {
                out_atlas.paste(&s1.resize_nearest(12 * sc, 15 * sc), 232 * sc, 0, false);
            }
            if let Some(s2) = provided_tabs.get("scroller_disabled") {
                out_atlas.paste(&s2.resize_nearest(12 * sc, 15 * sc), 244 * sc, 0, false);
            }
            ws.write_png(&tabs_atlas_path, &out_atlas, true);
        }
    }
}

// ============= <1.20 legacy_unicode -> 16x16 bitmap providers =============

fn migrate_legacy_unicode_fonts(
    ws: &mut PackWorkspace<'_>,
    source_format: i32,
    target_format: i32,
    warnings: &mut Vec<String>,
    ct: &CancellationToken,
) {
    if source_format >= 15 || target_format < 15 {
        return;
    }
    const FONT_TEX_PREFIX: &str = "assets/minecraft/textures/font/unicode_page_";
    let mut pages: Vec<Value> = Vec::new();

    let mut page_paths = ws.list_files(Some(FONT_TEX_PREFIX), Some(".png"));
    page_paths.sort();
    for path in page_paths {
        if ct.is_cancelled() {
            return;
        }
        let name = Path::new(&path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let Some(hex) = name
            .strip_prefix("unicode_page_")
            .and_then(|s| s.strip_suffix(".png"))
        else {
            continue;
        };
        let Ok(page) = u32::from_str_radix(hex, 16) else {
            continue;
        };
        if page >= 256 {
            continue;
        }
        let Some(img) = ws.try_open_image(&path) else {
            continue;
        };
        if img.width % 16 != 0 || img.height % 16 != 0 {
            continue;
        }

        let mut chars = Vec::with_capacity(16);
        for row in 0..16 {
            let mut line = String::with_capacity(16);
            for col in 0..16 {
                let cp = page * 256 + row * 16 + col;
                let ch = char::from_u32(cp).unwrap_or('\0');
                line.push(if ch.is_control() { '\0' } else { ch });
            }
            chars.push(Value::String(line));
        }

        let mut provider = Map::new();
        provider.insert("type".to_string(), Value::String("bitmap".to_string()));
        provider.insert("file".to_string(), Value::String(format!("minecraft:font/{name}")));
        provider.insert("height".to_string(), Value::from(8));
        provider.insert("ascent".to_string(), Value::from(7));
        provider.insert("chars".to_string(), Value::Array(chars));
        pages.push(Value::Object(provider));
    }

    if pages.is_empty() {
        return;
    }

    let make_unifont_ref = || {
        let mut m = Map::new();
        m.insert("type".to_string(), Value::String("reference".to_string()));
        m.insert("id".to_string(), Value::String("minecraft:include/unifont".to_string()));
        Value::Object(m)
    };

    for font_json in ws.list_files(Some("assets/minecraft/font/"), Some(".json")) {
        let Some(Value::Object(mut f_obj)) = ws.try_parse_json(&font_json) else {
            continue;
        };
        let Some(Value::Array(providers)) = f_obj.get("providers") else {
            continue;
        };
        let has_legacy_unicode = providers.iter().any(|p| {
            matches!(
                p.get("type").and_then(|v| v.as_str()),
                Some("legacy_unicode" | "minecraft:legacy_unicode")
            )
        });
        if !has_legacy_unicode {
            continue;
        }

        let mut converted = Vec::new();
        for p in providers {
            if matches!(
                p.get("type").and_then(|v| v.as_str()),
                Some("legacy_unicode" | "minecraft:legacy_unicode")
            ) {
                converted.extend(pages.iter().cloned());
                converted.push(make_unifont_ref());
            } else {
                converted.push(p.clone());
            }
        }
        f_obj.insert("providers".to_string(), Value::Array(converted));
        ws.write_json(&font_json, &Value::Object(f_obj), true, true);
        let fname = Path::new(&font_json)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&font_json);
        warnings.push(format!(
            "字体 {fname}：已将 legacy_unicode 页转为 {} 个 16×16 bitmap provider。",
            pages.len()
        ));
    }

    const UNIFORM_PATH: &str = "assets/minecraft/font/uniform.json";
    if !ws.exists(UNIFORM_PATH) {
        let mut arr = pages;
        arr.push(make_unifont_ref());
        let mut root = Map::new();
        root.insert("providers".to_string(), Value::Array(arr));
        ws.write_json(UNIFORM_PATH, &Value::Object(root), true, true);
    }
}
