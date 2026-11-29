use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::error::CancellationToken;
use crate::imaging::RgbaImage;
use crate::io::PackWorkspace;
use crate::migrators::model_integrity;
use crate::resources::PackAssetCatalog;
use crate::target_profile::TargetProfile;

const DOWNGRADE_CIT_FOLDER: &str = "assets/minecraft/optifine/cit/rpc_downgrade";
const DOWNGRADE_MODEL_PREFIX: &str = "item/rpc_downgrade_cit/";

static LEGACY_CIT_ITEMS: LazyLock<HashMap<i32, String>> = LazyLock::new(load_legacy_cit_items);
static INV_EXPLICIT_BLOCK: LazyLock<HashMap<String, String>> =
    LazyLock::new(|| load_string_map("tables.json", "inv_block"));
static INV_EXPLICIT_ITEM: LazyLock<HashMap<String, String>> =
    LazyLock::new(|| load_string_map("tables.json", "inv_item"));
static VANILLA_COLORS: LazyLock<HashSet<String>> =
    LazyLock::new(|| load_string_set("tables.json", "colors"));

fn load_legacy_cit_items() -> HashMap<i32, String> {
    let mut res = HashMap::new();
    let Some(bytes) = PackAssetCatalog::try_read_catalog_bytes("legacy-cit-items.json") else {
        return res;
    };
    if let Ok(Value::Object(obj)) = serde_json::from_slice::<Value>(bytes) {
        for (k, v) in obj {
            if let (Ok(num), Some(id)) = (k.parse::<i32>(), v.as_str()) {
                res.insert(num, id.to_string());
            }
        }
    }
    res
}

fn load_string_map(catalog_file: &str, prop: &str) -> HashMap<String, String> {
    let mut res = HashMap::new();
    let Some(bytes) = PackAssetCatalog::try_read_catalog_bytes(catalog_file) else {
        return res;
    };
    if let Ok(Value::Object(root)) = serde_json::from_slice::<Value>(bytes)
        && let Some(Value::Object(obj)) = root.get(prop)
    {
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                res.insert(k.clone(), s.to_string());
            }
        }
    }
    res
}

fn load_string_set(catalog_file: &str, prop: &str) -> HashSet<String> {
    let mut res = HashSet::new();
    let Some(bytes) = PackAssetCatalog::try_read_catalog_bytes(catalog_file) else {
        return res;
    };
    if let Ok(Value::Object(root)) = serde_json::from_slice::<Value>(bytes)
        && let Some(Value::Array(arr)) = root.get(prop)
    {
        for v in arr {
            if let Some(s) = v.as_str() {
                res.insert(s.to_string());
            }
        }
    }
    res
}

/// 尝试将 pre-1.13 数字 CIT items ID（如 items=276）解析为现代物品名列表。
pub fn resolve_numeric_cit_item_ids(raw_value: &str) -> Option<String> {
    let parts: Vec<&str> = raw_value
        .split([' ', '\t', ','])
        .filter(|s| !s.is_empty())
        .collect();
    let mut mapped = Vec::with_capacity(parts.len());
    let mut any_numeric = false;
    for tok in parts {
        let raw = tok.strip_prefix("minecraft:").unwrap_or(tok);
        if let Ok(id) = raw.parse::<i32>() {
            let name = LEGACY_CIT_ITEMS.get(&id)?;
            mapped.push(format!("minecraft:{name}"));
            any_numeric = true;
        } else {
            mapped.push(tok.to_string());
        }
    }
    if any_numeric {
        Some(mapped.join(" "))
    } else {
        Some(raw_value.to_string())
    }
}

/// 当目标版本不支持 native items/*.json (<1.21.4) 时，将包内原生条件定义树降级编译回 OptiFine CIT。
pub fn downgrade_native_items_to_cit(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    warnings: &mut Vec<String>,
    ct: &CancellationToken,
) -> usize {
    if target.use_item_definitions || target.pack_format < 4 {
        return 0;
    }

    let mut item_def_paths: Vec<String> = ws
        .list_files(Some("assets/"), Some(".json"))
        .into_iter()
        .filter(|p| p.contains("/items/"))
        .collect();
    item_def_paths.sort();
    if item_def_paths.is_empty() {
        return 0;
    }

    let mut generated_rules = 0usize;
    let mut removed_defs = 0usize;
    for def_path in item_def_paths {
        if ct.is_cancelled() {
            break;
        }
        let parts: Vec<&str> = def_path.split('/').collect();
        if parts.len() < 4 || parts[2] != "items" {
            continue;
        }
        let ns = parts[1];
        let joined_tail = parts[3..].join("/");
        let item_tail = &joined_tail[..joined_tail.len() - 5];
        let item_id = format!("{ns}:{item_tail}");

        let Some(Value::Object(root)) = ws.try_parse_json(&def_path) else {
            continue;
        };
        let Some(Value::Object(model_node)) = root.get("model") else {
            continue;
        };
        if !is_conditional_tree_obj(model_node) {
            ws.delete(&def_path, false);
            removed_defs += 1;
            continue;
        }

        match compile_model_tree(model_node, target.pack_format >= 8, warnings, &item_id) {
            Ok(compiled_cases) if !compiled_cases.is_empty() => {
                let emitted = emit_cit_for_item(ws, target, &item_id, &compiled_cases);
                generated_rules += emitted;
                ws.delete(&def_path, false);
                removed_defs += 1;
            }
            Ok(_) => {}
            Err(ex) => {
                warnings.push(format!("原版条件模型降级 {item_id}：{ex}；已保留原定义。"));
            }
        }
    }

    if generated_rules > 0 {
        warnings.push(format!(
            "原版条件模型降级：为目标 {} 生成 {generated_rules} 条 OptiFine CIT 规则（清理 {removed_defs} 个高版本 items/*.json），需要 CIT/Forge 兼容客户端生效。",
            target.id
        ));
    }
    generated_rules
}

/// 1.20.5+ CIT 的 components.custom_model_data 等键降级写回 1.20.4- nbt.CustomModelData；<1.13 时模型纹理引用的逆扁平化。
pub fn downgrade_legacy_assets_and_cit(
    ws: &mut PackWorkspace<'_>,
    source_format: i32,
    target: &TargetProfile,
    ct: &CancellationToken,
) -> usize {
    let mut count = 0usize;
    if target.pack_format < 32 && !target.use_item_definitions {
        let prop_paths: Vec<String> = ws
            .list_files(Some("assets/"), Some(".properties"))
            .into_iter()
            .filter(|p| p.contains("/cit/"))
            .collect();
        for prop_path in prop_paths {
            if ct.is_cancelled() {
                break;
            }
            let Ok(text) = ws.read_text(&prop_path) else {
                continue;
            };
            let normalized = text.replace("\r\n", "\n");
            let mut lines: Vec<String> = normalized.split('\n').map(str::to_string).collect();
            let mut changed = false;
            for line_ref in &mut lines {
                let line = line_ref.trim();
                let Some(eq) = line.find('=') else {
                    continue;
                };
                if eq == 0 {
                    continue;
                }
                let key = line[..eq].trim();
                let val = line[eq + 1..].trim();
                if matches!(
                    key,
                    "components.custom_model_data"
                        | "components.minecraft:custom_model_data"
                        | "components.custom_model_data.floats.0"
                        | "components.minecraft:custom_model_data.floats.0"
                ) {
                    *line_ref = format!("nbt.CustomModelData={val}");
                    changed = true;
                } else if matches!(key, "items" | "matchItems") && target.pack_format >= 4 {
                    if let Some(mapped) = resolve_numeric_cit_item_ids(val)
                        && mapped != val
                    {
                        *line_ref = format!("{key}={mapped}");
                        changed = true;
                    }
                }
            }
            if changed {
                let mut out = lines.join("\n");
                out.push('\n');
                ws.write_text(&prop_path, out, false);
                count += 1;
            }
        }
    }

    // <1.13（pack_format < 4）降级：反扁平化模型贴图引用并聚合分色 blockstate
    if source_format >= 4 && target.pack_format < 4 {
        let mut merged_blockstates: HashMap<String, Vec<(String, Value)>> = HashMap::new();
        for json_path in ws.list_files(Some("assets/minecraft/"), Some(".json")) {
            if ct.is_cancelled() {
                break;
            }
            if json_path.starts_with("assets/minecraft/models/") {
                if let Some(mut model_val @ Value::Object(_)) = ws.try_parse_json(&json_path) {
                    if rewrite_reverse_texture_refs(&mut model_val) {
                        ws.write_json(&json_path, &model_val, true, true);
                        count += 1;
                    }
                }
            } else if json_path.starts_with("assets/minecraft/blockstates/") {
                if let Some(mut bs_val) = ws.try_parse_json(&json_path) {
                    if !bs_val.is_object() {
                        continue;
                    }
                    if rewrite_reverse_texture_refs(&mut bs_val) {
                        ws.write_json(&json_path, &bs_val, true, true);
                        count += 1;
                    }
                    let stem = Path::new(&json_path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("");
                    for base_kind in [
                        "wool",
                        "carpet",
                        "stained_glass",
                        "stained_glass_pane",
                        "terracotta",
                        "concrete",
                        "concrete_powder",
                    ] {
                        let suffix = format!("_{base_kind}");
                        if !stem.ends_with(&suffix) {
                            continue;
                        }
                        let color = &stem[..stem.len() - suffix.len()];
                        if !VANILLA_COLORS.contains(color) {
                            continue;
                        }
                        let leg_color = if color == "light_gray" { "silver" } else { color };
                        let legacy_name = if base_kind == "terracotta" {
                            "stained_hardened_clay"
                        } else {
                            base_kind
                        };
                        if let Some(variants) = bs_val.get("variants").and_then(|v| v.as_object()) {
                            let entry = merged_blockstates
                                .entry(legacy_name.to_string())
                                .or_default();
                            for (vk, vv) in variants {
                                let k = if vk.is_empty() || vk == "normal" {
                                    format!("color={leg_color}")
                                } else {
                                    format!("color={leg_color},{vk}")
                                };
                                entry.push((k, vv.clone()));
                            }
                        }
                    }
                }
            }
        }

        for (legacy_name, variants) in merged_blockstates {
            let bs_path = format!("assets/minecraft/blockstates/{legacy_name}.json");
            let mut bs_obj = ws
                .try_parse_json(&bs_path)
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_else(|| {
                    let mut m = Map::new();
                    m.insert("variants".to_string(), Value::Object(Map::new()));
                    m
                });
            let var_entry = bs_obj
                .entry("variants".to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            if !var_entry.is_object() {
                *var_entry = Value::Object(Map::new());
            }
            if let Some(var_obj) = var_entry.as_object_mut() {
                for (k, v) in variants {
                    var_obj.insert(k, v);
                }
            }
            ws.write_json(&bs_path, &Value::Object(bs_obj), true, true);
            count += 1;
        }

        if target.pack_format < 2 {
            count += model_integrity::flatten_standalone_models_for_legacy(ws);
        }
    }

    count
}

fn rewrite_reverse_texture_refs(node: &mut Value) -> bool {
    let mut changed = false;
    match node {
        Value::Object(obj) => {
            let keys: Vec<String> = obj.keys().cloned().collect();
            for k in keys {
                if k == "textures" {
                    if let Some(Value::Object(tex_map)) = obj.get_mut("textures") {
                        let tkeys: Vec<String> = tex_map.keys().cloned().collect();
                        for tk in tkeys {
                            if let Some(raw) = tex_map.get(&tk).and_then(|v| v.as_str()).map(str::to_string)
                                && !raw.starts_with('#')
                            {
                                let mapped = to_legacy_model_tex_ref(&raw);
                                if mapped != raw {
                                    tex_map.insert(tk, Value::String(mapped));
                                    changed = true;
                                }
                            }
                        }
                    }
                } else if let Some(child) = obj.get_mut(&k) {
                    changed |= rewrite_reverse_texture_refs(child);
                }
            }
        }
        Value::Array(arr) => {
            for item in arr {
                changed |= rewrite_reverse_texture_refs(item);
            }
        }
        _ => {}
    }
    changed
}

fn to_legacy_model_tex_ref(raw: &str) -> String {
    let colon = raw.find(':');
    let ns = colon.map(|i| &raw[..i]).unwrap_or("minecraft");
    let tail = colon.map(|i| &raw[i + 1..]).unwrap_or(raw);
    let Some(slash) = tail.find('/') else {
        return raw.to_string();
    };
    if slash == 0 {
        return raw.to_string();
    }
    let kind = &tail[..slash];
    if kind != "block" && kind != "item" {
        return raw.to_string();
    }
    let file = &tail[slash + 1..];
    let (dir_prefix, leaf) = match file.rfind('/') {
        Some(ls) => (&file[..ls + 1], &file[ls + 1..]),
        None => ("", file),
    };
    let map = if kind == "block" {
        &*INV_EXPLICIT_BLOCK
    } else {
        &*INV_EXPLICIT_ITEM
    };
    let mut legacy_leaf = if ns == "minecraft" {
        map.get(leaf).map(String::as_str).unwrap_or(leaf).to_string()
    } else {
        leaf.to_string()
    };
    if ns == "minecraft" {
        if legacy_leaf == "light_gray" {
            legacy_leaf = "silver".to_string();
        } else if legacy_leaf.contains("dark_oak") {
            legacy_leaf = legacy_leaf.replace("dark_oak", "big_oak");
        }
    }
    format!("{ns}:{kind}s/{dir_prefix}{legacy_leaf}")
}

// ================ Native Items/*.json Tree -> CIT Compiler ================

#[derive(Clone, Default)]
struct CompiledCase {
    props: HashMap<String, String>,
    runtime_min: HashMap<String, f64>,
    runtime_max: HashMap<String, f64>,
    parts: Vec<Map<String, Value>>,
    perspectives: HashMap<String, Vec<Map<String, Value>>>,
}

fn is_conditional_tree(node: &Value) -> bool {
    match node {
        Value::Object(obj) => is_conditional_tree_obj(obj),
        Value::Array(arr) => arr.iter().any(is_conditional_tree),
        _ => false,
    }
}

fn is_conditional_tree_obj(obj: &Map<String, Value>) -> bool {
    if matches!(
        obj.get("property").and_then(|v| v.as_str()),
        Some("minecraft:component" | "minecraft:damage" | "minecraft:custom_model_data" | "minecraft:has_component")
    ) {
        return true;
    }
    obj.values().any(is_conditional_tree)
}

fn compile_model_tree(
    root: &Map<String, Value>,
    allow_separate_transforms: bool,
    warnings: &mut Vec<String>,
    item_id: &str,
) -> Result<Vec<CompiledCase>, String> {
    let root_val = Value::Object(root.clone());
    if !has_display_context(&root_val) {
        return expand_tree(root, 0);
    }

    if !allow_separate_transforms {
        let stripped = strip_display_context(&root_val, 0);
        warnings.push(format!(
            "原版条件模型 {item_id}：当前目标不支持 Forge separate_transforms，显示场景仅保留非 GUI 回退外观。"
        ));
        let obj = stripped
            .as_object()
            .ok_or_else(|| "模型根节点无效".to_string())?;
        return expand_tree(obj, 0);
    }

    let base_tree = select_display_context(&root_val, "none", 0);
    let base_obj = base_tree
        .as_object()
        .ok_or_else(|| "模型根节点无效".to_string())?;
    let mut base_cases = expand_tree(base_obj, 0)?;
    let mut scoped = false;

    for ctx in [
        "gui",
        "firstperson_righthand",
        "firstperson_lefthand",
        "thirdperson_righthand",
        "thirdperson_lefthand",
        "ground",
        "fixed",
        "head",
    ] {
        let branch = select_display_context(&root_val, ctx, 0);
        if branch == base_tree {
            continue;
        }
        scoped = true;
        let branch_obj = branch
            .as_object()
            .ok_or_else(|| "视角分支节点无效".to_string())?;
        let alts = expand_tree(branch_obj, 0)?;
        let mut combined = Vec::new();
        for alt in &alts {
            for prev in &base_cases {
                let Some(mut merged) = try_merge_cases(prev, alt) else {
                    continue;
                };
                merged.perspectives.insert(ctx.to_string(), alt.parts.clone());
                combined.push(merged);
                if combined.len() > 4096 {
                    return Err("显示场景条件组合超过安全上限".to_string());
                }
            }
        }
        base_cases = combined;
    }
    if scoped {
        warnings.push(format!(
            "原版条件模型 {item_id}：已通过 Forge separate_transforms 拆分背包与手持视角。"
        ));
    }
    Ok(base_cases)
}

fn try_merge_cases(a: &CompiledCase, b: &CompiledCase) -> Option<CompiledCase> {
    let mut merged = a.clone();
    for (k, v) in &b.props {
        if let Some(existing) = merged.props.get(k)
            && existing != v
        {
            return None;
        }
        merged.props.insert(k.clone(), v.clone());
    }
    for (k, &v) in &b.runtime_min {
        let val = merged
            .runtime_min
            .get(k)
            .map(|&o| o.max(v))
            .unwrap_or(v);
        merged.runtime_min.insert(k.clone(), val);
    }
    for (k, &v) in &b.runtime_max {
        let val = merged
            .runtime_max
            .get(k)
            .map(|&o| o.min(v))
            .unwrap_or(v);
        merged.runtime_max.insert(k.clone(), val);
    }
    for (k, &u) in &merged.runtime_max {
        if merged.runtime_min.get(k).copied().unwrap_or(0.0) >= u {
            return None;
        }
    }
    Some(merged)
}

fn empty_model_map() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("type".to_string(), Value::String("minecraft:empty".to_string()));
    m
}

fn expand_tree(node: &Map<String, Value>, depth: usize) -> Result<Vec<CompiledCase>, String> {
    if depth >= 128 {
        return Err("模型树嵌套过深".to_string());
    }
    let ty = node
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .replace("minecraft:", "");
    match ty.as_str() {
        "model" => {
            let mut c = CompiledCase::default();
            c.parts.push(node.clone());
            Ok(vec![c])
        }
        "empty" => Ok(vec![CompiledCase::default()]),
        "composite" => {
            let models = node
                .get("models")
                .and_then(|v| v.as_array())
                .ok_or_else(|| "composite 缺少 models".to_string())?;
            let mut acc = vec![CompiledCase::default()];
            for child_val in models {
                let Some(child) = child_val.as_object() else {
                    continue;
                };
                let children = expand_tree(child, depth + 1)?;
                if acc.len() * children.len() > 4096 {
                    return Err("composite 组合数量过多".to_string());
                }
                let mut next = Vec::new();
                for left in &acc {
                    for right in &children {
                        if let Some(mut merged) = try_merge_cases(left, right) {
                            merged.parts.extend(right.parts.iter().cloned());
                            next.push(merged);
                        }
                    }
                }
                acc = next;
            }
            Ok(acc)
        }
        "condition" => {
            let prop = node
                .get("property")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .replace("minecraft:", "");
            let fallback_empty = empty_model_map();
            let on_true_node = node
                .get("on_true")
                .and_then(|v| v.as_object())
                .unwrap_or(&fallback_empty);
            let on_false_node = node
                .get("on_false")
                .and_then(|v| v.as_object())
                .unwrap_or(&fallback_empty);
            let mut on_true = expand_tree(on_true_node, depth + 1)?;
            let mut on_false = expand_tree(on_false_node, depth + 1)?;
            match prop.as_str() {
                "has_component" => {
                    let comp = node.get("component").and_then(|v| v.as_str()).unwrap_or("");
                    if comp == "minecraft:enchantments" || comp == "enchantments" {
                        for c in &mut on_true {
                            put_cit_prop(&mut c.props, "enchantmentLevels", "1-")?;
                        }
                    } else {
                        return Err(format!("不支持降级 has_component={comp}"));
                    }
                }
                "component" => {
                    let pred = node.get("predicate").and_then(|v| v.as_str()).unwrap_or("");
                    apply_component_predicate(&mut on_true, pred, node.get("value"))?;
                }
                "using_item" => {
                    for c in &mut on_true {
                        c.runtime_min.insert("__using_item".to_string(), 1.0);
                    }
                    for c in &mut on_false {
                        c.runtime_max.insert("__using_item".to_string(), 0.5);
                    }
                }
                _ => return Err(format!("不支持降级 condition 属性 {prop}")),
            }
            on_true.extend(on_false);
            Ok(on_true)
        }
        "select" => {
            let prop = node
                .get("property")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .replace("minecraft:", "");
            if prop != "trim_material" {
                return Err(format!("不支持降级 select 属性 {prop}"));
            }
            let mut result = Vec::new();
            let fallback_empty = empty_model_map();
            if let Some(Value::Array(arr)) = node.get("cases") {
                for entry_val in arr {
                    let Some(entry) = entry_val.as_object() else {
                        continue;
                    };
                    let when_list: Vec<String> = match entry.get("when") {
                        Some(Value::Array(wa)) => wa
                            .iter()
                            .filter_map(|w| w.as_str().map(str::to_string))
                            .collect(),
                        Some(Value::String(s)) => vec![s.clone()],
                        _ => Vec::new(),
                    };
                    let sub_model = entry
                        .get("model")
                        .and_then(|v| v.as_object())
                        .unwrap_or(&fallback_empty);
                    for mat in when_list {
                        for mut sub in expand_tree(sub_model, depth + 1)? {
                            put_cit_prop(&mut sub.props, "nbt.Trim.material", &mat)?;
                            result.push(sub);
                        }
                    }
                }
            }
            if let Some(fb) = node.get("fallback").and_then(|v| v.as_object()) {
                result.extend(expand_tree(fb, depth + 1)?);
            }
            Ok(result)
        }
        "range_dispatch" => {
            let prop = node
                .get("property")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .replace("minecraft:", "");
            let normalize = node
                .get("normalize")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let mut scale = node.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0);
            if scale <= 0.0 || !scale.is_finite() {
                scale = 1.0;
            }
            let mut entries: Vec<&Map<String, Value>> = node
                .get("entries")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_object()).collect())
                .unwrap_or_default();
            entries.sort_by(|a, b| {
                let ta = a.get("threshold").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let tb = b.get("threshold").and_then(|v| v.as_f64()).unwrap_or(0.0);
                ta.total_cmp(&tb)
            });

            let fallback_empty = empty_model_map();
            let mut result = Vec::new();
            for i in (0..entries.len()).rev() {
                let lower = entries[i]
                    .get("threshold")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
                    / scale;
                let upper = if i + 1 < entries.len() {
                    Some(
                        entries[i + 1]
                            .get("threshold")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0)
                            / scale,
                    )
                } else {
                    None
                };
                let sub_node = entries[i]
                    .get("model")
                    .and_then(|v| v.as_object())
                    .unwrap_or(&fallback_empty);
                let mut sub = expand_tree(sub_node, depth + 1)?;
                attach_interval(&mut sub, &prop, lower, upper, normalize)?;
                result.extend(sub);
            }
            let first_upper = if !entries.is_empty() {
                Some(
                    entries[0]
                        .get("threshold")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0)
                        / scale,
                )
            } else {
                None
            };
            if first_upper.is_none_or(|u| u > 0.0) {
                let fb_node = node
                    .get("fallback")
                    .and_then(|v| v.as_object())
                    .unwrap_or(&fallback_empty);
                let mut fb = expand_tree(fb_node, depth + 1)?;
                attach_interval(&mut fb, &prop, 0.0, first_upper, normalize)?;
                result.extend(fb);
            }
            Ok(result)
        }
        _ => Err(format!("不支持的节点类型 {ty}")),
    }
}

fn attach_interval(
    cases: &mut [CompiledCase],
    prop: &str,
    lower: f64,
    upper: Option<f64>,
    normalize: bool,
) -> Result<(), String> {
    match prop {
        "damage" | "custom_model_data" => {
            let factor = if prop == "damage" && normalize {
                100.0
            } else {
                1.0
            };
            let min = (lower * factor).round() as i64;
            let max = upper.map(|u| min.max((u * factor).round() as i64 - 1));
            let key = if prop == "damage" {
                "damage"
            } else {
                "nbt.CustomModelData"
            };
            let suffix = if prop == "damage" && normalize {
                "%"
            } else {
                ""
            };
            let mut expr = if max == Some(min) {
                format!("{min}{suffix}")
            } else if let Some(m) = max {
                format!("{min}-{m}{suffix}")
            } else {
                format!("{min}-{suffix}")
            };
            if prop == "custom_model_data" && max != Some(min) {
                expr = match max {
                    Some(m) => format!("range:{min}-{m}"),
                    None => format!("range:{min}-"),
                };
            }
            for c in cases {
                put_cit_prop(&mut c.props, key, &expr)?;
            }
            Ok(())
        }
        "use_duration" => {
            for c in cases {
                c.runtime_min.insert("pull".to_string(), lower / 20.0);
                if let Some(u) = upper {
                    c.runtime_max.insert("pull".to_string(), u / 20.0);
                }
            }
            Ok(())
        }
        "count" => {
            let min = lower.round() as i64;
            let max = upper.map(|u| min.max(u.round() as i64 - 1));
            let expr = if max == Some(min) {
                min.to_string()
            } else if let Some(m) = max {
                format!("{min}-{m}")
            } else {
                format!("{min}-")
            };
            for c in cases {
                put_cit_prop(&mut c.props, "stackSize", &expr)?;
            }
            Ok(())
        }
        _ => Err(format!("不支持降级 range_dispatch 属性 {prop}")),
    }
}

fn apply_component_predicate(
    cases: &mut [CompiledCase],
    pred: &str,
    val_node: Option<&Value>,
) -> Result<(), String> {
    match pred {
        "minecraft:enchantments" => {
            let Some(Value::Array(arr)) = val_node else {
                return Err("多附魔联合条件无法写为单个 CIT 规则".to_string());
            };
            if arr.len() != 1 {
                return Err("多附魔联合条件无法写为单个 CIT 规则".to_string());
            }
            let Some(obj) = arr[0].as_object() else {
                return Err("多附魔联合条件无法写为单个 CIT 规则".to_string());
            };
            let ids = match obj.get("enchantments") {
                Some(Value::Array(ia)) => ia
                    .iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                Some(Value::String(s)) => s.clone(),
                _ => String::new(),
            };
            if ids.trim().is_empty() {
                return Err("附魔 ID 为空".to_string());
            }
            let lv_expr = format_int_or_range(obj.get("levels"))?;
            for c in cases {
                put_cit_prop(&mut c.props, "enchantments", &ids)?;
                if let Some(ref lv) = lv_expr {
                    put_cit_prop(&mut c.props, "enchantmentLevels", lv)?;
                }
            }
            Ok(())
        }
        "minecraft:potion_contents" => {
            let Some(Value::Array(pa)) = val_node else {
                return Err("药水谓词为空".to_string());
            };
            if pa.is_empty() {
                return Err("药水谓词为空".to_string());
            }
            let potions: Vec<&str> = pa.iter().filter_map(|x| x.as_str()).collect();
            let p_expr = if potions.len() == 1 {
                potions[0].to_string()
            } else {
                let escaped: Vec<String> = potions.iter().map(|p| regex_escape(p)).collect();
                format!("regex:(?:{})", escaped.join("|"))
            };
            for c in cases {
                put_cit_prop(&mut c.props, "nbt.Potion", &p_expr)?;
            }
            Ok(())
        }
        "minecraft:damage" => {
            let dmg_node = val_node
                .and_then(|v| v.as_object())
                .and_then(|o| o.get("damage"))
                .ok_or_else(|| "耐久谓词无法映射".to_string())?;
            let dmg_expr =
                format_int_or_range(Some(dmg_node))?.ok_or_else(|| "耐久范围无效".to_string())?;
            for c in cases {
                put_cit_prop(&mut c.props, "damage", &dmg_expr)?;
            }
            Ok(())
        }
        "minecraft:custom_model_data" => {
            if let Some(v) = val_node
                && v.is_number()
            {
                let val = if let Some(ci) = v.as_i64() {
                    ci
                } else {
                    v.as_f64().unwrap_or(0.0).round() as i64
                };
                for c in cases {
                    put_cit_prop(&mut c.props, "nbt.CustomModelData", &val.to_string())?;
                }
            } else if let Some(c_obj) = val_node.and_then(|v| v.as_object())
                && let Some(fl) = c_obj.get("floats")
                && let Some(rng) = format_int_or_range(fl.as_object().and_then(|m| m.get("0")).or(Some(fl)))?
            {
                for c in cases {
                    put_cit_prop(&mut c.props, "nbt.CustomModelData", &rng)?;
                }
            } else if let Some(num_str) = format_int_or_range(val_node)? {
                for c in cases {
                    put_cit_prop(&mut c.props, "nbt.CustomModelData", &num_str)?;
                }
            } else {
                return Err("不支持的 custom_model_data 组件谓词".to_string());
            }
            Ok(())
        }
        _ => Err(format!("不支持组件谓词 {pred}")),
    }
}

fn regex_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if matches!(
            ch,
            '\\' | '.' | '+' | '*' | '?' | '^' | '$' | '(' | ')' | '[' | ']' | '{' | '}' | '|'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn format_int_or_range(node: Option<&Value>) -> Result<Option<String>, String> {
    let Some(node) = node else {
        return Ok(None);
    };
    if let Some(exact) = node.as_i64() {
        return Ok(Some(exact.to_string()));
    }
    if let Some(obj) = node.as_object() {
        let min = obj.get("min").and_then(|v| v.as_i64()).unwrap_or(0);
        if let Some(max) = obj.get("max").and_then(|v| v.as_i64()) {
            return Ok(Some(if max == min {
                min.to_string()
            } else {
                format!("{min}-{max}")
            }));
        }
        return Ok(Some(format!("{min}-")));
    }
    Err("范围节点无法解析".to_string())
}

fn emit_cit_for_item(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    item_id: &str,
    cases: &[CompiledCase],
) -> usize {
    struct GroupEntry {
        props: HashMap<String, String>,
        variants: Vec<(usize, CompiledCase)>,
    }

    let mut grouped: BTreeMap<String, GroupEntry> = BTreeMap::new();
    for (i, original) in cases.iter().enumerate() {
        let mut c = original.clone();
        if let Some(using_val) = c.runtime_min.remove("__using_item") {
            let rt_key = match item_id {
                "minecraft:bow" | "minecraft:crossbow" => Some("pulling"),
                "minecraft:shield" => Some("blocking"),
                "minecraft:trident" => Some("throwing"),
                "minecraft:goat_horn" => Some("tooting"),
                _ => None,
            };
            if let Some(k) = rt_key {
                c.runtime_min.insert(k.to_string(), using_val);
            }
        }
        let mut sorted_props: Vec<(&String, &String)> = c.props.iter().collect();
        sorted_props.sort_by(|a, b| a.0.cmp(b.0));
        let key_text = sorted_props
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("\n");

        let entry = grouped.entry(key_text).or_insert_with(|| GroupEntry {
            props: c.props.clone(),
            variants: Vec::new(),
        });
        entry.variants.push((i, c));
    }

    let mut count = 0usize;
    for (identity, mut entry) in grouped {
        if entry.props.is_empty() && entry.variants.iter().all(|(_, c)| c.perspectives.is_empty()) {
            continue;
        }

        let base_case = entry
            .variants
            .iter()
            .find(|(_, c)| c.runtime_min.is_empty())
            .or_else(|| entry.variants.last())
            .expect("group has at least one variant")
            .1
            .clone();
        let mut model_obj = build_cit_case_model(ws, &base_case);

        let mut dyn_variants: Vec<&(usize, CompiledCase)> = entry
            .variants
            .iter()
            .filter(|(_, c)| !c.runtime_min.is_empty())
            .collect();
        dyn_variants.sort_by(|a, b| {
            a.1.runtime_min
                .len()
                .cmp(&b.1.runtime_min.len())
                .then_with(|| b.0.cmp(&a.0))
        });

        if !dyn_variants.is_empty() {
            let mut overrides_arr = Vec::with_capacity(dyn_variants.len());
            for (_, dyn_case) in dyn_variants {
                let dyn_model = build_cit_case_model(ws, dyn_case);
                let dyn_ref = save_hashed_model(ws, &dyn_model);
                let mut pred = Map::new();
                for (rk, &rv) in &dyn_case.runtime_min {
                    let val = if rv.fract() == 0.0 && rv.abs() < 1e12 {
                        Value::Number(serde_json::Number::from(rv as i64))
                    } else {
                        Value::from(rv)
                    };
                    pred.insert(rk.clone(), val);
                }
                let mut ov = Map::new();
                ov.insert("predicate".to_string(), Value::Object(pred));
                ov.insert("model".to_string(), Value::String(dyn_ref));
                overrides_arr.push(Value::Object(ov));
            }
            model_obj.insert("overrides".to_string(), Value::Array(overrides_arr));
        }

        let model_ref = save_hashed_model(ws, &model_obj);
        let min_prio = entry
            .variants
            .iter()
            .map(|(p, _)| *p)
            .min()
            .unwrap_or(0);
        let mut out_props: BTreeMap<String, String> = entry.props.drain().collect();
        out_props.insert("type".to_string(), "item".to_string());
        out_props.insert("items".to_string(), item_id.to_string());
        out_props.insert("model".to_string(), model_ref);
        let mut weight = 100000i64 - min_prio as i64;
        if target.pack_format < 32 && out_props.contains_key("nbt.Potion") {
            weight += 200000;
        }
        out_props.insert("weight".to_string(), weight.to_string());

        let file_hash = short_sha256_str(&format!("{item_id}:{identity}"));
        let content = out_props
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        ws.write_text(
            &format!("{DOWNGRADE_CIT_FOLDER}/{file_hash}.properties"),
            content,
            false,
        );
        count += 1;
    }
    count
}

fn build_cit_case_model(ws: &mut PackWorkspace<'_>, c: &CompiledCase) -> Map<String, Value> {
    let base_model = compose_flat_parts(ws, &c.parts);
    if c.perspectives.is_empty() {
        return base_model;
    }
    let mut perspectives_obj = Map::new();
    for (ctx, parts) in &c.perspectives {
        if parts.len() == c.parts.len() && parts.iter().zip(&c.parts).all(|(a, b)| a == b) {
            continue;
        }
        perspectives_obj.insert(ctx.clone(), Value::Object(compose_flat_parts(ws, parts)));
    }
    if perspectives_obj.is_empty() {
        return base_model;
    }

    let mut wrapper = base_model.clone();
    wrapper.insert(
        "loader".to_string(),
        Value::String("forge:separate_transforms".to_string()),
    );
    wrapper.insert("base".to_string(), Value::Object(base_model));
    wrapper.insert("perspectives".to_string(), Value::Object(perspectives_obj));
    wrapper
}

fn compose_flat_parts(ws: &mut PackWorkspace<'_>, parts: &[Map<String, Value>]) -> Map<String, Value> {
    if parts.is_empty() {
        const EMPTY_TEX: &str = "assets/minecraft/textures/item/rpc_downgrade_cit/transparent.png";
        if !ws.exists(EMPTY_TEX) {
            let empty_img = RgbaImage::new(16, 16).unwrap();
            ws.write_png(EMPTY_TEX, &empty_img, false);
        }
        let mut tex = Map::new();
        tex.insert(
            "layer0".to_string(),
            Value::String("minecraft:item/rpc_downgrade_cit/transparent".to_string()),
        );
        let mut out = Map::new();
        out.insert(
            "parent".to_string(),
            Value::String("minecraft:item/generated".to_string()),
        );
        out.insert("textures".to_string(), Value::Object(tex));
        return out;
    }
    if parts.len() == 1 {
        let m_ref = parts[0]
            .get("model")
            .and_then(|v| v.as_str())
            .unwrap_or("minecraft:item/generated");
        let norm_id = model_integrity::normalize_resource_id(Some(m_ref))
            .unwrap_or_else(|| m_ref.to_string());
        let model_path = if let Some(colon) = norm_id.find(':') {
            format!(
                "assets/{}/models/{}.json",
                &norm_id[..colon],
                &norm_id[colon + 1..]
            )
        } else {
            format!("assets/minecraft/models/{norm_id}.json")
        };
        if let Some(Value::Object(m_obj)) = ws.try_parse_json(&model_path) {
            return m_obj;
        }
        let mut out = Map::new();
        out.insert("parent".to_string(), Value::String(m_ref.to_string()));
        return out;
    }

    // 多层 composite 合并为 layer0..layer4
    let mut textures = Map::new();
    let mut layer = 0usize;
    for p in parts {
        if layer >= 5 {
            break;
        }
        let m_ref = p.get("model").and_then(|v| v.as_str());
        let Some(norm_id) = model_integrity::normalize_resource_id(m_ref) else {
            continue;
        };
        let colon = norm_id.find(':').unwrap_or(0);
        let model_path = format!(
            "assets/{}/models/{}.json",
            &norm_id[..colon],
            &norm_id[colon + 1..]
        );
        if let Some(Value::Object(m_obj)) = ws.try_parse_json(&model_path)
            && let Some(Value::Object(tex_obj)) = m_obj.get("textures")
        {
            for li in 0..5 {
                if layer >= 5 {
                    break;
                }
                if let Some(t_val) = tex_obj.get(&format!("layer{li}")).and_then(|v| v.as_str()) {
                    textures.insert(format!("layer{layer}"), Value::String(t_val.to_string()));
                    layer += 1;
                }
            }
        }
    }
    let mut out = Map::new();
    out.insert(
        "parent".to_string(),
        Value::String("minecraft:item/generated".to_string()),
    );
    out.insert("textures".to_string(), Value::Object(textures));
    out
}

fn save_hashed_model(ws: &mut PackWorkspace<'_>, model: &Map<String, Value>) -> String {
    let json_str = serde_json::to_string(model).unwrap_or_else(|_| "{}".to_string());
    let id = short_sha256_bytes(json_str.as_bytes());
    ws.write_bytes(
        &format!("assets/minecraft/models/{DOWNGRADE_MODEL_PREFIX}{id}.json"),
        json_str.into_bytes(),
        false,
    );
    format!("minecraft:{DOWNGRADE_MODEL_PREFIX}{id}")
}

fn has_display_context(node: &Value) -> bool {
    match node {
        Value::Object(o) => {
            matches!(
                o.get("property").and_then(|v| v.as_str()),
                Some("minecraft:display_context" | "display_context")
            ) || o.values().any(has_display_context)
        }
        Value::Array(a) => a.iter().any(has_display_context),
        _ => false,
    }
}

fn strip_display_context(node: &Value, depth: usize) -> Value {
    if depth >= 128 {
        return node.clone();
    }
    match node {
        Value::Object(obj) => {
            let ty = obj
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .replace("minecraft:", "");
            let prop = obj
                .get("property")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .replace("minecraft:", "");
            if ty == "select" && prop == "display_context"
                && let Some(fb) = obj.get("fallback")
            {
                return strip_display_context(fb, depth + 1);
            }
            let mut copy = Map::new();
            for (k, v) in obj {
                copy.insert(k.clone(), strip_display_context(v, depth + 1));
            }
            Value::Object(copy)
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|x| strip_display_context(x, depth + 1))
                .collect(),
        ),
        _ => node.clone(),
    }
}

fn select_display_context(node: &Value, context: &str, depth: usize) -> Value {
    if depth >= 128 {
        return node.clone();
    }
    match node {
        Value::Object(obj) => {
            let ty = obj
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .replace("minecraft:", "");
            let prop = obj
                .get("property")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .replace("minecraft:", "");
            if ty == "select" && prop == "display_context" {
                if let Some(Value::Array(cases)) = obj.get("cases") {
                    for entry_val in cases {
                        let Some(entry) = entry_val.as_object() else {
                            continue;
                        };
                        let matched = match entry.get("when") {
                            Some(Value::String(s)) => s == context,
                            Some(Value::Array(wa)) => {
                                wa.iter().any(|w| w.as_str() == Some(context))
                            }
                            _ => false,
                        };
                        if matched && let Some(cm) = entry.get("model") {
                            return select_display_context(cm, context, depth + 1);
                        }
                    }
                }
                if let Some(fb) = obj.get("fallback") {
                    return select_display_context(fb, context, depth + 1);
                }
            }
            let mut copy = Map::new();
            for (k, v) in obj {
                copy.insert(k.clone(), select_display_context(v, context, depth + 1));
            }
            Value::Object(copy)
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|x| select_display_context(x, context, depth + 1))
                .collect(),
        ),
        _ => node.clone(),
    }
}

fn put_cit_prop(
    props: &mut HashMap<String, String>,
    key: &str,
    value: &str,
) -> Result<(), String> {
    if let Some(existing) = props.get(key)
        && existing != value
    {
        return Err(format!("联合条件 {key} 冲突，无法安全合并"));
    }
    props.insert(key.to_string(), value.to_string());
    Ok(())
}

fn short_sha256_str(s: &str) -> String {
    short_sha256_bytes(s.as_bytes())
}

fn short_sha256_bytes(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    let mut s = String::with_capacity(24);
    for &b in &hash[..12] {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
    }
    s
}
