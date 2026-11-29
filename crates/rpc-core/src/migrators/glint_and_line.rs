use regex::Regex;
use serde_json::{Value, json};
use std::collections::HashMap;

use crate::contracts::{GlintCustomOptions, LineCustomOptions};
use crate::imaging::RgbaImage;
use crate::io::PackWorkspace;
use crate::migrators::rainbow;
use crate::resources::PackAssetCatalog;
use crate::target_profile::TargetProfile;

const LEGACY_GLINT_NAME: &str = "enchanted_item_glint";
const MODERN_GLINT_NAMES: [&str; 3] = [
    "enchanted_glint_item",
    "enchanted_glint_entity",
    "enchanted_glint_armor",
];
const LEGACY_TINT: (f64, f64, f64) = (128.0 / 255.0, 64.0 / 255.0, 204.0 / 255.0);
pub const VANILLA_GLINT_COLOR: (u8, u8, u8) = (128, 64, 204);

pub const MIN_LINE_WIDTH: f64 = 0.5;
pub const MAX_LINE_WIDTH: f64 = 8.0;

const ATTACK_INDICATOR_REGIONS: [(&str, usize, usize, usize, usize); 5] = [
    ("crosshair_attack_indicator_background", 36, 94, 16, 4),
    ("crosshair_attack_indicator_progress", 52, 94, 16, 4),
    ("crosshair_attack_indicator_full", 68, 94, 16, 16),
    ("hotbar_attack_indicator_background", 0, 94, 18, 18),
    ("hotbar_attack_indicator_progress", 18, 94, 18, 18),
];

pub fn try_parse_hex_color(raw: Option<&str>) -> Option<(u8, u8, u8)> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    let hex = raw.strip_prefix('#').unwrap_or(raw);
    if hex.len() == 3 {
        let r = u8::from_str_radix(&hex[0..1], 16).ok()?;
        let g = u8::from_str_radix(&hex[1..2], 16).ok()?;
        let b = u8::from_str_radix(&hex[2..3], 16).ok()?;
        return Some((r * 17, g * 17, b * 17));
    }
    if hex.len() == 6 {
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        return Some((r, g, b));
    }
    None
}

pub fn format_hex(color: (u8, u8, u8)) -> String {
    format!("#{:02X}{:02X}{:02X}", color.0, color.1, color.2)
}

pub fn apply_glint(
    ws: &mut PackWorkspace<'_>,
    source_format: i32,
    target_format: i32,
    opts: Option<&GlintCustomOptions>,
    warnings: &mut Vec<String>,
) -> usize {
    let Some(opts) = opts else {
        return 0;
    };
    if opts.rainbow {
        return apply_rainbow_glint(ws, source_format, target_format, warnings);
    }

    let target_color = if opts.restore_vanilla {
        Some(VANILLA_GLINT_COLOR)
    } else if let Some(hex) = opts.color_hex.as_deref().filter(|s| !s.trim().is_empty()) {
        match try_parse_hex_color(Some(hex)) {
            Some(c) => Some(c),
            None => {
                warnings.push(format!("附魔光效颜色格式无效（应为 #RRGGBB）：{hex}"));
                return 0;
            }
        }
    } else {
        None
    };

    if target_color.is_none() {
        return 0;
    }
    migrate_glint_internal(ws, source_format, target_format, target_color, warnings)
}

fn apply_rainbow_glint(
    ws: &mut PackWorkspace<'_>,
    source_format: i32,
    target_format: i32,
    warnings: &mut Vec<String>,
) -> usize {
    migrate_glint_internal(
        ws,
        source_format,
        target_format,
        Some((255, 255, 255)),
        warnings,
    );
    let names: &[&str] = if target_format < 13 {
        &[LEGACY_GLINT_NAME]
    } else {
        &MODERN_GLINT_NAMES
    };
    let patterns_dir = "rpc/glint-patterns";
    let mut state_json = ws
        .try_parse_json(&format!("{patterns_dir}/state.json"))
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let mut outputs = state_json
        .get("outputs")
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();

    let mut changed = 0usize;
    for &name in names {
        let Some(pattern_img) = ws.try_open_image(&format!("{patterns_dir}/{name}.png")) else {
            continue;
        };
        let mut output = pattern_img.clone();
        let w = output.width;
        let h = output.height;
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) * 4;
                let (cr, cg, cb) =
                    rainbow::color_at_phase(x as f64 / w as f64 + y as f64 / h as f64);
                let level = output.pixels[idx]
                    .max(output.pixels[idx + 1])
                    .max(output.pixels[idx + 2]) as f64
                    / 255.0;
                output.pixels[idx] = (cr as f64 * level).round() as u8;
                output.pixels[idx + 1] = (cg as f64 * level).round() as u8;
                output.pixels[idx + 2] = (cb as f64 * level).round() as u8;
            }
        }
        if target_format < 5 {
            output = compensate_legacy_glint(&output);
        }
        ws.write_png(
            &format!("assets/minecraft/textures/misc/{name}.png"),
            &output,
            true,
        );
        outputs.insert(name.to_string(), Value::String(fingerprint(&output)));
        changed += 1;
    }

    state_json.insert("outputs".to_string(), Value::Object(outputs));
    ws.write_json(
        &format!("{patterns_dir}/state.json"),
        &Value::Object(state_json),
        true,
        true,
    );
    warnings.push("附魔动态彩色：已生成流光彩虹渐变，保留原图案透明度；1.15 以下旧版紫色染色会影响最终亮度。".to_string());
    changed
}

fn migrate_glint_internal(
    ws: &mut PackWorkspace<'_>,
    source_format: i32,
    target_format: i32,
    color: Option<(u8, u8, u8)>,
    warnings: &mut Vec<String>,
) -> usize {
    let dir = "assets/minecraft/textures/misc";
    let mut textures: HashMap<String, (RgbaImage, Option<String>)> = HashMap::new();
    for &name in &[
        LEGACY_GLINT_NAME,
        MODERN_GLINT_NAMES[0],
        MODERN_GLINT_NAMES[1],
        MODERN_GLINT_NAMES[2],
    ] {
        let path = format!("{dir}/{name}.png");
        let Some(img) = ws.try_open_image(&path) else {
            continue;
        };
        let meta_path = format!("{path}.mcmeta");
        let mcmeta = if ws.exists(&meta_path) {
            ws.read_text(&meta_path).ok()
        } else {
            None
        };
        textures.insert(name.to_string(), (img, mcmeta));
    }

    if textures.is_empty() && color.is_none() {
        return 0;
    }

    let fallback = build_wave_glint_template();
    let patterns_dir = "rpc/glint-patterns";
    let mut prev_outputs: HashMap<String, String> = HashMap::new();
    if let Some(prev_state) = ws.try_parse_json(&format!("{patterns_dir}/state.json"))
        && let Some(prev_map) = prev_state.get("outputs").and_then(|v| v.as_object())
    {
        for (k, v) in prev_map {
            if let Some(s) = v.as_str() {
                prev_outputs.insert(k.clone(), s.to_string());
            }
        }
    }

    let mut next_outputs = serde_json::Map::new();
    let names: &[&str] = if target_format < 13 {
        &[LEGACY_GLINT_NAME]
    } else {
        &MODERN_GLINT_NAMES
    };
    let mut changed = 0usize;

    for &name in names {
        let selected = select_glint_texture(&textures, name, source_format);
        let base_img = selected
            .as_ref()
            .map(|(img, _)| img)
            .unwrap_or(&fallback);

        let output = if let Some(c) = color {
            let orig = resolve_original_glint_pattern(ws, patterns_dir, &prev_outputs, name, base_img);
            ws.write_png(&format!("{patterns_dir}/{name}.png"), &orig, false);
            let out = recolor_glint(&orig, c, target_format);
            next_outputs.insert(name.to_string(), Value::String(fingerprint(&out)));
            out
        } else if source_format < 5 && target_format >= 5 {
            let already_colored = name != LEGACY_GLINT_NAME
                && textures.get(name).is_some_and(|own| {
                    textures
                        .get(LEGACY_GLINT_NAME)
                        .is_none_or(|leg| own.0.pixels != leg.0.pixels)
                });
            if already_colored {
                base_img.clone()
            } else {
                bake_legacy_glint(base_img)
            }
        } else if source_format >= 5 && target_format < 5 {
            compensate_legacy_glint(base_img)
        } else {
            base_img.clone()
        };

        let path = format!("{dir}/{name}.png");
        let same_img = textures.get(name).is_some_and(|(existing, _)| {
            existing.width == output.width
                && existing.height == output.height
                && existing.pixels == output.pixels
        });
        if !same_img {
            ws.write_png(&path, &output, true);
            changed += 1;
        }

        let meta_path = format!("{path}.mcmeta");
        if let Some((_, Some(mc))) = &selected {
            ws.write_text(&meta_path, mc, true);
        } else if ws.exists(&meta_path) {
            ws.delete(&meta_path, true);
        }
    }

    if let Some(col) = color {
        ws.write_json(
            &format!("{patterns_dir}/state.json"),
            &json!({ "outputs": Value::Object(next_outputs) }),
            true,
            true,
        );
        let label = if col == VANILLA_GLINT_COLOR {
            "原版紫色".to_string()
        } else {
            format_hex(col)
        };
        warnings.push(format!(
            "附魔光效：已应用 {label}，保留图案、透明度与流动动画。"
        ));
    } else if changed > 0 {
        warnings.push(format!("附魔光效：已适配 {changed} 张目标版本光效纹理。"));
    }

    changed
}

fn select_glint_texture<'a>(
    textures: &'a HashMap<String, (RgbaImage, Option<String>)>,
    name: &str,
    source_format: i32,
) -> Option<&'a (RgbaImage, Option<String>)> {
    if source_format < 13 {
        if name != LEGACY_GLINT_NAME
            && let Some(r) = textures.get(name)
        {
            return Some(r);
        }
        if let Some(r) = textures.get(LEGACY_GLINT_NAME) {
            return Some(r);
        }
        for &m in &MODERN_GLINT_NAMES {
            if let Some(r) = textures.get(m) {
                return Some(r);
            }
        }
    } else {
        let order: [&str; 3] = match name {
            "enchanted_glint_armor" => [
                MODERN_GLINT_NAMES[2],
                MODERN_GLINT_NAMES[1],
                MODERN_GLINT_NAMES[0],
            ],
            "enchanted_glint_entity" => [
                MODERN_GLINT_NAMES[1],
                MODERN_GLINT_NAMES[2],
                MODERN_GLINT_NAMES[0],
            ],
            _ => MODERN_GLINT_NAMES,
        };
        for &m in &order {
            if let Some(r) = textures.get(m) {
                return Some(r);
            }
        }
        if let Some(r) = textures.get(LEGACY_GLINT_NAME) {
            return Some(r);
        }
    }
    None
}

fn resolve_original_glint_pattern(
    ws: &PackWorkspace<'_>,
    patterns_dir: &str,
    outputs: &HashMap<String, String>,
    name: &str,
    current: &RgbaImage,
) -> RgbaImage {
    let fp = fingerprint(current);
    for &cand in &[
        name,
        LEGACY_GLINT_NAME,
        MODERN_GLINT_NAMES[0],
        MODERN_GLINT_NAMES[1],
        MODERN_GLINT_NAMES[2],
    ] {
        if outputs.get(cand).is_some_and(|saved| saved == &fp)
            && let Some(orig) = ws.try_open_image(&format!("{patterns_dir}/{cand}.png"))
            && orig.width == current.width
            && orig.height == current.height
            && orig
                .pixels
                .chunks_exact(4)
                .zip(current.pixels.chunks_exact(4))
                .all(|(a, b)| a[3] == b[3])
        {
            return orig;
        }
    }
    current.clone()
}

fn bake_legacy_glint(src: &RgbaImage) -> RgbaImage {
    let mut out = src.clone();
    for p in out.pixels.chunks_exact_mut(4) {
        p[0] = (p[0] as f64 * LEGACY_TINT.0).round() as u8;
        p[1] = (p[1] as f64 * LEGACY_TINT.1).round() as u8;
        p[2] = (p[2] as f64 * LEGACY_TINT.2).round() as u8;
    }
    out
}

fn compensate_legacy_glint(src: &RgbaImage) -> RgbaImage {
    let mut peak = 1.0f64;
    for p in src.pixels.chunks_exact(4) {
        if p[3] == 0 {
            continue;
        }
        peak = peak
            .max(p[0] as f64 / (255.0 * LEGACY_TINT.0))
            .max(p[1] as f64 / (255.0 * LEGACY_TINT.1))
            .max(p[2] as f64 / (255.0 * LEGACY_TINT.2));
    }
    let mut out = src.clone();
    for p in out.pixels.chunks_exact_mut(4) {
        p[0] = (p[0] as f64 / (LEGACY_TINT.0 * peak)).round().clamp(0.0, 255.0) as u8;
        p[1] = (p[1] as f64 / (LEGACY_TINT.1 * peak)).round().clamp(0.0, 255.0) as u8;
        p[2] = (p[2] as f64 / (LEGACY_TINT.2 * peak)).round().clamp(0.0, 255.0) as u8;
    }
    out
}

fn recolor_glint(src: &RgbaImage, color: (u8, u8, u8), target_format: i32) -> RgbaImage {
    let mut peak_byte = 0u8;
    for p in src.pixels.chunks_exact(4) {
        if p[3] == 0 {
            continue;
        }
        peak_byte = peak_byte.max(p[0].max(p[1]).max(p[2]));
    }
    let peak = if peak_byte == 0 { 255.0 } else { peak_byte as f64 }.max(1.0);

    let mut ch_r = color.0 as f64 / 255.0;
    let mut ch_g = color.1 as f64 / 255.0;
    let mut ch_b = color.2 as f64 / 255.0;
    if target_format < 5 {
        ch_r /= LEGACY_TINT.0;
        ch_g /= LEGACY_TINT.1;
        ch_b /= LEGACY_TINT.2;
        let p = 1.0f64.max(ch_r).max(ch_g).max(ch_b);
        ch_r /= p;
        ch_g /= p;
        ch_b /= p;
    }

    let mut out = src.clone();
    for p in out.pixels.chunks_exact_mut(4) {
        let brightness = ((p[0].max(p[1]).max(p[2]) as f64) * 255.0 / peak).min(255.0);
        p[0] = (brightness * ch_r).round() as u8;
        p[1] = (brightness * ch_g).round() as u8;
        p[2] = (brightness * ch_b).round() as u8;
    }
    out
}

fn build_wave_glint_template() -> RgbaImage {
    let mut img = RgbaImage::new(128, 128).unwrap();
    let tau = std::f64::consts::PI * 2.0;
    for y in 0..128 {
        let v = y as f64 / 128.0;
        for x in 0..128 {
            let u = x as f64 / 128.0;
            let waves = ((u * 3.0 + v * 5.0) * tau).sin() * 0.30
                + ((u * 7.0 - v * 2.0) * tau).sin() * 0.17
                + ((u * 11.0 + v * 9.0) * tau).cos() * 0.10;
            let level = ((0.47 + waves).clamp(0.05, 0.95) * 255.0).round() as u8;
            img.set_pixel(x, y, level, level, level, 255);
        }
    }
    img
}

fn fingerprint(image: &RgbaImage) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in &image.pixels {
        hash = (hash ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{}x{}-{hash:016x}", image.width, image.height)
}

pub fn apply_lines(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    opts: Option<&LineCustomOptions>,
    builtin_rainbow_outline: bool,
    warnings: &mut Vec<String>,
) -> usize {
    let has_fishing_width = opts.and_then(|o| o.fishing_width).is_some();
    let has_outline_width = opts.and_then(|o| o.outline_width).is_some();
    let mut fishing_rgb = opts.and_then(|o| try_parse_hex_color(o.fishing_color_hex.as_deref()));
    let mut outline_rgb = opts.and_then(|o| try_parse_hex_color(o.outline_color_hex.as_deref()));
    let fishing_rainbow = opts.is_some_and(|o| o.fishing_rainbow);
    let outline_rainbow =
        opts.is_some_and(|o| o.outline_rainbow) || (builtin_rainbow_outline && outline_rgb.is_none());

    if let Some(bad_f) = opts.and_then(|o| o.fishing_color_hex.as_deref()).filter(|s| !s.is_empty())
        && fishing_rgb.is_none()
    {
        warnings.push(format!("鱼竿线颜色格式无效：{bad_f}"));
    }
    if let Some(bad_o) = opts.and_then(|o| o.outline_color_hex.as_deref()).filter(|s| !s.is_empty())
        && outline_rgb.is_none()
    {
        warnings.push(format!("方块边框颜色格式无效：{bad_o}"));
    }

    if fishing_rainbow && fishing_rgb.is_none() {
        fishing_rgb = Some((0, 0, 0));
    }
    if outline_rainbow && outline_rgb.is_none() {
        outline_rgb = Some((0, 0, 0));
    }

    let fishing_width = if has_fishing_width {
        opts.and_then(|o| o.fishing_width)
            .map(|w| w.clamp(MIN_LINE_WIDTH, MAX_LINE_WIDTH))
    } else {
        None
    };
    let outline_width = if has_outline_width {
        opts.and_then(|o| o.outline_width)
            .map(|w| w.clamp(MIN_LINE_WIDTH, MAX_LINE_WIDTH))
    } else {
        None
    };

    if fishing_rgb.is_none()
        && outline_rgb.is_none()
        && !fishing_rainbow
        && !outline_rainbow
        && fishing_width.is_none()
        && outline_width.is_none()
    {
        return 0;
    }

    let cache_path = "rpc/line-colors.json";
    let settings_json = json!({
        "fishing": fishing_rgb.map(|c| json!([c.0, c.1, c.2])).unwrap_or(Value::Null),
        "outline": outline_rgb.map(|c| json!([c.0, c.1, c.2])).unwrap_or(Value::Null),
        "fishing_rainbow": fishing_rainbow,
        "outline_rainbow": outline_rainbow,
        "widths": {
            "fishing": fishing_width,
            "outline": outline_width,
        }
    });

    if target.pack_format < 7 {
        ws.write_json(cache_path, &settings_json, true, true);
        warnings.push("目标版本早于 1.17，普通资源包不支持自定义鱼竿线与方块选框着色器；已保存配置供后续升级。".to_string());
        return 0;
    }

    let Ok(root) = PackAssetCatalog::read_catalog_json("line-colors.json") else {
        return 0;
    };
    let Some(profile_obj) = try_resolve_version_profile(&root, target) else {
        warnings.push(format!(
            "线条颜色：缺少目标版本 {} 的原生线条着色器参考。",
            target.id
        ));
        return 0;
    };

    let native_vsh = profile_obj
        .get("vertex")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let native_fsh = profile_obj
        .get("fragment")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let program_elem = profile_obj.get("program").filter(|v| v.is_object());

    let vsh_path = "assets/minecraft/shaders/core/rendertype_lines.vsh";
    let fsh_path = "assets/minecraft/shaders/core/rendertype_lines.fsh";
    let json_path = "assets/minecraft/shaders/core/rendertype_lines.json";

    let existing_vsh = if ws.exists(vsh_path) {
        ws.read_text(vsh_path).ok()
    } else {
        None
    };
    let existing_program = ws.try_parse_json(json_path);
    let standard_program = match &existing_program {
        None => true,
        Some(ep) => {
            is_standard_program_ref(ep.get("vertex").and_then(|v| v.as_str()))
                && is_standard_program_ref(ep.get("fragment").and_then(|v| v.as_str()))
        }
    };
    let is_own = existing_vsh
        .as_deref()
        .is_some_and(|v| v.contains("rpc_line_color"));

    let mut final_vsh = if let Some(ev) = &existing_vsh
        && standard_program
        && is_line_vertex_compatible(ev, native_vsh)
    {
        hook_line_vertex_shader(
            ev,
            fishing_rgb,
            fishing_rainbow,
            outline_rgb,
            outline_rainbow,
            fishing_width,
            outline_width,
        )
    } else {
        None
    };

    if final_vsh.is_none() {
        if existing_vsh.is_some() && !is_own {
            warnings.push("线条颜色：原包线条着色器结构不兼容，已替换为对应目标版本的原生线条管线。".to_string());
        }
        ws.write_text(fsh_path, native_fsh, true);
        if let Some(prog) = program_elem {
            ws.write_json(json_path, prog, true, true);
        }
        final_vsh = hook_line_vertex_shader(
            native_vsh,
            fishing_rgb,
            fishing_rainbow,
            outline_rgb,
            outline_rainbow,
            fishing_width,
            outline_width,
        );
        if final_vsh.is_none() {
            warnings.push(format!(
                "线条颜色：未能在目标版本 {} 的线条顶点着色器中找到 Color 注入入口。",
                target.id
            ));
            return 0;
        }
    }

    ws.write_text(vsh_path, final_vsh.unwrap(), true);

    let animated = fishing_rainbow || outline_rainbow;
    if animated && let Some(prog) = program_elem {
        let mut prog_node = ws.try_parse_json(json_path).unwrap_or_else(|| prog.clone());
        if let Some(uniforms) = prog_node.get_mut("uniforms").and_then(|v| v.as_array_mut()) {
            let has_gametime = uniforms
                .iter()
                .any(|u| u.get("name").and_then(|v| v.as_str()) == Some("GameTime"));
            if !has_gametime {
                uniforms.push(json!({
                    "name": "GameTime",
                    "type": "float",
                    "count": 1,
                    "values": [0.0]
                }));
                ws.write_json(json_path, &prog_node, true, true);
            }
        }
    }

    ws.write_json(cache_path, &settings_json, true, true);
    warnings.push(format!(
        "线条定制：已按 {} 原生管线配置{}{}{}。",
        target.id,
        if fishing_rgb.is_some() { "鱼竿线颜色" } else { "" },
        if outline_rgb.is_some() { " 方块选框颜色" } else { "" },
        if fishing_width.is_some() || outline_width.is_some() {
            " 线宽倍率"
        } else {
            ""
        }
    ));
    1
}

fn hook_line_vertex_shader(
    vertex: &str,
    fishing: Option<(u8, u8, u8)>,
    fishing_rainbow: bool,
    outline: Option<(u8, u8, u8)>,
    outline_rainbow: bool,
    fishing_width: Option<f64>,
    outline_width: Option<f64>,
) -> Option<String> {
    let in_color_re = Regex::new(r"\bin\s+vec4\s+Color\s*;").unwrap();
    if !in_color_re.is_match(vertex) {
        return None;
    }

    let clean_col_re =
        Regex::new(r"(?s)\r?\nvec4 rpc_line_color\(vec4 original\) \{.*?\r?\n\}\r?\n").unwrap();
    let clean_w_re =
        Regex::new(r"(?s)\r?\nfloat rpc_line_width\(vec4 original\) \{.*?\r?\n\}\r?\n").unwrap();
    let mut work = clean_col_re
        .replace_all(vertex, "\n")
        .replace("rpc_line_color(Color)", "Color");
    work = clean_w_re
        .replace_all(&work, "\n")
        .replace("(LineWidth * rpc_line_width(Color))", "LineWidth");

    let animated = fishing_rainbow || outline_rainbow;
    let gametime_re = Regex::new(r"\buniform\s+float\s+GameTime\s*;").unwrap();
    if animated && !work.contains("globals.glsl") && !gametime_re.is_match(&work) {
        let insert_pos = find_header_end_offset(&work);
        work = format!(
            "{}\nuniform float GameTime;\n{}",
            &work[..insert_pos],
            &work[insert_pos..]
        );
    }

    let assign_re = Regex::new(r"\bvertexColor\s*=\s*Color\s*;").unwrap();
    if assign_re.find_iter(&work).count() != 1 {
        return None;
    }

    let main_re = Regex::new(r"\bvoid\s+main\s*\(\s*\)\s*\{").unwrap();
    let main_match = main_re.find(&work)?;
    let main_start = main_match.start();

    let vec3 = |c: (u8, u8, u8)| -> String {
        format!(
            "vec3({:.8}, {:.8}, {:.8})",
            c.0 as f64 / 255.0,
            c.1 as f64 / 255.0,
            c.2 as f64 / 255.0
        )
    };

    let mut custom = String::new();
    custom.push('\n');
    custom.push_str("vec4 rpc_line_color(vec4 original) {\n");
    custom.push_str("    bool blackLine = all(lessThan(abs(original.rgb), vec3(0.0001)));\n");
    custom.push_str("    vec3 rgb = original.rgb;\n");
    if let Some(fc) = fishing {
        let expr = if fishing_rainbow {
            rainbow::GLSL_EXPRESSION.to_string()
        } else {
            vec3(fc)
        };
        custom.push_str(&format!(
            "    rgb = blackLine && original.a > 0.99 ? {expr} : rgb;\n"
        ));
    }
    if let Some(oc) = outline {
        let expr = if outline_rainbow {
            rainbow::GLSL_EXPRESSION.to_string()
        } else {
            vec3(oc)
        };
        custom.push_str(&format!(
            "    rgb = blackLine && original.a > 0.35 && original.a < 0.45 ? {expr} : rgb;\n"
        ));
    }
    custom.push_str("    return vec4(rgb, original.a);\n}\n\n");

    let has_widths = fishing_width.is_some() || outline_width.is_some();
    if has_widths {
        custom.push_str("float rpc_line_width(vec4 original) {\n");
        custom.push_str("    bool blackLine = all(lessThan(abs(original.rgb), vec3(0.0001)));\n");
        if let Some(fw) = fishing_width {
            custom.push_str(&format!(
                "    if (blackLine && original.a > 0.99) return {fw:.3};\n"
            ));
        }
        if let Some(ow) = outline_width {
            custom.push_str(&format!(
                "    if (blackLine && original.a > 0.35 && original.a < 0.45) return {ow:.3};\n"
            ));
        }
        custom.push_str("    return 1.0;\n}\n\n");
    }

    let mut result = work;
    if has_widths {
        let offset_re = Regex::new(r"\bvec2\s+lineOffset\s*=\s*[^;]+;").unwrap();
        let matches: Vec<regex::Match<'_>> = offset_re.find_iter(&result).collect();
        if matches.len() != 1 || matches[0].start() < main_start {
            return None;
        }
        let m_start = matches[0].start();
        let m_end = matches[0].end();
        let offset_text = &result[m_start..m_end];
        let lw_re = Regex::new(r"\bLineWidth\b").unwrap();
        if !lw_re.is_match(offset_text) {
            return None;
        }
        let replaced_offset = lw_re
            .replace_all(offset_text, "(LineWidth * rpc_line_width(Color))")
            .into_owned();
        result = format!("{}{}{}", &result[..m_start], replaced_offset, &result[m_end..]);
    }

    let new_main_start = main_re.find(&result)?.start();
    result = format!(
        "{}{}{}",
        &result[..new_main_start],
        custom,
        &result[new_main_start..]
    );
    Some(
        assign_re
            .replace(&result, "vertexColor = rpc_line_color(Color);")
            .into_owned(),
    )
}

fn find_header_end_offset(glsl: &str) -> usize {
    let mut idx = 0usize;
    let len = glsl.len();
    while idx < len {
        let end = match glsl[idx..].find('\n') {
            Some(nl) => idx + nl + 1,
            None => len,
        };
        let line = glsl[idx..end].trim_start();
        if line.is_empty() || line.starts_with("#version") || line.starts_with("#extension") {
            idx = end;
            continue;
        }
        break;
    }
    idx
}

fn is_standard_program_ref(value: Option<&str>) -> bool {
    matches!(
        value,
        Some("rendertype_lines" | "minecraft:rendertype_lines" | "minecraft:core/rendertype_lines")
    )
}

fn is_line_vertex_compatible(vertex: &str, native: &str) -> bool {
    fn compact(s: &str) -> String {
        s.chars().filter(|c| !c.is_whitespace()).collect()
    }
    let provided = compact(vertex);
    let decl_re = Regex::new(
        r"(?m)^\s*(#version[^\r\n]+|#(?:moj_import|include)\s*<[^>]+>|(?:layout\([^\r\n]+?\)\s*)?(?:in|out|uniform)\s+[^\r\n;]+;)",
    )
    .unwrap();
    for cap in decl_re.captures_iter(native) {
        if !provided.contains(&compact(&cap[1])) {
            return false;
        }
    }
    let fog_re =
        Regex::new(r"\b(?:fog_distance|fog_spherical_distance|fog_cylindrical_distance)\([^;\r\n]+?\)")
            .unwrap();
    for m in fog_re.find_iter(native) {
        if !provided.contains(&compact(m.as_str())) {
            return false;
        }
    }
    if (native.contains("gl_VertexID") && !vertex.contains("gl_VertexID"))
        || (native.contains("gl_VertexIndex") && !vertex.contains("gl_VertexIndex"))
    {
        return false;
    }
    true
}

pub(crate) fn try_resolve_version_profile<'a>(
    catalog_root: &'a Value,
    target: &TargetProfile,
) -> Option<&'a Value> {
    let versions = catalog_root.get("versions")?.as_object()?;
    let profiles = catalog_root.get("profiles")?.as_object()?;
    for candidate in [target.id.as_str(), target.shader_baseline.as_str()] {
        if !candidate.is_empty()
            && let Some(pid) = versions.get(candidate).and_then(|v| v.as_str())
            && let Some(pobj) = profiles.get(pid)
        {
            return Some(pobj);
        }
    }
    None
}

pub fn apply_attack_indicator(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    show: bool,
    warnings: &mut Vec<String>,
) -> usize {
    if target.pack_format < 2 {
        return 0;
    }
    let Ok(native_bytes) = PackAssetCatalog::read_bundle_bytes("crosshair/legacy-icons.png") else {
        return 0;
    };
    let Some((native_atlas, _, _)) = RgbaImage::try_decode(native_bytes) else {
        return 0;
    };

    let icons_path = "assets/minecraft/textures/gui/icons.png";
    let mut atlas: Option<RgbaImage> = None;
    let mut scale = 1usize;
    if target.pack_format < 18 {
        let a = ws
            .try_open_image(icons_path)
            .unwrap_or_else(|| native_atlas.clone());
        if a.width % 256 != 0 || a.height < 112 * (a.width / 256) {
            warnings.push("攻击冷却指示：HUD 图集尺寸非常规，保留原图。".to_string());
            return 0;
        }
        scale = (a.width / 256).max(1);
        atlas = Some(a);
    }

    let orig_dir = "rpc/original-attack-indicator";
    let mut changed = 0usize;

    for &(name, x, y, w, h) in &ATTACK_INDICATOR_REGIONS {
        let sprite_path = format!("assets/minecraft/textures/gui/sprites/hud/{name}.png");
        let orig_path = format!("{orig_dir}/{name}.png");
        let current = match &atlas {
            Some(a) => Some(a.crop(x * scale, y * scale, w * scale, h * scale)),
            None => ws.try_open_image(&sprite_path),
        };

        let tile = if show {
            if let Some(cur) = &current
                && is_tile_visible(cur)
            {
                cur.clone()
            } else if let Some(restored) = ws.try_open_image(&orig_path)
                && is_tile_visible(&restored)
            {
                restored
            } else {
                native_atlas.crop(x, y, w, h)
            }
        } else {
            if let Some(cur) = &current
                && is_tile_visible(cur)
                && !ws.exists(&orig_path)
            {
                ws.write_png(&orig_path, cur, false);
            }
            let cw = current.as_ref().map(|c| c.width).unwrap_or(w);
            let ch = current.as_ref().map(|c| c.height).unwrap_or(h);
            RgbaImage::new(cw, ch).unwrap()
        };

        if let Some(a) = &mut atlas {
            let scaled = tile.resize_nearest(w * scale, h * scale);
            if current.as_ref().is_none_or(|c| c.pixels != scaled.pixels) {
                changed += 1;
            }
            a.paste(&scaled, x * scale, y * scale, false);
        } else if current.as_ref().is_none_or(|c| c.pixels != tile.pixels) {
            ws.write_png(&sprite_path, &tile, true);
            let mcmeta = format!("{sprite_path}.mcmeta");
            let orig_mcmeta = format!("{orig_path}.mcmeta");
            if ws.exists(&mcmeta) {
                if !ws.exists(&orig_mcmeta) {
                    ws.copy(&mcmeta, &orig_mcmeta, false);
                }
                ws.delete(&mcmeta, true);
            }
            if show && ws.exists(&orig_mcmeta) {
                ws.copy(&orig_mcmeta, &mcmeta, false);
            }
            changed += 1;
        }
    }

    if changed > 0 {
        if let Some(a) = &atlas {
            ws.write_png(icons_path, a, true);
        }
        warnings.push(if show {
            "攻击冷却指示：已恢复准星与快捷栏指示资源。".to_string()
        } else {
            "攻击冷却指示：已透明化指示区域并保留原始备份。".to_string()
        });
    }
    changed
}

fn is_tile_visible(image: &RgbaImage) -> bool {
    image
        .pixels
        .chunks_exact(4)
        .any(|p| p[3] > 0 && (p[0] > 0 || p[1] > 0 || p[2] > 0))
}
