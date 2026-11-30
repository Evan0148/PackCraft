use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::contracts::CustomItemRule;
use crate::imaging::RgbaImage;
use crate::io::PackWorkspace;
use crate::migrators::{glint_and_line, model_integrity, rainbow};
use crate::resources::PackAssetCatalog;
use crate::target_profile::TargetProfile;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogItem {
    pub id: String,
    pub english: String,
    pub chinese: String,
    pub translation: String,
    pub model: String,
}

#[derive(Debug, Clone)]
pub struct ResolvedPreviewTexture {
    pub texture_png: Vec<u8>,
    pub side_png: Option<Vec<u8>>,
    pub is_block: bool,
    pub is_handheld: bool,
}

struct CatalogData {
    versions: HashMap<String, String>,
    profiles: HashMap<String, Vec<CatalogItem>>,
}

fn catalog_data() -> &'static CatalogData {
    static CACHE: OnceLock<CatalogData> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut versions = HashMap::new();
        let mut profiles = HashMap::new();
        let Ok(doc) = PackAssetCatalog::read_catalog_json("custom-items.json") else {
            return CatalogData { versions, profiles };
        };
        let mut all_entries = Vec::new();
        if let Some(entries) = doc.get("entries").and_then(|v| v.as_array()) {
            for e in entries {
                if let Some(arr) = e.as_array()
                    && arr.len() >= 5
                {
                    all_entries.push(CatalogItem {
                        id: arr[0].as_str().unwrap_or("").to_string(),
                        english: arr[1].as_str().unwrap_or("").to_string(),
                        chinese: arr[2].as_str().unwrap_or("").to_string(),
                        translation: arr[3].as_str().unwrap_or("").to_string(),
                        model: arr[4].as_str().unwrap_or("").to_string(),
                    });
                }
            }
        }
        if let Some(profs) = doc.get("profiles").and_then(|v| v.as_object()) {
            for (k, v) in profs {
                let mut list = Vec::new();
                if let Some(arr) = v.as_array() {
                    for idx_val in arr {
                        if let Some(i) = idx_val.as_u64().map(|n| n as usize)
                            && i < all_entries.len()
                        {
                            list.push(all_entries[i].clone());
                        }
                    }
                }
                profiles.insert(k.clone(), list);
            }
        }
        if let Some(vers) = doc.get("versions").and_then(|v| v.as_object()) {
            for (k, v) in vers {
                if let Some(s) = v.as_str() {
                    versions.insert(k.clone(), s.to_string());
                }
            }
        }
        CatalogData { versions, profiles }
    })
}

pub fn get_items_for_target(target: &TargetProfile) -> &'static [CatalogItem] {
    let data = catalog_data();
    for key in [target.id.as_str(), target.shader_baseline.as_str()] {
        if !key.is_empty()
            && let Some(prof_name) = data.versions.get(key)
            && let Some(list) = data.profiles.get(prof_name)
        {
            return list.as_slice();
        }
    }
    &[]
}

pub fn search_items(target: &TargetProfile, query: &str, limit: usize) -> Vec<CatalogItem> {
    let items = get_items_for_target(target);
    let q = query.trim();
    if q.is_empty() {
        return items.iter().take(limit).cloned().collect();
    }
    let words: Vec<String> = q
        .to_ascii_lowercase()
        .split_whitespace()
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    items
        .iter()
        .filter(|it| {
            let id_l = it.id.to_ascii_lowercase();
            let en_l = it.english.to_ascii_lowercase();
            let zh_l = it.chinese.to_ascii_lowercase();
            words
                .iter()
                .all(|w| id_l.contains(w) || en_l.contains(w) || zh_l.contains(w))
        })
        .take(limit)
        .cloned()
        .collect()
}

pub fn apply(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    rules: Option<&[CustomItemRule]>,
    warnings: &mut Vec<String>,
) -> usize {
    let Some(rules) = rules else {
        return 0;
    };
    if rules.is_empty() {
        return 0;
    }

    let catalog = get_items_for_target(target);
    let by_id: HashMap<String, &CatalogItem> = catalog
        .iter()
        .map(|i| (i.id.to_ascii_lowercase(), i))
        .collect();
    let mut applied = 0usize;

    for rule in rules {
        if rule.item_id.trim().is_empty() {
            continue;
        }
        let full_id = if rule.item_id.contains(':') {
            rule.item_id.trim().to_string()
        } else {
            format!("minecraft:{}", rule.item_id.trim())
        };
        let meta = by_id.get(&full_id.to_ascii_lowercase()).copied();
        let short_name = full_id
            .strip_prefix("minecraft:")
            .unwrap_or_else(|| full_id.split(':').next_back().unwrap_or(&full_id));
        let model_slug = meta.map(|m| m.model.as_str()).unwrap_or(short_name);
        let trans_key = meta
            .map(|m| m.translation.clone())
            .unwrap_or_else(|| format!("item.minecraft.{short_name}"));
        let chinese_name = meta.map(|m| m.chinese.as_str()).unwrap_or(short_name);

        if let Some(name) = rule.custom_display_name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            apply_rename(ws, target.pack_format, &trans_key, name);
        }

        let hand_mult = normalize_scale(rule.hand_scale);
        let gui_mult = normalize_scale(rule.gui_scale);
        let has_outline = rule
            .outline_color_hex
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || rule.rainbow_outline;
        let has_scale = (hand_mult - 1.0).abs() > 0.001 || (gui_mult - 1.0).abs() > 0.001;

        if has_outline || has_scale {
            let mut outline_color = (255, 255, 255);
            if !rule.rainbow_outline
                && let Some(hex) = rule.outline_color_hex.as_deref().filter(|s| !s.trim().is_empty())
            {
                match glint_and_line::try_parse_hex_color(Some(hex)) {
                    Some(c) => outline_color = c,
                    None => warnings.push(format!("物品 {chinese_name} 描边颜色格式无效：{hex}")),
                }
            }

            if target.id == "1.7.10" {
                if has_outline {
                    let leg_name = resolve_legacy_texture_name(model_slug);
                    let leg_png = format!("assets/minecraft/textures/items/{leg_name}.png");
                    let (bytes, mcmeta) =
                        load_texture_bytes(ws, target.pack_format, "minecraft", &format!("items/{leg_name}"));
                    if let Some(raw) = bytes
                        && let Some((leg_img, _, _)) = RgbaImage::try_decode(&raw)
                    {
                        if rule.rainbow_outline {
                            if let Ok((strip, new_meta)) = rainbow::animate(
                                &leg_img,
                                mcmeta.as_deref(),
                                |frame, c| draw_outline(frame, c, 1),
                            ) {
                                ws.write_png(&leg_png, &strip, true);
                                ws.write_text(&format!("{leg_png}.mcmeta"), format!("{new_meta}\n"), true);
                            }
                        } else {
                            ws.write_png(&leg_png, &draw_outline(&leg_img, outline_color, 1), true);
                            if let Some(mc) = mcmeta {
                                ws.write_text(&format!("{leg_png}.mcmeta"), mc, true);
                            }
                        }
                    }
                }
                if has_scale {
                    warnings.push("1.7.10 原版物品渲染不读取模型显示大小，大小缩放未应用。".to_string());
                }
            } else {
                let ok = apply_model_edits(
                    ws,
                    target,
                    model_slug,
                    gui_mult,
                    hand_mult,
                    has_outline,
                    outline_color,
                    rule.rainbow_outline,
                );
                if !ok {
                    warnings.push(format!(
                        "物品 {chinese_name} ({full_id}) 缺少可修改的模型或纹理，部分效果未应用。"
                    ));
                }
            }
        }

        applied += 1;
        warnings.push(format!("物品定制：{chinese_name} ({full_id}) 已应用。"));
    }

    applied
}

pub fn draw_outline(source: &RgbaImage, color: (u8, u8, u8), width: usize) -> RgbaImage {
    let radius = width.clamp(1, 4) as isize;
    let mut result = source.clone();
    let w = source.width;
    let h = source.height;
    let frame_height = if h > w && h % w == 0 { w } else { h };

    let all_opaque = source.pixels.chunks_exact(4).all(|p| p[3] == 255);
    if all_opaque {
        let r_u = radius as usize;
        for y in 0..h {
            let fy = y % frame_height;
            for x in 0..w {
                if x < r_u || x + r_u >= w || fy < r_u || fy + r_u >= frame_height {
                    result.set_pixel(x, y, color.0, color.1, color.2, 255);
                }
            }
        }
        return result;
    }

    for y in 0..h {
        let top = (y / frame_height) * frame_height;
        for x in 0..w {
            if source.get_pixel(x, y).3 != 0 {
                continue;
            }
            let mut visible = false;
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    if dx * dx + dy * dy > radius * radius {
                        continue;
                    }
                    let px = x as isize + dx;
                    let py = y as isize + dy;
                    if px >= 0
                        && (px as usize) < w
                        && py >= top as isize
                        && (py as usize) < top + frame_height
                        && source.get_pixel(px as usize, py as usize).3 > 16
                    {
                        visible = true;
                        break;
                    }
                }
                if visible {
                    break;
                }
            }
            if visible {
                result.set_pixel(x, y, color.0, color.1, color.2, 255);
            }
        }
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn apply_model_edits(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    model_slug: &str,
    gui_mult: f64,
    hand_mult: f64,
    has_outline: bool,
    outline_color: (u8, u8, u8),
    rainbow_outline: bool,
) -> bool {
    let prefix = model_slug.replace('/', "_");
    let mut model_map: HashMap<String, String> = HashMap::new();
    let mut tex_map: HashMap<String, String> = HashMap::new();

    #[allow(clippy::too_many_arguments)]
    fn rewrite_texture(
        ws: &mut PackWorkspace<'_>,
        target: &TargetProfile,
        prefix: &str,
        tex_map: &mut HashMap<String, String>,
        tex_ref: &str,
        outline_color: (u8, u8, u8),
        rainbow_outline: bool,
    ) -> String {
        if let Some(cached) = tex_map.get(tex_ref) {
            return cached.clone();
        }
        let (ns, name) = split_ref(tex_ref);
        let folder = if target.pack_format < 4 { "items" } else { "item" };
        let priv_ref = format!("minecraft:{folder}/rpc_custom/{prefix}/t{}", tex_map.len());
        let out_tail = priv_ref.strip_prefix("minecraft:").unwrap_or(&priv_ref);
        let out_rel = format!("assets/minecraft/textures/{out_tail}.png");

        let (bytes, mcmeta) = load_texture_bytes(ws, target.pack_format, &ns, &name);
        let Some(raw) = bytes else {
            tex_map.insert(tex_ref.to_string(), tex_ref.to_string());
            return tex_ref.to_string();
        };
        let Some((img, _, _)) = RgbaImage::try_decode(&raw) else {
            tex_map.insert(tex_ref.to_string(), tex_ref.to_string());
            return tex_ref.to_string();
        };

        if rainbow_outline {
            if let Ok((strip, new_meta)) =
                rainbow::animate(&img, mcmeta.as_deref(), |frame, c| draw_outline(frame, c, 1))
            {
                ws.write_png(&out_rel, &strip, true);
                ws.write_text(&format!("{out_rel}.mcmeta"), format!("{new_meta}\n"), true);
            }
        } else {
            ws.write_png(&out_rel, &draw_outline(&img, outline_color, 1), true);
            if let Some(mc) = mcmeta {
                ws.write_text(&format!("{out_rel}.mcmeta"), mc, true);
            }
        }

        tex_map.insert(tex_ref.to_string(), priv_ref.clone());
        priv_ref
    }

    #[allow(clippy::too_many_arguments)]
    fn rewrite_model(
        ws: &mut PackWorkspace<'_>,
        target: &TargetProfile,
        prefix: &str,
        model_map: &mut HashMap<String, String>,
        tex_map: &mut HashMap<String, String>,
        reference: &str,
        gui_mult: f64,
        hand_mult: f64,
        has_outline: bool,
        outline_color: (u8, u8, u8),
        rainbow_outline: bool,
    ) -> String {
        let (ns, name) = split_ref(reference);
        let norm_ref = format!("{ns}:{name}");
        if let Some(cached) = model_map.get(&norm_ref) {
            return cached.clone();
        }
        let priv_ref = format!("minecraft:item/rpc_custom/{prefix}/m{}", model_map.len());
        model_map.insert(norm_ref, priv_ref.clone());

        let Some(mut model) = load_model_node(ws, target, &ns, &name) else {
            return reference.to_string();
        };
        if (gui_mult - 1.0).abs() > 0.001 || (hand_mult - 1.0).abs() > 0.001 {
            scale_display(ws, target, &mut model, gui_mult, hand_mult);
        }
        if has_outline {
            let tex_obj = resolve_inherited_field(ws, target, &model, "textures");
            let mut out_tex = Map::new();
            for (k, v) in tex_obj {
                if let Some(v_str) = v.as_str()
                    && !v_str.starts_with('#')
                    && !v_str.is_empty()
                {
                    let rw = rewrite_texture(
                        ws,
                        target,
                        prefix,
                        tex_map,
                        v_str,
                        outline_color,
                        rainbow_outline,
                    );
                    out_tex.insert(k, Value::String(rw));
                } else {
                    out_tex.insert(k, v);
                }
            }
            if !out_tex.is_empty()
                && let Some(mobj) = model.as_object_mut()
            {
                mobj.insert("textures".to_string(), Value::Object(out_tex));
            }
        }

        if let Some(overrides) = model
            .get_mut("overrides")
            .and_then(|v| v.as_array_mut())
        {
            for ov in overrides {
                if let Some(sub_ref) = ov.get("model").and_then(|v| v.as_str()).map(str::to_string)
                {
                    let rw = rewrite_model(
                        ws,
                        target,
                        prefix,
                        model_map,
                        tex_map,
                        &sub_ref,
                        gui_mult,
                        hand_mult,
                        has_outline,
                        outline_color,
                        rainbow_outline,
                    );
                    if let Some(ov_obj) = ov.as_object_mut() {
                        ov_obj.insert("model".to_string(), Value::String(rw));
                    }
                }
            }
        }

        if let Some(mobj) = model.as_object_mut() {
            mobj.remove("slots");
        }
        let priv_tail = priv_ref.strip_prefix("minecraft:").unwrap_or(&priv_ref);
        ws.write_json(
            &format!("assets/minecraft/models/{priv_tail}.json"),
            &model,
            true,
            true,
        );
        priv_ref
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_item_definition(
        ws: &mut PackWorkspace<'_>,
        target: &TargetProfile,
        prefix: &str,
        model_map: &mut HashMap<String, String>,
        tex_map: &mut HashMap<String, String>,
        node: &mut Value,
        gui_mult: f64,
        hand_mult: f64,
        has_outline: bool,
        outline_color: (u8, u8, u8),
        rainbow_outline: bool,
    ) {
        match node {
            Value::Object(obj) => {
                let keys: Vec<String> = obj.keys().cloned().collect();
                for k in keys {
                    if (k == "model" || k == "base")
                        && let Some(ref_str) =
                            obj.get(&k).and_then(|v| v.as_str()).map(str::to_string)
                    {
                        let rw = rewrite_model(
                            ws,
                            target,
                            prefix,
                            model_map,
                            tex_map,
                            &ref_str,
                            gui_mult,
                            hand_mult,
                            has_outline,
                            outline_color,
                            rainbow_outline,
                        );
                        obj.insert(k, Value::String(rw));
                    } else if let Some(child) = obj.get_mut(&k) {
                        walk_item_definition(
                            ws,
                            target,
                            prefix,
                            model_map,
                            tex_map,
                            child,
                            gui_mult,
                            hand_mult,
                            has_outline,
                            outline_color,
                            rainbow_outline,
                        );
                    }
                }
            }
            Value::Array(arr) => {
                for item in arr {
                    walk_item_definition(
                        ws,
                        target,
                        prefix,
                        model_map,
                        tex_map,
                        item,
                        gui_mult,
                        hand_mult,
                        has_outline,
                        outline_color,
                        rainbow_outline,
                    );
                }
            }
            _ => {}
        }
    }

    if target.pack_format >= 46 {
        let def_path = format!("assets/minecraft/items/{model_slug}.json");
        let mut def_obj = ws
            .try_parse_json(&def_path)
            .filter(|v| v.is_object())
            .unwrap_or_else(|| {
                json!({
                    "model": {
                        "type": "minecraft:model",
                        "model": model_integrity::default_item_model(
                            target.pack_format,
                            model_slug,
                            ws.exists(&format!("assets/minecraft/models/item/{model_slug}.json")),
                        )
                    }
                })
            });
        walk_item_definition(
            ws,
            target,
            &prefix,
            &mut model_map,
            &mut tex_map,
            &mut def_obj,
            gui_mult,
            hand_mult,
            has_outline,
            outline_color,
            rainbow_outline,
        );
        ws.write_json(&def_path, &def_obj, true, true);
        true
    } else {
        let orig_ref = format!("minecraft:item/{model_slug}");
        let priv_ref = rewrite_model(
            ws,
            target,
            &prefix,
            &mut model_map,
            &mut tex_map,
            &orig_ref,
            gui_mult,
            hand_mult,
            has_outline,
            outline_color,
            rainbow_outline,
        );
        let priv_tail = priv_ref.strip_prefix("minecraft:").unwrap_or(&priv_ref);
        let priv_path = format!("assets/minecraft/models/{priv_tail}.json");
        let Ok(bytes) = ws.read_bytes(&priv_path) else {
            return false;
        };
        ws.write_bytes(
            &format!("assets/minecraft/models/item/{model_slug}.json"),
            bytes,
            true,
        );
        true
    }
}

fn scale_display(
    ws: &PackWorkspace<'_>,
    target: &TargetProfile,
    model: &mut Value,
    gui_mult: f64,
    hand_mult: f64,
) {
    let mut display = resolve_inherited_field(ws, target, model, "display");
    let original = display.clone();
    let contexts: Vec<(&str, f64)> = if target.pack_format <= 1 {
        vec![
            ("gui", gui_mult),
            ("firstperson", hand_mult),
            ("thirdperson", hand_mult),
            ("ground", hand_mult),
        ]
    } else {
        vec![
            ("gui", gui_mult),
            ("firstperson_righthand", hand_mult),
            ("firstperson_lefthand", hand_mult),
            ("thirdperson_righthand", hand_mult),
            ("thirdperson_lefthand", hand_mult),
            ("ground", hand_mult),
        ]
    };

    for (ctx, mult) in contexts {
        if (mult - 1.0).abs() <= 0.001 {
            continue;
        }
        if !display.contains_key(ctx) && ctx.contains("lefthand") {
            let right_key = ctx.replace("lefthand", "righthand");
            if let Some(right_node) = original.get(&right_key) {
                display.insert(ctx.to_string(), right_node.clone());
            }
        }
        let mut tr = display
            .get(ctx)
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        let mut cur = [1.0, 1.0, 1.0];
        if let Some(arr) = tr.get("scale").and_then(|v| v.as_array())
            && arr.len() >= 3
        {
            for i in 0..3 {
                cur[i] = arr[i].as_f64().unwrap_or(1.0);
            }
        }
        let r4 = |v: f64| (v.clamp(0.0, 4.0) * 10000.0).round() / 10000.0;
        tr.insert(
            "scale".to_string(),
            json!([r4(cur[0] * mult), r4(cur[1] * mult), r4(cur[2] * mult)]),
        );
        display.insert(ctx.to_string(), Value::Object(tr));
    }

    if let Some(mobj) = model.as_object_mut() {
        mobj.insert("display".to_string(), Value::Object(display));
    }
}

fn resolve_inherited_field(
    ws: &PackWorkspace<'_>,
    target: &TargetProfile,
    model: &Value,
    field: &str,
) -> Map<String, Value> {
    let mut seen = HashSet::new();
    resolve_inherited_inner(ws, target, model, field, &mut seen)
}

fn resolve_inherited_inner(
    ws: &PackWorkspace<'_>,
    target: &TargetProfile,
    model: &Value,
    field: &str,
    seen: &mut HashSet<String>,
) -> Map<String, Value> {
    let mut merged = Map::new();
    if let Some(parent) = model.get("parent").and_then(|v| v.as_str())
        && seen.len() < 48
        && seen.insert(parent.to_string())
    {
        let (pns, pname) = split_ref(parent);
        if let Some(parent_node) = load_model_node(ws, target, &pns, &pname) {
            for (k, v) in resolve_inherited_inner(ws, target, &parent_node, field, seen) {
                merged.insert(k, v);
            }
        } else if field == "display" {
            let prof_kind = if parent.contains("handheld_rod") {
                "profile_5"
            } else if parent.contains("handheld") {
                "profile_2"
            } else {
                "profile_0"
            };
            let era_key = if target.pack_format <= 1 {
                "legacy"
            } else {
                "modern"
            };
            if let Ok(db) = PackAssetCatalog::read_catalog_json("item-display.json")
                && let Some(d_root) = db
                    .get("profiles")
                    .and_then(|p| p.get(prof_kind))
                    .and_then(|k| k.get(era_key))
                    .and_then(|e| e.as_object())
            {
                for (k, v) in d_root {
                    merged.insert(k.clone(), v.clone());
                }
            }
        }
    }
    if let Some(local) = model.get(field).and_then(|v| v.as_object()) {
        for (k, v) in local {
            merged.insert(k.clone(), v.clone());
        }
    }
    merged
}

fn load_model_node(
    ws: &PackWorkspace<'_>,
    target: &TargetProfile,
    ns: &str,
    name: &str,
) -> Option<Value> {
    let path = format!("assets/{ns}/models/{name}.json");
    if let Some(ws_obj) = ws.try_parse_json(&path).filter(|v| v.is_object()) {
        return Some(ws_obj);
    }
    if ns != "minecraft" {
        return None;
    }
    let preferred_era = era_of(target.pack_format);
    let mut eras = vec![preferred_era];
    for e in ["middle", "transition", "lastclassic", "modern", "preflatten", "legacy"] {
        if !eras.contains(&e) {
            eras.push(e);
        }
    }
    for era in eras {
        if let Some(bytes) = PackAssetCatalog::try_read_custom_item_resource(
            &format!("assets/minecraft/models/{name}.json"),
            era,
        ) && let Ok(val) = serde_json::from_slice::<Value>(bytes)
            && val.is_object()
        {
            return Some(val);
        }
    }

    let parent_ref = if name.ends_with("_sword")
        || name.ends_with("_axe")
        || name.ends_with("_pickaxe")
        || name.ends_with("_shovel")
        || name.ends_with("_hoe")
    {
        "minecraft:item/handheld"
    } else if name.contains("fishing_rod") {
        "minecraft:item/handheld_rod"
    } else {
        "minecraft:item/generated"
    };
    let tex_sub = if name.starts_with("item/") {
        name.to_string()
    } else {
        format!("item/{name}")
    };
    Some(json!({
        "parent": parent_ref,
        "textures": { "layer0": format!("minecraft:{tex_sub}") }
    }))
}

fn load_texture_bytes(
    ws: &PackWorkspace<'_>,
    format: i32,
    ns: &str,
    name: &str,
) -> (Option<Vec<u8>>, Option<String>) {
    let rel = format!("assets/{ns}/textures/{name}.png");
    if ws.exists(&rel) {
        let mc = if ws.exists(&format!("{rel}.mcmeta")) {
            ws.read_text(&format!("{rel}.mcmeta")).ok()
        } else {
            None
        };
        return (ws.read_bytes(&rel).ok(), mc);
    }
    let pref = era_of(format);
    let mut eras = vec![pref];
    for e in ["middle", "transition", "lastclassic", "modern", "preflatten", "legacy"] {
        if !eras.contains(&e) {
            eras.push(e);
        }
    }
    for era in eras {
        if let Some(png) = PackAssetCatalog::try_read_custom_item_resource(&rel, era) {
            let mc = PackAssetCatalog::try_read_custom_item_resource(&format!("{rel}.mcmeta"), era)
                .map(|b| String::from_utf8_lossy(b).into_owned());
            return (Some(png.to_vec()), mc);
        }
    }
    (None, None)
}

fn apply_rename(ws: &mut PackWorkspace<'_>, format: i32, translation_key: &str, new_name: &str) {
    for locale in ["zh_cn", "en_us"] {
        if format >= 4 {
            let path = format!("assets/minecraft/lang/{locale}.json");
            let mut obj = ws
                .try_parse_json(&path)
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();
            obj.insert(
                translation_key.to_string(),
                Value::String(new_name.to_string()),
            );
            ws.write_json(&path, &Value::Object(obj), true, true);
        } else {
            let alt = if locale == "zh_cn" { "zh_CN" } else { "en_US" };
            for code in [locale, alt] {
                let path = format!("assets/minecraft/lang/{code}.lang");
                let prefix = format!("{translation_key}=");
                let mut lines: Vec<String> = if ws.exists(&path) {
                    ws.read_text(&path)
                        .unwrap_or_default()
                        .split('\n')
                        .map(|l| l.trim_end_matches('\r').to_string())
                        .filter(|l| !l.starts_with(&prefix))
                        .collect()
                } else {
                    Vec::new()
                };
                lines.push(format!("{translation_key}={new_name}"));
                ws.write_text(&path, format!("{}\n", lines.join("\n")), true);
            }
        }
    }
}

fn normalize_scale(raw: Option<f64>) -> f64 {
    let Some(v) = raw else {
        return 1.0;
    };
    let val = if v > 10.0 { v / 100.0 } else { v };
    val.clamp(0.25, 4.0)
}

fn era_of(format: i32) -> &'static str {
    if format <= 1 {
        "legacy"
    } else if format < 4 {
        "preflatten"
    } else if format == 4 {
        "early"
    } else if format == 13 {
        "pottery"
    } else if format == 42 {
        "lastclassic"
    } else if format < 46 {
        "middle"
    } else {
        "modern"
    }
}

fn resolve_legacy_texture_name(modern_model: &str) -> &str {
    match modern_model {
        "diamond_sword" => "diamond_sword",
        "golden_sword" => "gold_sword",
        "wooden_sword" => "wood_sword",
        other => other,
    }
}

fn split_ref(reference: &str) -> (String, String) {
    match reference.find(':') {
        Some(idx) if idx > 0 => (
            reference[..idx].to_string(),
            reference[idx + 1..].to_string(),
        ),
        _ => ("minecraft".to_string(), reference.to_string()),
    }
}

fn crop_first_frame_if_strip(raw: Vec<u8>) -> Vec<u8> {
    if let Some((img, _, _)) = RgbaImage::try_decode(&raw)
        && img.width > 0
        && img.height > img.width
        && img.height % img.width == 0
    {
        return img.crop(0, 0, img.width, img.width).to_png_bytes(false);
    }
    raw
}

fn load_preview_png(ws: &PackWorkspace<'_>, format: i32, tex_ref: &str) -> Option<Vec<u8>> {
    let (ns, name) = split_ref(tex_ref);
    let clean = name.trim_start_matches('/');
    if let (Some(bytes), _) = load_texture_bytes(ws, format, &ns, clean) {
        return Some(crop_first_frame_if_strip(bytes));
    }
    if ns == "minecraft"
        && let Some(bytes) = PackAssetCatalog::try_read_bundle_bytes(&format!("via-items/textures/{clean}.png"))
    {
        return Some(crop_first_frame_if_strip(bytes.to_vec()));
    }
    None
}

fn resolve_tex_var<'a>(textures: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    let mut cur = textures.get(key)?.as_str()?;
    for _ in 0..8 {
        if let Some(var_name) = cur.strip_prefix('#') {
            cur = textures.get(var_name)?.as_str()?;
        } else {
            return Some(cur);
        }
    }
    None
}

/// Resolves a vanilla reference PNG for item preview in StudioPage.
pub fn resolve_preview_texture(
    target: &TargetProfile,
    item_id: &str,
    model_hint: &str,
) -> Option<ResolvedPreviewTexture> {
    let short_id = item_id
        .trim()
        .strip_prefix("minecraft:")
        .unwrap_or_else(|| item_id.trim().split(':').next_back().unwrap_or(""));
    let hint_clean = model_hint
        .trim()
        .strip_prefix("minecraft:")
        .unwrap_or(model_hint.trim());
    let slug = hint_clean.strip_prefix("item/").unwrap_or(if hint_clean.is_empty() {
        short_id
    } else {
        hint_clean
    });
    if slug.is_empty() && short_id.is_empty() {
        return None;
    }

    let ws = PackWorkspace::new(None, None, None, None, None, false);
    let model_name = if hint_clean.starts_with("item/") || hint_clean.starts_with("block/") {
        hint_clean.to_string()
    } else {
        format!("item/{slug}")
    };

    let mut is_handheld = slug.ends_with("_sword")
        || slug.ends_with("_axe")
        || slug.ends_with("_pickaxe")
        || slug.ends_with("_shovel")
        || slug.ends_with("_hoe")
        || slug.contains("fishing_rod")
        || slug == "mace"
        || slug == "trident"
        || slug == "blaze_rod"
        || slug == "stick";
    let mut is_block = false;
    let mut merged_textures = Map::new();

    if let Some(root_model) = load_model_node(&ws, target, "minecraft", &model_name) {
        let mut chain: Vec<Value> = Vec::new();
        let mut cur = Some(root_model);
        let mut seen = HashSet::new();
        while let Some(node) = cur {
            if let Some(parent) = node.get("parent").and_then(|v| v.as_str()) {
                if parent.contains("handheld") {
                    is_handheld = true;
                }
                if parent.starts_with("block/") || parent.starts_with("minecraft:block/") {
                    is_block = true;
                }
                let next = if seen.len() < 16 && seen.insert(parent.to_string()) {
                    let (pns, pname) = split_ref(parent);
                    load_model_node(&ws, target, &pns, &pname)
                } else {
                    None
                };
                chain.push(node);
                cur = next;
            } else {
                chain.push(node);
                cur = None;
            }
        }
        for node in chain.into_iter().rev() {
            if let Some(tex) = node.get("textures").and_then(|v| v.as_object()) {
                for (k, v) in tex {
                    merged_textures.insert(k.clone(), v.clone());
                }
            }
        }
    }

    let candidate_keys = if is_block {
        ["top", "up", "all", "end", "side", "front", "north", "particle", "layer0"]
    } else {
        ["layer0", "texture", "all", "top", "front", "side", "particle", "layer1", ""]
    };

    let mut primary_png: Option<Vec<u8>> = None;
    for key in candidate_keys {
        if key.is_empty() {
            continue;
        }
        if let Some(tex_ref) = resolve_tex_var(&merged_textures, key)
            && let Some(bytes) = load_preview_png(&ws, target.pack_format, tex_ref)
        {
            if tex_ref.contains("block/") {
                is_block = true;
            }
            primary_png = Some(bytes);
            break;
        }
    }

    if primary_png.is_none() {
        for cand in [
            format!("item/{slug}"),
            format!("item/{short_id}"),
            format!("block/{slug}"),
            format!("block/{short_id}"),
        ] {
            if let Some(bytes) = load_preview_png(&ws, target.pack_format, &cand) {
                if cand.starts_with("block/") {
                    is_block = true;
                }
                primary_png = Some(bytes);
                break;
            }
        }
    }

    let texture_png = primary_png?;
    let mut side_png = None;
    if is_block {
        for side_key in ["side", "north", "front", "all", "particle"] {
            if let Some(tex_ref) = resolve_tex_var(&merged_textures, side_key)
                && let Some(bytes) = load_preview_png(&ws, target.pack_format, tex_ref)
            {
                side_png = Some(bytes);
                break;
            }
        }
    }

    Some(ResolvedPreviewTexture {
        texture_png,
        side_png,
        is_block,
        is_handheld,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target_profile::TargetProfiles;

    #[test]
    fn resolve_preview_texture_handles_items_blocks_and_via_assets() {
        let target = TargetProfiles::get("1.21.10").unwrap();
        let sword = resolve_preview_texture(target, "minecraft:diamond_sword", "item/diamond_sword")
            .expect("diamond_sword texture");
        assert!(!sword.is_block);
        assert!(sword.is_handheld);
        assert!(sword.texture_png.starts_with(b"\x89PNG"));

        let planks = resolve_preview_texture(target, "minecraft:oak_planks", "item/oak_planks")
            .expect("oak_planks block texture");
        assert!(planks.is_block);
        assert!(planks.texture_png.starts_with(b"\x89PNG"));

        let compass = resolve_preview_texture(target, "minecraft:compass", "item/compass")
            .expect("compass texture");
        assert!(!compass.is_block);
        assert!(compass.texture_png.starts_with(b"\x89PNG"));

        let mace = resolve_preview_texture(target, "minecraft:mace", "item/mace")
            .expect("mace texture via-items");
        assert!(mace.is_handheld);
        assert!(mace.texture_png.starts_with(b"\x89PNG"));
    }
}
