use std::collections::{HashMap, HashSet, VecDeque};
use serde_json::{Map, Value, json};

use crate::error::{CancellationToken, RpcResult};
use crate::imaging::RgbaImage;
use crate::io::PackWorkspace;
use crate::migrators::{display_pose, model_integrity};
use crate::target_profile::TargetProfile;

const METAL_PALETTE: [(f64, f64, f64); 7] = [
    (35.0, 16.0, 18.0),
    (50.0, 39.0, 39.0),
    (79.0, 60.0, 62.0),
    (81.0, 68.0, 78.0),
    (93.0, 86.0, 93.0),
    (112.0, 103.0, 112.0),
    (134.0, 123.0, 134.0),
];

const HANDLE_PALETTE: [(f64, f64, f64); 6] = [
    (22.0, 8.0, 20.0),
    (35.0, 16.0, 18.0),
    (47.0, 33.0, 34.0),
    (79.0, 60.0, 62.0),
    (96.0, 52.0, 50.0),
    (115.0, 69.0, 67.0),
];

const ACCENT_RAMP: [(f64, f64, f64); 2] = [(74.0, 41.0, 64.0), (79.0, 60.0, 62.0)];

pub fn synthesize_missing(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    include_sword: bool,
    warnings: &mut Vec<String>,
    ct: &CancellationToken,
) -> RpcResult<usize> {
    if target.pack_format < 6 {
        return Ok(0);
    }

    let mut item_count = 0usize;
    let mut armor_count = 0usize;
    let item_kinds = [
        "sword",
        "axe",
        "pickaxe",
        "shovel",
        "hoe",
        "helmet",
        "chestplate",
        "leggings",
        "boots",
    ];

    for kind in item_kinds {
        ct.check()?;
        if kind == "sword" && !include_sword {
            continue;
        }

        let dest_name = format!("netherite_{kind}");
        let out_png = format!("assets/minecraft/textures/item/{dest_name}.png");
        let out_model = format!("assets/minecraft/models/item/{dest_name}.json");
        let out_def = format!("assets/minecraft/items/{dest_name}.json");
        if ws.exists(&out_png) || ws.exists(&out_model) || ws.exists(&out_def) {
            continue;
        }

        let is_armor = matches!(kind, "helmet" | "chestplate" | "leggings" | "boots");
        let materials: &[&str] = if is_armor {
            &["diamond", "iron", "golden", "chainmail", "leather"]
        } else {
            &["diamond", "iron", "golden", "stone", "wooden"]
        };

        let mut picked: Option<(String, String, Option<Value>)> = None;
        for mat in materials {
            let src_name = format!("{mat}_{kind}");
            let def_path = format!("assets/minecraft/items/{src_name}.json");
            let def_obj = ws.try_parse_json(&def_path).filter(|v| v.is_object());
            let model_ref = def_obj
                .as_ref()
                .and_then(|d| find_main_model_ref(d.get("model")))
                .unwrap_or_else(|| format!("minecraft:item/{src_name}"));
            if let Some(main_tex) = find_main_texture(ws, &model_ref, &src_name) {
                picked = Some((main_tex, model_ref, def_obj));
                break;
            }
        }

        let Some((picked_src_tex, picked_src_model_ref, picked_src_def)) = picked else {
            continue;
        };

        let dest_model_ref = format!("minecraft:item/{dest_name}");
        let mut cloner = AssetCloner::new(
            target,
            kind,
            &picked_src_tex,
            &dest_model_ref,
        );
        cloner.clone_texture(ws, &picked_src_tex, "layer0");
        if cloner
            .clone_model(ws, &picked_src_model_ref, Some(&format!("minecraft:item/{dest_name}")))
            .is_none()
        {
            let model_obj = json!({
                "parent": if is_armor { "minecraft:item/generated" } else { "minecraft:item/handheld" },
                "textures": { "layer0": format!("minecraft:item/{dest_name}") }
            });
            ws.write_json(&out_model, &model_obj, true, true);
            cloner
                .mapped_models
                .insert(picked_src_model_ref.clone(), format!("minecraft:item/{dest_name}"));
        }
        if target.pack_format >= 46 {
            let mut def_node = picked_src_def.unwrap_or_else(|| {
                json!({
                    "model": { "type": "minecraft:model", "model": picked_src_model_ref }
                })
            });
            cloner.rewrite_json(ws, &mut def_node);
            ws.write_json(&out_def, &def_node, true, true);
        }
        item_count += 1;
    }

    for (layer, dir) in [(1, "humanoid"), (2, "humanoid_leggings")] {
        ct.check()?;
        let out_armor = if target.pack_format >= 42 {
            format!("assets/minecraft/textures/entity/equipment/{dir}/netherite.png")
        } else {
            format!("assets/minecraft/textures/models/armor/netherite_layer_{layer}.png")
        };
        if ws.exists(&out_armor) {
            continue;
        }

        let mut src_armor = None;
        for mat in ["diamond", "iron", "golden", "chainmail", "leather"] {
            let p1 = format!("assets/minecraft/textures/entity/equipment/{dir}/{mat}.png");
            let p2 = format!("assets/minecraft/textures/models/armor/{mat}_layer_{layer}.png");
            if ws.exists(&p1) {
                src_armor = Some(p1);
                break;
            }
            if ws.exists(&p2) {
                src_armor = Some(p2);
                break;
            }
        }
        if let Some(sa) = src_armor
            && let Some(arm_img) = ws.try_open_image(&sa)
        {
            ws.write_png(&out_armor, &recolor(&arm_img, true, false), true);
            let meta_src = format!("{sa}.mcmeta");
            let meta_dst = format!("{out_armor}.mcmeta");
            if ws.exists(&meta_src) && !ws.exists(&meta_dst) {
                ws.copy(&meta_src, &meta_dst, true);
            }
            armor_count += 1;
        }
    }

    if item_count + armor_count > 0 {
        warnings.push(format!(
            "下界合金合成：自动配色生成 {item_count} 件武器/工具/护甲图标与 {armor_count} 张穿戴护甲贴图（已有下界合金资源优先保留）。"
        ));
    }
    Ok(item_count + armor_count)
}

pub fn recolor(src: &RgbaImage, is_armor: bool, is_grip: bool) -> RgbaImage {
    let mut img = src.clone();
    let w = img.width;
    let h = img.height;
    let mut hist = [0i32; 24];
    let (mut colored, mut neutral, mut warm_count) = (0i32, 0i32, 0i32);

    for px in img.pixels.chunks_exact(4) {
        if px[3] < 128 {
            continue;
        }
        let (hue, sat, lum) = rgb_to_hsl_info(px[0], px[1], px[2]);
        if lum < 20.0 {
            continue;
        }
        if sat < 0.22 {
            neutral += 1;
        } else if is_warm(hue, sat) {
            warm_count += 1;
        } else {
            let bin = ((hue / 15.0) as usize) % 24;
            hist[bin] += 1;
            colored += 1;
        }
    }

    let mut best_bin = 0usize;
    let mut best_score = -1i32;
    for b in 0..24 {
        let s = hist[b] + hist[(b + 1) % 24] + hist[(b + 23) % 24];
        if s > best_score {
            best_score = s;
            best_bin = b;
        }
    }
    let dominant_hue = best_bin as f64 * 15.0 + 7.5;
    let keep_warm = (colored + neutral) > warm_count / 3 && (colored + neutral) > 0;

    let is_metal_pixel = |r: u8, g: u8, b: u8, a: u8| -> bool {
        let (hue, sat, lum) = rgb_to_hsl_info(r, g, b);
        let dist = (hue - dominant_hue).abs().min(360.0 - (hue - dominant_hue).abs());
        a > 2 && lum >= 20.0 && (!keep_warm || !is_warm(hue, sat)) && (sat < 0.22 || dist <= 48.0 || colored == 0)
    };

    let mut levels = Vec::new();
    for px in img.pixels.chunks_exact(4) {
        if px[3] >= 128 && is_metal_pixel(px[0], px[1], px[2], px[3]) {
            levels.push(rgb_to_hsl_info(px[0], px[1], px[2]).2);
        }
    }
    if levels.is_empty() && !is_grip {
        return img;
    }
    levels.sort_by(|a, b| a.total_cmp(b));
    let low = if !levels.is_empty() {
        levels[(levels.len() - 1) / 20]
    } else {
        0.0
    };
    let high = if !levels.is_empty() {
        levels[(levels.len() - 1) * 19 / 20]
    } else {
        255.0
    };

    let step = (w / if is_armor { 64 } else { 16 }).max(1);
    let frame_h = (if is_armor { h } else { w.min(h) }).max(1);
    let mut dists = vec![i32::MAX; w * h];
    let mut queue = VecDeque::new();

    for y in 0..h {
        for x in 0..w {
            let p = src.get_pixel(x, y);
            if is_metal_pixel(p.0, p.1, p.2, p.3) && rgb_to_hsl_info(p.0, p.1, p.2).1 >= 0.22 {
                dists[y * w + x] = 0;
                queue.push_back((x, y));
            }
        }
    }

    while let Some((x, y)) = queue.pop_front() {
        let d_next = dists[y * w + x] + 1;
        if d_next > 3 * step as i32 {
            continue;
        }
        for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
            let nx = x as isize + dx;
            let ny = y as isize + dy;
            if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                continue;
            }
            let (nxu, nyu) = (nx as usize, ny as usize);
            if y / frame_h != nyu / frame_h {
                continue;
            }
            let idx = nyu * w + nxu;
            if dists[idx] > d_next {
                dists[idx] = d_next;
                queue.push_back((nxu, nyu));
            }
        }
    }

    let is_material_at = |x: isize, y: isize, frame: usize| -> bool {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            return false;
        }
        let (xu, yu) = (x as usize, y as usize);
        if yu / frame_h != frame {
            return false;
        }
        let p = src.get_pixel(xu, yu);
        let (_, sat, lum) = rgb_to_hsl_info(p.0, p.1, p.2);
        is_metal_pixel(p.0, p.1, p.2, p.3)
            && (is_armor || colored == 0 || sat >= 0.22 || lum >= 90.0 || dists[yu * w + xu] <= 2 * step as i32)
    };

    let s_i = step as isize;
    for y in 0..h {
        let frame = y / frame_h;
        for x in 0..w {
            let p = src.get_pixel(x, y);
            if p.3 <= 2 {
                continue;
            }
            let (hue, sat, lum) = rgb_to_hsl_info(p.0, p.1, p.2);
            let brightness = if high - low >= 8.0 {
                ((lum - low) / (high - low)).clamp(0.0, 1.0)
            } else {
                (lum / 255.0).clamp(0.0, 1.0)
            };

            let xi = x as isize;
            let yi = y as isize;
            let is_metal = is_material_at(xi, yi, frame) && !is_grip;
            let upper = !is_material_at(xi - s_i, yi, frame) || !is_material_at(xi, yi - s_i, frame);
            let lower = !is_material_at(xi + s_i, yi, frame) || !is_material_at(xi, yi + s_i, frame);
            let highlight =
                !upper && (!is_material_at(xi - 2 * s_i, yi, frame) || !is_material_at(xi, yi - 2 * s_i, frame));

            let (mut nr, mut ng, mut nb) = (p.0, p.1, p.2);
            if is_metal {
                let base_col = sample_ramp(&METAL_PALETTE, 0.12 + brightness * 0.83);
                if upper && !lower {
                    (nr, ng, nb) = mix(base_col, (74, 41, 64), 0.78);
                } else if lower && !upper {
                    (nr, ng, nb) = mix(base_col, (35, 16, 18), 0.70);
                } else if highlight {
                    (nr, ng, nb) = mix(base_col, (134, 123, 134), 0.48);
                } else {
                    let band = ((x / step + (y % frame_h) / step) % 5) as f64 / 4.0;
                    (nr, ng, nb) = mix(base_col, sample_ramp(&ACCENT_RAMP, band), 0.13);
                }
            } else if !is_armor && (is_grip || is_warm(hue, sat) || sat < 0.22) {
                if lum < 20.0 && (is_material_at(xi + s_i, yi, frame) || is_material_at(xi, yi + s_i, frame)) {
                    (nr, ng, nb) = (59, 30, 50);
                } else if lum >= 12.0 || is_grip {
                    let band = (x / step + (y % frame_h) / step) % 4;
                    let detail = if band == 0 { 0.22 } else { 0.0 };
                    (nr, ng, nb) = sample_ramp(&HANDLE_PALETTE, (lum / 210.0 * 0.68 + detail).clamp(0.0, 0.95));
                }
            }
            img.set_pixel(x, y, nr, ng, nb, p.3);
        }
    }
    img
}

struct AssetCloner<'a> {
    target: &'a TargetProfile,
    kind: &'a str,
    primary_tex: &'a str,
    dest_tex: &'a str,
    mapped_models: HashMap<String, String>,
    mapped_textures: HashMap<String, String>,
}

impl<'a> AssetCloner<'a> {
    fn new(target: &'a TargetProfile, kind: &'a str, primary_tex: &'a str, dest_tex: &'a str) -> Self {
        Self {
            target,
            kind,
            primary_tex,
            dest_tex,
            mapped_models: HashMap::new(),
            mapped_textures: HashMap::new(),
        }
    }

    fn clone_texture(&mut self, ws: &mut PackWorkspace<'_>, reference: &str, label: &str) -> String {
        let Some(id) = model_integrity::normalize_resource_id(Some(reference)) else {
            return reference.to_string();
        };
        if id.contains(":trims/items/") {
            let clean = id.replace("_darker", "");
            return if clean.ends_with("_netherite") {
                format!("{clean}_darker")
            } else {
                clean
            };
        }
        let is_grip = id != self.primary_tex
            && (label.contains("handle")
                || label.contains("grip")
                || label.contains("hilt")
                || label.contains("wood"));
        if let Some(existing) = self.mapped_textures.get(&id) {
            return existing.clone();
        }
        let Some((ns, tail)) = id.split_once(':') else {
            return id;
        };
        let in_png = format!("assets/{ns}/textures/{tail}.png");
        if !ws.exists(&in_png) {
            return id;
        }
        let out_ref = if id == self.primary_tex {
            self.dest_tex.to_string()
        } else {
            format!("minecraft:item/rpc/netherite/{}/{ns}/{tail}", self.kind)
        };
        let Some((out_ns, out_tail)) = out_ref.split_once(':') else {
            return id;
        };
        let out_png = format!("assets/{out_ns}/textures/{out_tail}.png");
        if !ws.exists(&out_png)
            && let Some(img) = ws.try_open_image(&in_png)
        {
            ws.write_png(&out_png, &recolor(&img, false, is_grip), true);
            let in_meta = format!("{in_png}.mcmeta");
            let out_meta = format!("{out_png}.mcmeta");
            if ws.exists(&in_meta) && !ws.exists(&out_meta) {
                ws.copy(&in_meta, &out_meta, true);
            }
        }
        self.mapped_textures.insert(id, out_ref.clone());
        out_ref
    }

    fn clone_model(
        &mut self,
        ws: &mut PackWorkspace<'_>,
        reference: &str,
        forced_dest: Option<&str>,
    ) -> Option<String> {
        let id = model_integrity::normalize_resource_id(Some(reference))?;
        if let Some(existing) = self.mapped_models.get(&id) {
            return Some(existing.clone());
        }
        if self.mapped_models.len() >= 256 {
            return None;
        }

        let mut model_val = read_model_or_ref(ws, self.target.pack_format, &id)?;
        let (ns, tail) = id.split_once(':')?;
        let out_ref = forced_dest
            .map(str::to_string)
            .unwrap_or_else(|| format!("minecraft:rpc/netherite/{}/{ns}/{tail}", self.kind));
        self.mapped_models.insert(id, out_ref.clone());

        if self.target.pack_format < 15
            && let Some(ov) = model_val.get_mut("overrides").and_then(|v| v.as_array_mut())
        {
            ov.retain(|item| {
                item.get("predicate")
                    .and_then(|p| p.get("trim_type"))
                    .is_none()
            });
        }

        self.rewrite_json(ws, &mut model_val);
        let out_tail = out_ref.strip_prefix("minecraft:").unwrap_or(&out_ref);
        let out_path = format!("assets/minecraft/models/{out_tail}.json");
        if !ws.exists(&out_path) {
            ws.write_json(&out_path, &model_val, true, true);
        }
        Some(out_ref)
    }

    fn rewrite_json(&mut self, ws: &mut PackWorkspace<'_>, node: &mut Value) {
        match node {
            Value::Object(obj) => {
                let keys: Vec<String> = obj.keys().cloned().collect();
                for k in keys {
                    if k == "tints" {
                        if let Some(ta) = obj.get_mut("tints").and_then(|v| v.as_array_mut()) {
                            ta.retain(|item| {
                                !matches!(
                                    item.get("type").and_then(|v| v.as_str()),
                                    Some("minecraft:dyed_color" | "dyed_color")
                                )
                            });
                        }
                    } else if k == "textures" {
                        if let Some(Value::Object(tex_obj)) = obj.get_mut("textures") {
                            let tkeys: Vec<String> = tex_obj.keys().cloned().collect();
                            for tk in tkeys {
                                if let Some(tr) =
                                    tex_obj.get(&tk).and_then(|v| v.as_str()).map(str::to_string)
                                {
                                    let cloned = self.clone_texture(ws, &tr, &tk);
                                    tex_obj.insert(tk, Value::String(cloned));
                                }
                            }
                        }
                    } else if k == "texture" {
                        if let Some(face_tex) =
                            obj.get("texture").and_then(|v| v.as_str()).map(str::to_string)
                        {
                            let cloned = self.clone_texture(ws, &face_tex, "face");
                            obj.insert("texture".to_string(), Value::String(cloned));
                        }
                    } else if matches!(k.as_str(), "parent" | "model" | "base") {
                        if let Some(ref_str) =
                            obj.get(&k).and_then(|v| v.as_str()).map(str::to_string)
                            && let Some(cloned_ref) = self.clone_model(ws, &ref_str, None)
                        {
                            obj.insert(k, Value::String(cloned_ref));
                        }
                    } else if let Some(child) = obj.get_mut(&k) {
                        self.rewrite_json(ws, child);
                    }
                }
            }
            Value::Array(arr) => {
                for item in arr {
                    self.rewrite_json(ws, item);
                }
            }
            _ => {}
        }
    }
}

fn find_main_model_ref(node: Option<&Value>) -> Option<String> {
    let obj = node?.as_object()?;
    let t = obj.get("type").and_then(|v| v.as_str())?;
    let short = t.strip_prefix("minecraft:").unwrap_or(t);
    match short {
        "model" => obj.get("model").and_then(|v| v.as_str()).map(str::to_string),
        "special" => obj.get("base").and_then(|v| v.as_str()).map(str::to_string),
        "condition" => find_main_model_ref(obj.get("on_false")),
        "select" | "range_dispatch" => find_main_model_ref(obj.get("fallback")),
        _ => None,
    }
}

fn find_main_texture(ws: &PackWorkspace<'_>, model_ref: &str, item_name: &str) -> Option<String> {
    let mut visited = HashSet::new();
    let tex_map = collect_textures(ws, model_ref, &mut visited);
    let mut ordered_keys: Vec<String> = ["layer0", "blade", "head", "body", "all", "particle"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    for k in tex_map.keys() {
        if !ordered_keys.contains(k) {
            ordered_keys.push(k.clone());
        }
    }
    for k in ordered_keys {
        let Some(mut val) = tex_map.get(&k).and_then(|v| v.as_str()).map(str::to_string) else {
            continue;
        };
        let mut seen = HashSet::new();
        while let Some(rest) = val.strip_prefix('#') {
            if !seen.insert(rest.to_string()) {
                break;
            }
            if let Some(next) = tex_map.get(rest).and_then(|v| v.as_str()) {
                val = next.to_string();
            } else {
                break;
            }
        }
        if let Some(id) = model_integrity::normalize_resource_id(Some(&val))
            && !id.contains(":trims/")
            && let Some((ns, tail)) = id.split_once(':')
            && ws.exists(&format!("assets/{ns}/textures/{tail}.png"))
        {
            return Some(id);
        }
    }
    let fallback_png = format!("assets/minecraft/textures/item/{item_name}.png");
    if ws.exists(&fallback_png) {
        Some(format!("minecraft:item/{item_name}"))
    } else {
        None
    }
}

fn collect_textures(
    ws: &PackWorkspace<'_>,
    reference: &str,
    visited: &mut HashSet<String>,
) -> Map<String, Value> {
    let mut out = Map::new();
    let Some(id) = model_integrity::normalize_resource_id(Some(reference)) else {
        return out;
    };
    if visited.len() >= 64 || !visited.insert(id.clone()) {
        return out;
    }
    let Some(model) = read_model_or_ref(ws, 69, &id) else {
        return out;
    };
    if let Some(p) = model.get("parent").and_then(|v| v.as_str()) {
        out = collect_textures(ws, p, visited);
    }
    if let Some(texs) = model.get("textures").and_then(|v| v.as_object()) {
        for (k, v) in texs {
            if v.is_string() {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

fn read_model_or_ref(ws: &PackWorkspace<'_>, target_format: i32, id: &str) -> Option<Value> {
    let (ns, tail) = id.split_once(':')?;
    if ns.is_empty() {
        return None;
    }
    let path = format!("assets/{ns}/models/{tail}.json");
    if let Some(m) = ws.try_parse_json(&path).filter(|v| v.is_object()) {
        return Some(m);
    }
    if ns != "minecraft" {
        return None;
    }
    model_integrity::try_get_native_model(target_format, id)
        .map(Value::Object)
        .or_else(|| {
            tail.strip_prefix("item/")
                .and_then(display_pose::try_get_binding_model)
        })
}

fn rgb_to_hsl_info(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let (rd, gd, bd) = (r as f64, g as f64, b as f64);
    let max = rd.max(gd).max(bd);
    let min = rd.min(gd).min(bd);
    let d = max - min;
    let hue = if d == 0.0 {
        0.0
    } else if (max - rd).abs() < f64::EPSILON {
        60.0 * ((((gd - bd) / d) % 6.0 + 6.0) % 6.0)
    } else if (max - gd).abs() < f64::EPSILON {
        60.0 * ((bd - rd) / d + 2.0)
    } else {
        60.0 * ((rd - gd) / d + 4.0)
    };
    (
        hue,
        if max == 0.0 { 0.0 } else { d / max },
        0.2126 * rd + 0.7152 * gd + 0.0722 * bd,
    )
}

fn is_warm(hue: f64, sat: f64) -> bool {
    (15.0..=68.0).contains(&hue) && sat > 0.22
}

fn sample_ramp(pal: &[(f64, f64, f64)], value: f64) -> (u8, u8, u8) {
    let pos = value.clamp(0.0, 1.0) * (pal.len() - 1) as f64;
    let idx = (pos.floor() as usize).min(pal.len() - 2);
    let frac = pos - idx as f64;
    (
        (pal[idx].0 * (1.0 - frac) + pal[idx + 1].0 * frac).round() as u8,
        (pal[idx].1 * (1.0 - frac) + pal[idx + 1].1 * frac).round() as u8,
        (pal[idx].2 * (1.0 - frac) + pal[idx + 1].2 * frac).round() as u8,
    )
}

fn mix(a: (u8, u8, u8), b: (u8, u8, u8), w: f64) -> (u8, u8, u8) {
    (
        (a.0 as f64 * (1.0 - w) + b.0 as f64 * w).round() as u8,
        (a.1 as f64 * (1.0 - w) + b.1 as f64 * w).round() as u8,
        (a.2 as f64 * (1.0 - w) + b.2 as f64 * w).round() as u8,
    )
}
