use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::error::CancellationToken;
use crate::io::PackWorkspace;
use crate::resources::PackAssetCatalog;
use crate::target_profile::TargetProfile;

#[derive(Clone)]
struct IntegrityProfile {
    version: String,
    models: HashMap<String, Map<String, Value>>,
    roots: HashSet<String>,
    textures: HashSet<String>,
    sprites: HashSet<String>,
}

static RAW_PROFILES_BY_FORMAT: LazyLock<BTreeMap<i32, String>> = LazyLock::new(load_profile_index);
static PARSED_CACHE: LazyLock<Mutex<HashMap<i32, IntegrityProfile>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static MODERN_DEFAULTS: LazyLock<HashMap<String, HashSet<String>>> =
    LazyLock::new(load_modern_defaults);
static LEGACY_DEFAULTS: LazyLock<HashMap<String, String>> = LazyLock::new(load_legacy_defaults);

fn load_profile_index() -> BTreeMap<i32, String> {
    let mut dict = BTreeMap::new();
    let Some(bytes) = PackAssetCatalog::try_read_catalog_bytes("model-integrity.jsonl") else {
        return dict;
    };
    let text = String::from_utf8_lossy(bytes);
    for line in text.split('\n') {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.trim().is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("{\"format\":")
            && let Some(comma) = rest.find(',')
            && let Ok(fmt) = rest[..comma].parse::<i32>()
        {
            dict.insert(fmt, trimmed.to_string());
        }
    }
    dict
}

fn get_profile(pack_format: i32) -> Option<IntegrityProfile> {
    let mut matched = -1;
    for &k in RAW_PROFILES_BY_FORMAT.keys() {
        if k <= pack_format {
            matched = k;
        } else {
            break;
        }
    }
    if matched < 0 {
        return None;
    }

    let mut cache = PARSED_CACHE.lock().unwrap();
    if let Some(cached) = cache.get(&matched) {
        return Some(cached.clone());
    }

    let raw = RAW_PROFILES_BY_FORMAT.get(&matched)?;
    let doc: Value = serde_json::from_str(raw).ok()?;
    let obj = doc.as_object()?;
    let version = obj
        .get("version")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| matched.to_string());

    let mut models = HashMap::new();
    if let Some(m) = obj.get("models").and_then(|v| v.as_object()) {
        for (k, v) in m {
            if let Some(mo) = v.as_object() {
                models.insert(k.clone(), mo.clone());
            }
        }
    }
    let mut roots = HashSet::new();
    if let Some(arr) = obj.get("roots").and_then(|v| v.as_array()) {
        for r in arr {
            if let Some(s) = r.as_str() {
                roots.insert(s.to_string());
            }
        }
    }
    let mut textures = HashSet::new();
    if let Some(arr) = obj.get("textures").and_then(|v| v.as_array()) {
        for t in arr {
            if let Some(s) = t.as_str() {
                textures.insert(s.to_string());
            }
        }
    }
    let mut sprites = HashSet::new();
    if let Some(arr) = obj.get("sprites").and_then(|v| v.as_array()) {
        for s in arr {
            if let Some(ss) = s.as_str() {
                sprites.insert(ss.to_string());
            }
        }
    }

    let prof = IntegrityProfile {
        version,
        models,
        roots,
        textures,
        sprites,
    };
    cache.insert(matched, prof.clone());
    Some(prof)
}

fn load_modern_defaults() -> HashMap<String, HashSet<String>> {
    let mut res = HashMap::new();
    let Some(bytes) = PackAssetCatalog::try_read_catalog_bytes("modern-defaults.json") else {
        return res;
    };
    if let Ok(Value::Object(obj)) = serde_json::from_slice::<Value>(bytes) {
        for (k, v) in obj {
            if let Value::Array(arr) = v {
                let mut set = HashSet::new();
                for item in arr {
                    if let Some(s) = item.as_str() {
                        set.insert(s.to_ascii_lowercase());
                    }
                }
                res.insert(k, set);
            }
        }
    }
    res
}

fn load_legacy_defaults() -> HashMap<String, String> {
    let mut res = HashMap::new();
    let Some(bytes) = PackAssetCatalog::try_read_catalog_bytes("legacy-defaults.json") else {
        return res;
    };
    if let Ok(Value::Object(obj)) = serde_json::from_slice::<Value>(bytes) {
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                res.insert(k, s.to_string());
            }
        }
    }
    res
}

pub fn is_native_texture(target_format: i32, id: &str) -> bool {
    let Some(norm) = normalize_resource_id(Some(id)) else {
        return false;
    };
    let Some(profile) = get_profile(target_format) else {
        return false;
    };
    profile.textures.contains(&norm)
}

pub fn try_get_native_model(target_format: i32, id: &str) -> Option<Map<String, Value>> {
    let norm = normalize_resource_id(Some(id))?;
    let profile = get_profile(target_format)?;
    profile.models.get(&norm).cloned()
}

/// 目标版本下某物品的默认模型引用。
///
/// 1.21.4（format 46）起原版移除了方块物品的 `models/item/<方块>.json`，方块物品的
/// `items/<方块>.json` 默认分支直接指向 `minecraft:block/<方块>`。这里按目标版本的原版
/// 模型清单判断：包内自带该 item 模型时保留 `item/<名>`；否则 item 模型不存在而 block
/// 模型存在时改用 `block/<名>`。
pub fn default_item_model(target_format: i32, item: &str, pack_has_item_model: bool) -> String {
    if pack_has_item_model {
        return format!("minecraft:item/{item}");
    }
    if try_get_native_model(target_format, &format!("minecraft:item/{item}")).is_some() {
        return format!("minecraft:item/{item}");
    }
    if let Some(model) = crate::resources::vanilla_item_model(item)
        && try_get_native_model(target_format, model).is_some()
    {
        return model.to_string();
    }
    if item.ends_with("_spawn_egg")
        && try_get_native_model(target_format, "minecraft:item/template_spawn_egg").is_some()
    {
        return "minecraft:item/template_spawn_egg".to_string();
    }
    if try_get_native_model(target_format, &format!("minecraft:block/{item}")).is_some() {
        return format!("minecraft:block/{item}");
    }
    if item.ends_with("_skull")
        && try_get_native_model(target_format, "minecraft:block/skull").is_some()
    {
        return "minecraft:block/skull".to_string();
    }
    format!("minecraft:item/{item}")
}

/// 递归修正 items 定义树中指向目标版本已不存在的方块物品模型的引用
/// （`minecraft:item/end_stone` → `minecraft:block/end_stone`）。
/// 只处理包内没有对应 `models/item/<名>.json` 的简单物品名，避免误改自定义模型。
pub fn repair_item_definition_models(
    value: &mut Value,
    target_format: i32,
    pack_has_item_model: &mut dyn FnMut(&str) -> bool,
) -> bool {
    match value {
        Value::Object(obj) => {
            let mut changed = false;
            if obj.get("type").and_then(|v| v.as_str()) == Some("minecraft:model")
                && let Some(Value::String(model)) = obj.get_mut("model")
                && let Some(name) = model.strip_prefix("minecraft:item/")
                && !name.contains('/')
            {
                let replacement = default_item_model(target_format, name, pack_has_item_model(name));
                if replacement != *model {
                    *model = replacement;
                    changed = true;
                }
            }
            for child in obj.values_mut() {
                changed |= repair_item_definition_models(child, target_format, pack_has_item_model);
            }
            changed
        }
        Value::Array(items) => {
            let mut changed = false;
            for child in items {
                changed |= repair_item_definition_models(child, target_format, pack_has_item_model);
            }
            changed
        }
        _ => false,
    }
}

pub fn normalize_resource_id(value: Option<&str>) -> Option<String> {
    let raw = value?;
    if raw.trim().is_empty() {
        return None;
    }
    let clean = raw.replace('\\', "/");
    let (ns, tail) = match clean.find(':') {
        Some(idx) => (&clean[..idx], &clean[idx + 1..]),
        None => ("minecraft", clean.as_str()),
    };
    if ns.is_empty() || tail.is_empty() {
        return None;
    }
    if !ns
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'))
    {
        return None;
    }
    if !tail
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-' | b'/'))
    {
        return None;
    }
    if tail.split('/').any(|p| p.is_empty() || p == "." || p == "..") {
        return None;
    }
    Some(format!("{ns}:{tail}"))
}

/// 在迁移流程中清理未修改的旧版原版冗余 JSON（防止跨代残留引用导致缺失贴图）。
pub fn prune_unmodified_stock_defaults(
    ws: &mut PackWorkspace<'_>,
    source_format: Option<i32>,
    target: &TargetProfile,
    warnings: &mut Vec<String>,
) {
    let src = source_format.unwrap_or(target.pack_format);
    let check_modern = src >= 4 && (target.pack_format < 2 || (src < 46 && target.pack_format >= 46));
    let check_legacy = src == 1 && target.pack_format >= 4;
    if !check_modern && !check_legacy {
        return;
    }

    let candidates: Vec<String> = ws
        .list_files(Some("assets/"), Some(".json"))
        .into_iter()
        .filter(|p| p.contains("/models/") || p.contains("/blockstates/"))
        .collect();

    let mut pruned = 0usize;
    for path in candidates {
        let Some(node) = ws.try_parse_json(&path) else {
            continue;
        };
        let sha = canonical_json_sha256(&node);
        let is_stock = MODERN_DEFAULTS
            .get(&path)
            .is_some_and(|hashes| hashes.contains(&sha))
            || LEGACY_DEFAULTS
                .get(&path)
                .is_some_and(|leg| leg.eq_ignore_ascii_case(&sha));
        if is_stock {
            ws.delete(&path, false);
            pruned += 1;
        }
    }
    if pruned > 0 {
        warnings.push(format!(
            "原版指纹去重：移除 {pruned} 个与原版完全一致的冗余模型/方块状态 JSON，避免跨版本引用失效变成紫黑块。"
        ));
    }
}

/// 执行完整模型几何校验、父模型/贴图槽修复与 1.19.3+ 方块图集补充登记。
pub fn repair_integrity(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    warnings: &mut Vec<String>,
    ct: &CancellationToken,
) -> usize {
    if target.pack_format < 4 {
        return 0;
    }
    let Some(profile) = get_profile(target.pack_format) else {
        return 0;
    };

    let mut textures = profile.textures.clone();
    for tex in ws.list_files(Some("assets/"), Some(".png")) {
        let rel = &tex["assets/".len()..];
        let Some(idx) = rel.find("/textures/") else {
            continue;
        };
        let ns = &rel[..idx];
        let tail = &rel[idx + "/textures/".len()..rel.len() - ".png".len()];
        if let Some(id) = normalize_resource_id(Some(&format!("{ns}:{tail}"))) {
            textures.insert(id);
        }
    }

    let mut roots = profile.roots.clone();
    let mut pack_models: HashMap<String, Map<String, Value>> = HashMap::new();
    let mut invalid_count = 0usize;

    for json_path in ws.list_files(Some("assets/"), Some(".json")) {
        if ct.is_cancelled() {
            return invalid_count;
        }
        if !json_path.starts_with("assets/") {
            continue;
        }
        let rel = &json_path["assets/".len()..];
        if let Some(mod_idx) = rel.find("/models/") {
            let ns = &rel[..mod_idx];
            if ns.contains('/') {
                continue;
            }
            let tail = &rel[mod_idx + "/models/".len()..rel.len() - ".json".len()];
            let Some(model_id) = normalize_resource_id(Some(&format!("{ns}:{tail}"))) else {
                continue;
            };

            let parsed = ws.try_parse_json(&json_path);
            let obj_opt = parsed.as_ref().and_then(|v| v.as_object()).cloned();
            let valid = obj_opt.as_ref().is_some_and(is_geometry_valid);
            if !valid {
                if profile.models.contains_key(&model_id) {
                    ws.delete(&json_path, true);
                    invalid_count += 1;
                }
                continue;
            }
            let node = obj_opt.unwrap();
            if model_id.starts_with("minecraft:item/") || tail.starts_with("item/") {
                roots.insert(model_id.clone());
            }
            collect_model_refs_obj(&node, &mut roots);
            pack_models.insert(model_id, node);
        } else if rel.contains("/blockstates/") || rel.contains("/items/") {
            if let Some(other) = ws.try_parse_json(&json_path) {
                collect_model_refs(&other, &mut roots);
            }
        }
    }

    let mut fixed_models = 0usize;
    let initial_models: Vec<(String, Map<String, Value>)> =
        pack_models.iter().map(|(k, v)| (k.clone(), v.clone())).collect();

    // 1. 修复缺失父链与裸纹理名（如将 face texture: "side" 修为 "#side"）
    for (model_id, original) in initial_models {
        if ct.is_cancelled() {
            return invalid_count + fixed_models;
        }
        let mut model = original;
        let mut changed = false;

        if let Some(parent_str) = model.get("parent").and_then(|v| v.as_str()).map(str::to_string)
            && let Some(parent_id) = normalize_resource_id(Some(&parent_str))
        {
            if !parent_id.starts_with("minecraft:builtin/")
                && !pack_models.contains_key(&parent_id)
                && !profile.models.contains_key(&parent_id)
            {
                if let Some(ref_model) = profile.models.get(&model_id)
                    && let Some(ref_parent) = ref_model.get("parent").filter(|v| v.is_string() || v.is_number() || v.is_boolean() || v.is_null())
                {
                    model.insert("parent".to_string(), ref_parent.clone());
                    changed = true;
                } else if model.get("elements").is_some_and(|v| v.is_array()) {
                    model.shift_remove("parent");
                    changed = true;
                }
            }
        }

        if model_id.starts_with("minecraft:block/")
            && !model.contains_key("parent")
            && model.get("elements").is_some_and(|v| v.is_array())
            && let Some(native_block) = profile.models.get(&model_id)
            && is_ancestor_block_block(native_block, &profile.models)
        {
            let fallback_parent = native_block
                .get("parent")
                .and_then(|v| v.as_str())
                .unwrap_or("minecraft:block/block")
                .to_string();
            model.insert("parent".to_string(), Value::String(fallback_parent));
            changed = true;
        }

        let keys: HashSet<String> = model
            .get("textures")
            .and_then(|v| v.as_object())
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default();
        if !keys.is_empty()
            && let Some(Value::Array(elems)) = model.get_mut("elements")
        {
            for el in elems.iter_mut() {
                let Some(faces) = el.get_mut("faces").and_then(|v| v.as_object_mut()) else {
                    continue;
                };
                for (_, face_val) in faces.iter_mut() {
                    let Some(face_obj) = face_val.as_object_mut() else {
                        continue;
                    };
                    if let Some(t) = face_obj.get("texture").and_then(|v| v.as_str()).map(str::to_string)
                        && !t.starts_with('#')
                        && keys.contains(&t)
                        && normalize_resource_id(Some(&t)).is_none_or(|norm_t| !textures.contains(&norm_t))
                    {
                        face_obj.insert("texture".to_string(), Value::String(format!("#{t}")));
                        changed = true;
                    }
                }
            }
        }

        if changed {
            ws.write_json(&to_model_path(&model_id), &Value::Object(model.clone()), true, true);
            pack_models.insert(model_id, model);
            fixed_models += 1;
        }
    }

    // 2. 修复缺失的贴图槽绑定（#top -> #up, #bottom -> #down, #body -> #side 等）
    for _pass in 0..3 {
        let mut edited_this_pass = false;
        let roots_snapshot: Vec<String> = roots.iter().cloned().collect();
        for root_id in roots_snapshot {
            let Some(reference) = profile.models.get(&root_id) else {
                continue;
            };
            let resolved = resolve_model(&root_id, false, &pack_models, &profile.models);
            if !resolved.parents.iter().any(|p| pack_models.contains_key(p)) {
                continue;
            }

            let native_resolved = resolve_model(&root_id, true, &pack_models, &profile.models);
            let existing_model = pack_models.get(&root_id).cloned();
            let mut current = existing_model.clone().unwrap_or_else(|| reference.clone());
            current.shift_remove("slots");

            let mut needed_slots: HashSet<String> = resolved.slots.iter().cloned().collect();
            if !resolved.slots.is_empty()
                && let Some(last_p) = resolved.parents.last()
                && profile.models.contains_key(last_p)
            {
                needed_slots.insert("#particle".to_string());
            }
            for k in resolved.textures.keys() {
                if k == "particle" || k.starts_with("layer") {
                    needed_slots.insert(format!("#{k}"));
                }
            }

            let native_used: HashSet<String> = native_resolved
                .slots
                .iter()
                .filter_map(|s| bind_texture(s, &native_resolved.textures))
                .collect();

            let mut added_bindings: Vec<(String, String)> = Vec::new();
            for slot in &needed_slots {
                if !slot.starts_with('#') {
                    continue;
                }
                let key = &slot[1..];
                if bind_texture(slot, &resolved.textures).is_some_and(|b| textures.contains(&b)) {
                    continue;
                }
                let alt_key = match key {
                    "body" => "side",
                    "bottom" => "down",
                    "down" => "bottom",
                    "up" => "top",
                    "top" => "up",
                    "texture" => "all",
                    _ => key,
                };
                let candidate = bind_texture(&format!("#{key}"), &native_resolved.textures)
                    .or_else(|| bind_texture(&format!("#{alt_key}"), &native_resolved.textures))
                    .or_else(|| {
                        if native_used.len() == 1 {
                            native_used.iter().next().cloned()
                        } else {
                            None
                        }
                    });
                if let Some(c) = candidate
                    && textures.contains(&c)
                {
                    added_bindings.push((key.to_string(), c));
                }
            }

            if !added_bindings.is_empty()
                && !(existing_model.is_none() && reference.contains_key("slots"))
            {
                let tex_entry = current
                    .entry("textures".to_string())
                    .or_insert_with(|| Value::Object(Map::new()));
                if !tex_entry.is_object() {
                    *tex_entry = Value::Object(Map::new());
                }
                if let Some(tex_map) = tex_entry.as_object_mut() {
                    for (bk, bv) in added_bindings {
                        tex_map.insert(bk, Value::String(bv));
                    }
                }
                ws.write_json(&to_model_path(&root_id), &Value::Object(current.clone()), true, true);
                pack_models.insert(root_id, current);
                fixed_models += 1;
                edited_this_pass = true;
            }
        }
        if !edited_this_pass {
            break;
        }
    }

    // 3. ≥1.19.3 方块图集自动登记（item/block 目录以外被模型引用的自定义贴图）
    let mut injected_sprites = 0usize;
    if target.pack_format >= 12 {
        let mut registered = profile.sprites.clone();
        for tex in &textures {
            let tail = tex.find(':').map(|i| &tex[i + 1..]).unwrap_or(tex.as_str());
            if tail.starts_with("block/") || tail.starts_with("item/") {
                registered.insert(tex.clone());
            }
        }

        const BLOCKS_ATLAS_PATH: &str = "assets/minecraft/atlases/blocks.json";
        let mut atlas_obj = if ws.exists(BLOCKS_ATLAS_PATH) {
            let parsed = ws
                .try_parse_json(BLOCKS_ATLAS_PATH)
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_else(|| {
                    let mut m = Map::new();
                    m.insert("sources".to_string(), Value::Array(Vec::new()));
                    m
                });
            if !parsed.get("sources").is_some_and(|v| v.is_array()) {
                return invalid_count + fixed_models;
            }
            parsed
        } else {
            let mut m = Map::new();
            m.insert("sources".to_string(), Value::Array(Vec::new()));
            m
        };

        collect_atlas_sprites(&atlas_obj, &textures, &mut registered);
        let mut missing_sprites = BTreeSet::new();
        for root_id in &roots {
            let resolved = resolve_model(root_id, false, &pack_models, &profile.models);
            if !resolved.parents.iter().any(|p| pack_models.contains_key(p)) {
                continue;
            }
            let mut used_slots = resolved.slots.clone();
            if !resolved.slots.is_empty()
                && let Some(lp) = resolved.parents.last()
                && profile.models.contains_key(lp)
            {
                used_slots.push("#particle".to_string());
            }
            for k in resolved.textures.keys() {
                if k == "particle" || k.starts_with("layer") {
                    used_slots.push(format!("#{k}"));
                }
            }
            for slot in used_slots {
                if let Some(tex) = bind_texture(&slot, &resolved.textures)
                    && textures.contains(&tex)
                    && !registered.contains(&tex)
                {
                    missing_sprites.insert(tex);
                }
            }
        }

        if !missing_sprites.is_empty() {
            if let Some(Value::Array(sources)) = atlas_obj.get_mut("sources") {
                for tex in missing_sprites {
                    let mut entry = Map::new();
                    entry.insert("type".to_string(), Value::String("minecraft:single".to_string()));
                    entry.insert("resource".to_string(), Value::String(tex.clone()));
                    entry.insert("sprite".to_string(), Value::String(tex));
                    sources.push(Value::Object(entry));
                    injected_sprites += 1;
                }
            }
            ws.write_json(BLOCKS_ATLAS_PATH, &Value::Object(atlas_obj), true, true);
        }
    }

    if invalid_count + fixed_models + injected_sprites > 0 {
        warnings.push(format!(
            "模型与图集自检（参考官方 {}）：清理异常模型 {invalid_count} 个，修复贴图绑定/父模型 {fixed_models} 个，补充方块图集登记 {injected_sprites} 项。",
            profile.version
        ));
    }
    invalid_count + fixed_models + injected_sprites
}

/// 1.8.9 及更早降级专用：展开同时包含 parent 和 elements 的模型，保留继承属性。
pub fn flatten_standalone_models_for_legacy(ws: &mut PackWorkspace<'_>) -> usize {
    let mut all: HashMap<String, (String, Map<String, Value>)> = HashMap::new();
    for path in ws.list_files(Some("assets/"), Some(".json")) {
        let Some(mod_idx) = path.find("/models/") else {
            continue;
        };
        let ns = &path["assets/".len()..mod_idx];
        if ns.contains('/') {
            continue;
        }
        let tail = &path[mod_idx + "/models/".len()..path.len() - ".json".len()];
        if let Some(id) = normalize_resource_id(Some(&format!("{ns}:{tail}")))
            && let Some(Value::Object(obj)) = ws.try_parse_json(&path)
        {
            all.insert(id, (path, obj));
        }
    }

    let mut count = 0usize;
    let items: Vec<(String, String, Map<String, Value>)> = all
        .iter()
        .map(|(id, (p, o))| (id.clone(), p.clone(), o.clone()))
        .collect();
    for (id, path, obj) in items {
        if !obj.get("elements").is_some_and(|v| v.is_array())
            || !obj.get("parent").is_some_and(|v| v.is_string())
        {
            continue;
        }
        let mut visited = HashSet::new();
        let inherited = resolve_inherited_object(&id, &all, &mut visited);
        let mut updated = obj;
        for field in ["textures", "display", "ambientocclusion"] {
            if let Some(val) = inherited.get(field) {
                updated.insert(field.to_string(), val.clone());
            }
        }
        updated.shift_remove("parent");
        ws.write_json(&path, &Value::Object(updated), true, true);
        count += 1;
    }
    count
}

fn resolve_inherited_object(
    id: &str,
    all: &HashMap<String, (String, Map<String, Value>)>,
    visited: &mut HashSet<String>,
) -> Map<String, Value> {
    if visited.len() >= 64 || !visited.insert(id.to_string()) {
        return Map::new();
    }
    let Some((_, model)) = all.get(id) else {
        visited.remove(id);
        return Map::new();
    };
    let parent_id = normalize_resource_id(model.get("parent").and_then(|v| v.as_str()));
    let mut merged = match parent_id {
        Some(p) => resolve_inherited_object(&p, all, visited),
        None => Map::new(),
    };

    for field in ["textures", "display"] {
        if let Some(Value::Object(src_obj)) = model.get(field) {
            let dst_entry = merged
                .entry(field.to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            if !dst_entry.is_object() {
                *dst_entry = Value::Object(Map::new());
            }
            if let Some(dst_obj) = dst_entry.as_object_mut() {
                for (k, v) in src_obj {
                    dst_obj.insert(k.clone(), v.clone());
                }
            }
        }
    }
    if let Some(ao) = model.get("ambientocclusion") {
        merged.insert("ambientocclusion".to_string(), ao.clone());
    }

    visited.remove(id);
    merged
}

#[derive(Default)]
struct ResolvedModelData {
    textures: HashMap<String, String>,
    slots: Vec<String>,
    parents: Vec<String>,
}

fn resolve_model(
    name: &str,
    native_only: bool,
    pack_models: &HashMap<String, Map<String, Value>>,
    vanilla_models: &HashMap<String, Map<String, Value>>,
) -> ResolvedModelData {
    let mut seen = HashSet::new();
    resolve_model_inner(name, native_only, pack_models, vanilla_models, &mut seen)
}

fn resolve_model_inner(
    name: &str,
    native_only: bool,
    pack_models: &HashMap<String, Map<String, Value>>,
    vanilla_models: &HashMap<String, Map<String, Value>>,
    seen: &mut HashSet<String>,
) -> ResolvedModelData {
    let mut res = ResolvedModelData::default();
    if name.starts_with("minecraft:builtin/") || seen.len() >= 64 || !seen.insert(name.to_string()) {
        return res;
    }

    let from_pack = !native_only && pack_models.contains_key(name);
    let value = if !native_only {
        pack_models.get(name).or_else(|| vanilla_models.get(name))
    } else {
        vanilla_models.get(name)
    };
    let Some(value) = value else {
        seen.remove(name);
        return res;
    };

    if let Some(parent) = normalize_resource_id(value.get("parent").and_then(|v| v.as_str())) {
        let p = resolve_model_inner(&parent, native_only, pack_models, vanilla_models, seen);
        for (tk, tv) in p.textures {
            res.textures.insert(tk, tv);
        }
        res.slots.extend(p.slots);
        res.parents.extend(p.parents);
    }

    if let Some(Value::Object(texs)) = value.get("textures") {
        for (k, v) in texs {
            if let Some(s) = v.as_str() {
                res.textures.insert(k.clone(), s.to_string());
            }
        }
    }

    if let Some(Value::Array(elems)) = value.get("elements") {
        res.slots.clear();
        for el in elems {
            let Some(faces) = el.get("faces").and_then(|v| v.as_object()) else {
                continue;
            };
            for (_, face) in faces {
                if let Some(ft) = face.get("texture").and_then(|v| v.as_str()) {
                    res.slots.push(ft.to_string());
                }
            }
        }
    } else if !from_pack
        && let Some(Value::Array(ref_slots)) = value.get("slots")
    {
        res.slots.clear();
        for s in ref_slots {
            if let Some(st) = s.as_str() {
                res.slots.push(st.to_string());
            }
        }
    }

    res.parents.push(name.to_string());
    seen.remove(name);
    res
}

fn bind_texture(raw: &str, textures: &HashMap<String, String>) -> Option<String> {
    let mut cur = raw.to_string();
    let mut seen = HashSet::new();
    while let Some(key) = cur.strip_prefix('#') {
        if !seen.insert(key.to_string()) {
            return None;
        }
        let next = textures.get(key)?;
        cur = next.clone();
    }
    if cur.to_ascii_lowercase().ends_with(".png") {
        cur.truncate(cur.len() - 4);
    }
    normalize_resource_id(Some(&cur))
}

fn collect_atlas_sprites(
    atlas_obj: &Map<String, Value>,
    all_textures: &HashSet<String>,
    sprites: &mut HashSet<String>,
) {
    let Some(Value::Array(arr)) = atlas_obj.get("sources") else {
        return;
    };
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let ty = obj
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .replace("minecraft:", "");
        if ty == "single" {
            let raw = obj
                .get("sprite")
                .or_else(|| obj.get("resource"))
                .and_then(|v| v.as_str());
            if let Some(id) = normalize_resource_id(raw) {
                sprites.insert(id);
            }
        } else if ty == "directory"
            && let (Some(src), Some(prefix)) = (
                obj.get("source").and_then(|v| v.as_str()),
                obj.get("prefix").and_then(|v| v.as_str()),
            )
        {
            for tex in all_textures {
                if let Some(colon) = tex.find(':') {
                    let ns = &tex[..colon];
                    let path = &tex[colon + 1..];
                    if let Some(rest) = path.strip_prefix(&format!("{src}/")) {
                        sprites.insert(format!("{ns}:{prefix}{rest}"));
                    }
                }
            }
        }
    }
}

fn is_ancestor_block_block(
    model: &Map<String, Value>,
    vanilla_models: &HashMap<String, Map<String, Value>>,
) -> bool {
    let mut cur = model;
    let mut seen = HashSet::new();
    while seen.len() < 32 {
        let Some(p) = normalize_resource_id(cur.get("parent").and_then(|v| v.as_str())) else {
            break;
        };
        if !seen.insert(p.clone()) {
            break;
        }
        if p == "minecraft:block/block" {
            return true;
        }
        let Some(next) = vanilla_models.get(&p) else {
            break;
        };
        cur = next;
    }
    false
}

fn collect_model_refs(node: &Value, roots: &mut HashSet<String>) {
    match node {
        Value::Object(obj) => collect_model_refs_obj(obj, roots),
        Value::Array(arr) => {
            for item in arr {
                collect_model_refs(item, roots);
            }
        }
        _ => {}
    }
}

fn collect_model_refs_obj(obj: &Map<String, Value>, roots: &mut HashSet<String>) {
    for (k, v) in obj {
        if (k == "model" || k == "base")
            && let Some(s) = v.as_str()
        {
            if let Some(id) = normalize_resource_id(Some(s)) {
                roots.insert(id);
            }
        } else {
            collect_model_refs(v, roots);
        }
    }
}

fn is_geometry_valid(value: &Map<String, Value>) -> bool {
    if let Some(p) = value.get("parent")
        && (p.is_object() || p.is_array())
    {
        return false;
    }
    if let Some(t) = value.get("textures") {
        let Some(to) = t.as_object() else {
            return false;
        };
        if to.values().any(|v| v.is_object() || v.is_array()) {
            return false;
        }
    }
    let Some(elems_val) = value.get("elements") else {
        return true;
    };
    let Some(elems) = elems_val.as_array() else {
        return false;
    };
    for el in elems {
        let Some(eo) = el.as_object() else {
            return false;
        };
        for field in ["from", "to"] {
            let Some(coords) = eo.get(field).and_then(|v| v.as_array()) else {
                return false;
            };
            if coords.len() != 3 {
                return false;
            }
            for c in coords {
                let Some(dv) = c.as_f64() else {
                    return false;
                };
                if !dv.is_finite() || !(-16.0..=32.0).contains(&dv) {
                    return false;
                }
            }
        }
    }
    true
}

fn canonical_json_sha256(node: &Value) -> String {
    let canon = canonicalize_json(node);
    let json = serde_json::to_string(&canon).unwrap_or_else(|_| "null".to_string());
    let hash = Sha256::digest(json.as_bytes());
    hex_lower(&hash)
}

fn canonicalize_json(node: &Value) -> Value {
    match node {
        Value::Object(obj) => {
            let mut keys: Vec<&String> = obj.keys().collect();
            keys.sort();
            let mut out = Map::new();
            for k in keys {
                out.insert(k.clone(), canonicalize_json(&obj[k]));
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(canonicalize_json).collect()),
        Value::Number(num) => {
            if let Some(d) = num.as_f64()
                && d.fract() == 0.0
                && d.abs() < 9_007_199_254_740_992.0
            {
                let i = if d == 0.0 { 0i64 } else { d as i64 };
                return Value::Number(serde_json::Number::from(i));
            }
            Value::Number(num.clone())
        }
        _ => node.clone(),
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn to_model_path(model_id: &str) -> String {
    let colon = model_id.find(':').unwrap_or(0);
    format!(
        "assets/{}/models/{}.json",
        &model_id[..colon],
        &model_id[colon + 1..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn block_items_use_block_models_from_1_21_4() {
        assert_eq!(
            default_item_model(75, "end_stone", false),
            "minecraft:block/end_stone"
        );
        assert_eq!(
            default_item_model(69, "end_stone", false),
            "minecraft:block/end_stone"
        );
        assert_eq!(
            default_item_model(75, "diamond_sword", false),
            "minecraft:item/diamond_sword"
        );
        assert_eq!(
            default_item_model(75, "birch_fence", false),
            "minecraft:block/birch_fence_inventory"
        );
        assert_eq!(
            default_item_model(75, "birch_trapdoor", false),
            "minecraft:block/birch_trapdoor_bottom"
        );
        assert_eq!(
            default_item_model(46, "skeleton_spawn_egg", false),
            "minecraft:item/template_spawn_egg"
        );
        assert_eq!(
            default_item_model(75, "skeleton_spawn_egg", false),
            "minecraft:item/skeleton_spawn_egg"
        );
        assert_eq!(
            default_item_model(75, "skeleton_skull", false),
            "minecraft:block/skull"
        );
        assert_eq!(
            default_item_model(75, "end_stone", true),
            "minecraft:item/end_stone"
        );
        assert_eq!(
            default_item_model(15, "end_stone", false),
            "minecraft:item/end_stone"
        );
    }

    #[test]
    fn repair_rewrites_block_item_refs_in_nested_tree() {
        let mut value = json!({
            "model": {
                "type": "minecraft:select",
                "fallback": {
                    "type": "minecraft:range_dispatch",
                    "entries": [
                        { "threshold": 1, "model": { "type": "minecraft:model", "model": "minecraft:item/end_stone" } }
                    ],
                    "fallback": { "type": "minecraft:model", "model": "minecraft:item/bricks" }
                },
                "cases": []
            }
        });
        let mut pack_has = |_: &str| false;
        assert!(repair_item_definition_models(&mut value, 75, &mut pack_has));
        assert_eq!(
            value["model"]["fallback"]["entries"][0]["model"]["model"],
            "minecraft:block/end_stone"
        );
        assert_eq!(
            value["model"]["fallback"]["fallback"]["model"],
            "minecraft:block/bricks"
        );
    }

    #[test]
    fn repair_keeps_pack_models_and_non_block_items() {
        let mut value = json!({
            "model": {
                "type": "minecraft:model",
                "model": "minecraft:item/end_stone"
            }
        });
        let mut pack_has = |_: &str| true;
        assert!(!repair_item_definition_models(&mut value, 75, &mut pack_has));
        assert_eq!(value["model"]["model"], "minecraft:item/end_stone");

        let mut sword = json!({
            "model": { "type": "minecraft:model", "model": "minecraft:item/diamond_sword" }
        });
        let mut no_pack = |_: &str| false;
        assert!(!repair_item_definition_models(&mut sword, 75, &mut no_pack));
        assert_eq!(sword["model"]["model"], "minecraft:item/diamond_sword");
    }
}

