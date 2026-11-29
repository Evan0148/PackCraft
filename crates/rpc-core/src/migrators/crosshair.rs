use regex::Regex;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::OnceLock;

use crate::contracts::{CrosshairCustomOptions, CrosshairGeneratorSpec, CrosshairStyle};
use crate::error::{RpcError, RpcResult};
use crate::imaging::RgbaImage;
use crate::io::{PackSourceFactory, PackWorkspace};
use crate::migrators::{glint_and_line, rainbow};
use crate::resources::PackAssetCatalog;
use crate::target_profile::TargetProfile;

#[derive(Debug, Clone, serde::Serialize)]
pub struct BuiltinPreset {
    pub id: String,
    pub name: String,
    pub bundle_path: String,
}

pub fn builtin_presets() -> &'static Vec<BuiltinPreset> {
    static PRESETS: OnceLock<Vec<BuiltinPreset>> = OnceLock::new();
    PRESETS.get_or_init(load_builtin_list)
}

pub fn load_builtin_image(preset: &BuiltinPreset) -> RpcResult<RgbaImage> {
    let bytes = PackAssetCatalog::read_bundle_bytes(&preset.bundle_path)?;
    let (img, _, _) = RgbaImage::try_decode(bytes).ok_or_else(|| {
        RpcError::InvalidOperation(format!("内置准星贴图损坏：{}", preset.bundle_path))
    })?;
    Ok(remove_black_background(&img))
}

pub fn generate(spec: &CrosshairGeneratorSpec) -> RgbaImage {
    let radius = spec.length.clamp(1, 7);
    let width = spec.thickness.clamp(1, 3);
    let gap = spec.gap.clamp(0, 4);
    let color = glint_and_line::try_parse_hex_color(Some(&spec.color_hex)).unwrap_or((255, 255, 255));

    let mut img = RgbaImage::new(15, 15).unwrap();
    for y in 0..15i32 {
        for x in 0..15i32 {
            let dx = x - 7;
            let dy = y - 7;
            let inside = match spec.style {
                CrosshairStyle::Cross => {
                    (is_within_thickness(dx, width) && dy.abs() >= gap && dy.abs() < gap + radius)
                        || (is_within_thickness(dy, width)
                            && dx.abs() >= gap
                            && dx.abs() < gap + radius)
                }
                CrosshairStyle::Dot => dx * dx + dy * dy <= (radius - 1) * (radius - 1),
                CrosshairStyle::Ring => {
                    let dist = ((dx * dx + dy * dy) as f64).sqrt();
                    dist <= radius as f64 && dist >= (radius - width).max(0) as f64
                }
                CrosshairStyle::Diamond => {
                    let manh = dx.abs() + dy.abs();
                    manh <= radius && manh > radius - width
                }
            };
            if inside {
                img.set_pixel(x as usize, y as usize, color.0, color.1, color.2, 255);
            }
        }
    }

    if spec.outline {
        let shape = img.clone();
        for y in 0..15i32 {
            for x in 0..15i32 {
                if shape.get_pixel(x as usize, y as usize).3 > 0 {
                    continue;
                }
                let mut has_neighbor = false;
                for oy in -1..=1 {
                    for ox in -1..=1 {
                        let px = x + ox;
                        let py = y + oy;
                        if (0..15).contains(&px)
                            && (0..15).contains(&py)
                            && shape.get_pixel(px as usize, py as usize).3 > 0
                        {
                            has_neighbor = true;
                            break;
                        }
                    }
                    if has_neighbor {
                        break;
                    }
                }
                if has_neighbor {
                    img.set_pixel(x as usize, y as usize, 0, 0, 0, 255);
                }
            }
        }
    }

    img
}

pub fn from_canvas_pixels(rgba_bytes: &[u8], size: usize) -> RpcResult<RgbaImage> {
    let side = if size == 30 { 30 } else { 15 };
    if rgba_bytes.len() != side * side * 4 {
        return Err(RpcError::InvalidOperation(format!(
            "准星画布像素长度不匹配（预期 {} 字节，实际 {}）。",
            side * side * 4,
            rgba_bytes.len()
        )));
    }
    RgbaImage::from_pixels(side, side, rgba_bytes.to_vec())
}

pub fn import_from_file_or_pack(input_path: &str) -> RpcResult<RgbaImage> {
    let p = Path::new(input_path);
    if p.is_file()
        && p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
    {
        let bytes = std::fs::read(p)?;
        let (decoded, _, _) = RgbaImage::try_decode(&bytes)
            .ok_or_else(|| RpcError::InvalidOperation(format!("无法解码准星图片：{input_path}")))?;
        let is_atlas = p
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("icons.png"));
        return normalize(&decoded, is_atlas, true);
    }

    let source = PackSourceFactory::open(p)?;
    let mut candidates: Vec<(i32, String, bool)> = Vec::new();
    for e in source.entries() {
        let lower = e.path.to_ascii_lowercase();
        if lower.starts_with("rpc/") || lower.contains("/rpc/") {
            continue;
        }
        if lower == "assets/minecraft/textures/gui/sprites/hud/crosshair.png"
            || lower.ends_with("/assets/minecraft/textures/gui/sprites/hud/crosshair.png")
        {
            candidates.push((0, e.path, false));
        } else if lower == "assets/minecraft/textures/gui/icons.png"
            || lower.ends_with("/assets/minecraft/textures/gui/icons.png")
        {
            candidates.push((1, e.path, true));
        } else if lower == "gui/icons.png" || lower.ends_with("/gui/icons.png") {
            candidates.push((2, e.path, true));
        } else if lower.ends_with(".png") {
            let fname = lower.rsplit('/').next().unwrap_or("");
            if fname.starts_with("crosshair")
                || lower
                    .split('/')
                    .any(|seg| seg == "crosshair" || seg == "crosshairs")
            {
                candidates.push((3, e.path, false));
            }
        }
    }

    candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    for (_, path, is_atlas) in candidates {
        if let Ok(raw) = source.read_entry(&path)
            && let Some((img, _, _)) = RgbaImage::try_decode(&raw)
        {
            return normalize(&img, is_atlas, true);
        }
    }

    Err(RpcError::InvalidOperation(format!(
        "未在输入路径中发现有效准星：{input_path}"
    )))
}

pub fn remove_black_background(image: &RgbaImage) -> RgbaImage {
    let mut copy = image.clone();
    let mut border = 0u64;
    let mut black = 0u64;
    for y in 0..copy.height {
        for x in 0..copy.width {
            if x == 0 || y == 0 || x + 1 == copy.width || y + 1 == copy.height {
                border += 1;
                let (r, g, b, a) = copy.get_pixel(x, y);
                if a > 0 && r.max(g).max(b) <= 2 {
                    black += 1;
                }
            }
        }
    }
    if border > 0 && black * 4 >= border * 3 {
        for px in copy.pixels.chunks_exact_mut(4) {
            if px[0].max(px[1]).max(px[2]) <= 2 {
                px.fill(0);
            }
        }
    }
    copy
}

pub fn apply(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    opts: Option<&CrosshairCustomOptions>,
    warnings: &mut Vec<String>,
) -> RpcResult<usize> {
    let Some(opts) = opts else {
        return Ok(0);
    };
    let mut changed = 0usize;
    let mut crosshair_img: Option<RgbaImage> = None;
    let mut label = String::new();

    if let Some(bid) = opts.builtin_id.as_deref().filter(|s| !s.trim().is_empty()) {
        if let Some(preset) = builtin_presets()
            .iter()
            .find(|p| p.id.eq_ignore_ascii_case(bid) || p.name.eq_ignore_ascii_case(bid))
        {
            crosshair_img = Some(load_builtin_image(preset)?);
            label = preset.name.clone();
        } else {
            warnings.push(format!("未找到内置准星预设：{bid}"));
        }
    } else if let Some(src_path) = opts.source_file_path.as_deref().filter(|s| !s.trim().is_empty()) {
        crosshair_img = Some(import_from_file_or_pack(src_path)?);
        label = Path::new(src_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("custom")
            .to_string();
    } else if let Some(pixels) = opts.custom_rgba_pixels.as_ref().filter(|p| !p.is_empty()) {
        crosshair_img = Some(from_canvas_pixels(pixels, opts.canvas_size)?);
        label = "自绘准星".to_string();
    } else if let Some(gen_spec) = &opts.generator {
        crosshair_img = Some(generate(gen_spec));
        label = format!("参数绘制 ({:?})", gen_spec.style);
    }

    if let Some(img) = crosshair_img {
        let tile = normalize(&img, false, false)?;
        rainbow::clear_crosshair_animation(ws);

        if target.pack_format >= 18 {
            let sprite_path = "assets/minecraft/textures/gui/sprites/hud/crosshair.png";
            ws.write_png(sprite_path, &tile, true);
            let mcmeta = format!("{sprite_path}.mcmeta");
            if ws.exists(&mcmeta) {
                ws.delete(&mcmeta, true);
            }
        } else {
            let icons_path = "assets/minecraft/textures/gui/icons.png";
            let native_bytes = PackAssetCatalog::read_bundle_bytes("crosshair/legacy-icons.png")?;
            let atlas_src = if ws.exists(icons_path) {
                ws.read_bytes(icons_path)?
            } else {
                native_bytes.to_vec()
            };
            let (mut atlas, _, _) = RgbaImage::try_decode(&atlas_src).ok_or_else(|| {
                RpcError::InvalidOperation("无法解析目标 HUD 图集 icons.png".to_string())
            })?;
            if atlas.width % 256 != 0 || atlas.height < atlas.width {
                return Err(RpcError::InvalidOperation(
                    "目标 HUD 图集 icons.png 必须为 256 基准方形。".to_string(),
                ));
            }
            let scale = (atlas.width / 256).max((tile.width / 15).min(16));
            if atlas.width != 256 * scale {
                atlas = atlas.resize_nearest(256 * scale, atlas.height * 256 * scale / atlas.width);
            }
            let scaled_tile = tile.resize_nearest(15 * scale, 15 * scale);
            atlas.fill_rect(0, 0, 16 * scale, 16 * scale, (0, 0, 0, 0));
            atlas.paste(&scaled_tile, 0, 0, false);
            ws.write_png(icons_path, &atlas, true);
        }

        changed += 1;
        warnings.push(format!(
            "自定义准星：{label}，已适配目标 {} 布局。",
            if target.pack_format >= 18 {
                "独立精灵"
            } else {
                "HUD 图集"
            }
        ));

        if opts.rainbow {
            rainbow::apply_crosshair(ws, target, warnings);
            warnings.push("准星动态彩色：已启用六秒循环彩虹渐变。".to_string());
        }
    } else if opts.rainbow {
        rainbow::apply_crosshair(ws, target, warnings);
        changed += 1;
    }

    if let Some(show_indicator) = opts.attack_indicator {
        changed += glint_and_line::apply_attack_indicator(ws, target, show_indicator, warnings);
    }

    Ok(changed)
}

fn normalize(image: &RgbaImage, is_atlas: bool, remove_background: bool) -> RpcResult<RgbaImage> {
    let mut img = if is_atlas {
        if image.width < 256 || image.width % 256 != 0 || image.height < image.width {
            return Err(RpcError::InvalidOperation(
                "旧版 icons.png 需要使用 256 基准方形图集。".to_string(),
            ));
        }
        let size = 15 * (image.width / 256);
        image.crop(0, 0, size, size)
    } else if image.height > image.width && image.height % image.width == 0 {
        image.crop(0, 0, image.width, image.width)
    } else {
        image.clone()
    };

    if remove_background {
        img = remove_black_background(&img);
    }

    if !img.pixels.chunks_exact(4).any(|p| p[3] > 0) {
        return Err(RpcError::InvalidOperation("准星区域完全透明。".to_string()));
    }

    let max_dim = img.width.max(img.height);
    let mult = ((max_dim + 14) / 15).clamp(1, 64);
    let side = mult * 15;
    let mut out_img = RgbaImage::new(side, side)?;
    let tw = (img.width * side / max_dim).max(1);
    let th = (img.height * side / max_dim).max(1);
    let tile = img.resize_nearest(tw, th);
    out_img.paste(&tile, (side - tw) / 2, (side - th) / 2, false);
    Ok(out_img)
}

fn is_within_thickness(v: i32, width: i32) -> bool {
    v >= -(width / 2) && v < (width + 1) / 2
}

fn load_builtin_list() -> Vec<BuiltinPreset> {
    let mut list = Vec::new();
    if let Some(bytes) = PackAssetCatalog::try_read_bundle_bytes("crosshair/builtins/catalog.rs") {
        let text = String::from_utf8_lossy(bytes);
        let re = Regex::new(r#"\("([0-9a-f]+)",\s*"([^"]+)",\s*include_bytes!\("([^"]+)"\)\)"#)
            .unwrap();
        for cap in re.captures_iter(&text) {
            list.push(BuiltinPreset {
                id: cap[1].to_string(),
                name: cap[2].to_string(),
                bundle_path: format!("crosshair/builtins/{}", &cap[3]),
            });
        }
    }
    if list.is_empty() {
        let mut paths: Vec<&str> = PackAssetCatalog::list_bundle_paths("crosshair/builtins/")
            .into_iter()
            .filter(|p| p.to_ascii_lowercase().ends_with(".png"))
            .collect();
        paths.sort();
        for p in paths {
            let name = Path::new(p)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("preset")
                .to_string();
            let data = PackAssetCatalog::read_bundle_bytes(p).unwrap_or(&[]);
            let hash = format!("{:x}", Sha256::digest(data));
            list.push(BuiltinPreset {
                id: hash,
                name,
                bundle_path: p.to_string(),
            });
        }
    }
    list
}
