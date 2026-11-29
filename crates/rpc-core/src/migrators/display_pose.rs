use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use serde_json::{Map, Value, json};

use crate::error::{CancellationToken, RpcResult};
use crate::io::PackWorkspace;
use crate::migrators::model_integrity;
use crate::resources::PackAssetCatalog;

#[derive(Debug, Clone)]
struct Transform {
    rotation: [f64; 3],
    translation: [f64; 3],
    scale: [f64; 3],
}

#[derive(Debug, Clone)]
struct PoseProfile {
    parent: String,
    legacy: HashMap<String, Transform>,
    modern: HashMap<String, Transform>,
}

struct DisplayData {
    profiles: HashMap<String, PoseProfile>,
    models: HashMap<String, String>,
}

fn display_data() -> &'static DisplayData {
    static CACHE: OnceLock<DisplayData> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut profiles = HashMap::new();
        let mut models = HashMap::new();
        let Ok(doc) = PackAssetCatalog::read_catalog_json("item-display.json") else {
            return DisplayData { profiles, models };
        };

        fn read_vec(el: &Value, prop: &str, fallback: [f64; 3]) -> [f64; 3] {
            let Some(arr) = el.get(prop).and_then(|v| v.as_array()) else {
                return fallback;
            };
            if arr.len() != 3 {
                return fallback;
            }
            [
                arr[0].as_f64().unwrap_or(fallback[0]),
                arr[1].as_f64().unwrap_or(fallback[1]),
                arr[2].as_f64().unwrap_or(fallback[2]),
            ]
        }

        fn parse_transforms(el: Option<&Value>) -> HashMap<String, Transform> {
            let mut map = HashMap::new();
            let Some(obj) = el.and_then(|v| v.as_object()) else {
                return map;
            };
            for (view, v) in obj {
                map.insert(
                    view.clone(),
                    Transform {
                        rotation: read_vec(v, "rotation", [0.0, 0.0, 0.0]),
                        translation: read_vec(v, "translation", [0.0, 0.0, 0.0]),
                        scale: read_vec(v, "scale", [1.0, 1.0, 1.0]),
                    },
                );
            }
            map
        }

        if let Some(profs) = doc.get("profiles").and_then(|v| v.as_object()) {
            for (k, v) in profs {
                let parent = v
                    .get("parent")
                    .and_then(|p| p.as_str())
                    .unwrap_or("minecraft:item/generated")
                    .to_string();
                let legacy = parse_transforms(v.get("legacy"));
                let modern = parse_transforms(v.get("modern"));
                profiles.insert(
                    k.clone(),
                    PoseProfile {
                        parent,
                        legacy,
                        modern,
                    },
                );
            }
        }
        if let Some(mods) = doc.get("models").and_then(|v| v.as_object()) {
            for (k, v) in mods {
                if let Some(s) = v.as_str() {
                    models.insert(k.clone(), s.to_string());
                }
            }
        }
        DisplayData { profiles, models }
    })
}

fn item_bindings() -> &'static HashMap<String, Value> {
    static CACHE: OnceLock<HashMap<String, Value>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut map = HashMap::new();
        if let Ok(Value::Object(obj)) = PackAssetCatalog::read_catalog_json("item-bindings.json") {
            for (k, v) in obj {
                if v.is_object() {
                    map.insert(k, v);
                }
            }
        }
        map
    })
}

fn legacy_item_model_map() -> &'static HashMap<String, String> {
    static CACHE: OnceLock<HashMap<String, String>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut map = HashMap::new();
        if let Ok(Value::Object(obj)) = PackAssetCatalog::read_catalog_json("legacy-items.json")
            && let Some(m) = obj.get("models").and_then(|v| v.as_object())
        {
            for (k, v) in m {
                if let Some(s) = v.as_str() {
                    map.insert(k.clone(), s.to_string());
                }
            }
        }
        map
    })
}

pub fn try_get_binding_model(item_name: &str) -> Option<Value> {
    item_bindings().get(item_name).cloned()
}

pub fn migrate_all(
    ws: &mut PackWorkspace<'_>,
    source_format: i32,
    target_format: i32,
    ct: &CancellationToken,
) -> RpcResult<usize> {
    let upgrade = source_format < 2 && target_format >= 2;
    let downgrade = source_format >= 2 && target_format < 2;
    if !upgrade && !downgrade {
        return Ok(0);
    }

    let model_paths: Vec<String> = ws
        .list_files(Some("assets/"), Some(".json"))
        .into_iter()
        .filter(|p| p.contains("/models/item/"))
        .collect();
    if model_paths.is_empty() {
        return Ok(0);
    }

    let pack_models: Option<HashMap<String, Value>> = if downgrade {
        let mut pm = HashMap::new();
        for path in ws.list_files(Some("assets/"), Some(".json")) {
            if !path.contains("/models/") {
                continue;
            }
            let rel = &path["assets/".len()..];
            let Some(idx) = rel.find("/models/") else {
                continue;
            };
            if idx == 0 {
                continue;
            }
            let ns = &rel[..idx];
            let tail = &rel[idx + 8..rel.len() - 5];
            if let Some(id) = model_integrity::normalize_resource_id(Some(&format!("{ns}:{tail}")))
                && let Some(obj) = ws.try_parse_json(&path).filter(|v| v.is_object())
            {
                pm.insert(id, obj);
            }
        }
        Some(pm)
    } else {
        None
    };

    let mut updated = 0usize;
    for path in model_paths {
        ct.check()?;
        let Some(mut model) = ws.try_parse_json(&path).filter(|v| v.is_object()) else {
            continue;
        };
        let mut changed = false;

        if downgrade
            && let Some(pm) = &pack_models
            && model.get("elements").is_none()
            && materialize_inherited_item(&mut model, pm)
        {
            changed = true;
        }
        if convert_display_and_parent(&mut model, &path, source_format, target_format) {
            changed = true;
        }
        if changed {
            ws.write_json(&path, &model, true, true);
            updated += 1;
        }
    }
    Ok(updated)
}

fn convert_display_and_parent(
    model: &mut Value,
    relative_path: &str,
    source_format: i32,
    target_format: i32,
) -> bool {
    let mut changed = false;
    let profile = match_profile(model, relative_path);
    let Some(obj) = model.as_object_mut() else {
        return false;
    };

    if source_format >= 2
        && target_format < 2
        && profile.is_some()
        && !obj.get("display").is_some_and(|v| v.is_object())
    {
        obj.insert("display".to_string(), json!({}));
        changed = true;
    }

    if let Some(parent_str) = obj.get("parent").and_then(|v| v.as_str()).map(str::to_string) {
        if source_format < 2
            && target_format >= 2
            && matches!(
                parent_str.as_str(),
                "builtin/generated" | "minecraft:builtin/generated"
            )
        {
            let replacement = profile
                .map(|p| p.parent.clone())
                .unwrap_or_else(|| "minecraft:item/generated".to_string());
            obj.insert("parent".to_string(), Value::String(replacement));
            changed = true;
        } else if target_format < 2
            && source_format >= 2
            && matches!(
                parent_str.as_str(),
                "item/generated"
                    | "minecraft:item/generated"
                    | "item/handheld"
                    | "minecraft:item/handheld"
                    | "item/handheld_rod"
                    | "minecraft:item/handheld_rod"
            )
        {
            obj.insert(
                "parent".to_string(),
                Value::String("builtin/generated".to_string()),
            );
            changed = true;
        }
    }

    if let Some(Value::Object(display)) = obj.get_mut("display") {
        for view in ["firstperson", "thirdperson"] {
            if source_format < 2 && target_format >= 2 {
                let Some(leg_val) = display.remove(view) else {
                    continue;
                };
                let Some(leg_obj) = leg_val.as_object() else {
                    display.insert(view.to_string(), leg_val);
                    continue;
                };
                changed = true;
                for hand in ["righthand", "lefthand"] {
                    let key = format!("{view}_{hand}");
                    if display.contains_key(&key) {
                        continue;
                    }
                    if let Some(prof) = profile
                        && let Some(f) = prof.legacy.get(view)
                        && let Some(t) = prof.modern.get(&key)
                    {
                        let mirror = hand == "lefthand"
                            && prof
                                .modern
                                .get(&format!("{view}_righthand"))
                                .is_some_and(|rh| rh.rotation != t.rotation);
                        display.insert(key, convert_transform(leg_obj, f, t, mirror));
                    } else {
                        display.insert(key, Value::Object(leg_obj.clone()));
                    }
                }
            } else if target_format < 2 && source_format >= 2 {
                let right_key = format!("{view}_righthand");
                let left_key = format!("{view}_lefthand");
                let mut mod_obj = display.get(&right_key).and_then(|v| v.as_object()).cloned();
                if mod_obj.is_none()
                    && let Some(prof) = profile
                    && let Some(mr) = prof.modern.get(&right_key)
                {
                    mod_obj = to_json(mr).as_object().cloned();
                }
                if let Some(mo) = mod_obj {
                    let converted = if let Some(prof) = profile
                        && let Some(mf) = prof.modern.get(&right_key)
                        && let Some(lt) = prof.legacy.get(view)
                    {
                        convert_transform(&mo, mf, lt, false)
                    } else {
                        Value::Object(mo)
                    };
                    display.insert(view.to_string(), converted);
                    changed = true;
                }
                if display.remove(&right_key).is_some() {
                    changed = true;
                }
                if display.remove(&left_key).is_some() {
                    changed = true;
                }
            }
        }
    }

    changed
}

fn materialize_inherited_item(model: &mut Value, pack_models: &HashMap<String, Value>) -> bool {
    let mut visited = HashSet::new();
    let Some(inherited) = resolve_parent_chain(model, pack_models, &mut visited) else {
        return false;
    };
    let Some(obj) = model.as_object_mut() else {
        return false;
    };
    if let Some(d) = inherited.get("display").filter(|v| v.is_object()) {
        obj.insert("display".to_string(), d.clone());
    }
    if let Some(t) = inherited.get("textures").filter(|v| v.is_object()) {
        obj.insert("textures".to_string(), t.clone());
    }
    obj.insert(
        "parent".to_string(),
        Value::String("builtin/generated".to_string()),
    );
    obj.remove("overrides");
    true
}

fn resolve_parent_chain(
    model: &Value,
    pack_models: &HashMap<String, Value>,
    visited: &mut HashSet<String>,
) -> Option<Value> {
    let p = model_integrity::normalize_resource_id(model.get("parent").and_then(|v| v.as_str()))?;
    let mut resolved = if p == "minecraft:builtin/generated" {
        json!({ "parent": "builtin/generated" })
    } else {
        if visited.len() >= 64 || !visited.insert(p.clone()) {
            return None;
        }
        let mut p_node = pack_models.get(&p).cloned();
        if p_node.is_none() && let Some(name) = p.strip_prefix("minecraft:item/") {
            if matches!(name, "generated" | "handheld" | "handheld_rod") {
                let prof_key = match name {
                    "handheld_rod" => "profile_5",
                    "handheld" => "profile_2",
                    _ => "profile_0",
                };
                if let Some(pr) = display_data().profiles.get(prof_key) {
                    let mut disp = Map::new();
                    for (k, v) in &pr.modern {
                        disp.insert(k.clone(), to_json(v));
                    }
                    p_node = Some(json!({
                        "parent": "builtin/generated",
                        "display": Value::Object(disp)
                    }));
                }
            } else if let Some(b_node) = item_bindings().get(name) {
                p_node = Some(b_node.clone());
            }
        }
        let Some(pn) = p_node else {
            visited.remove(&p);
            return None;
        };
        let inner = resolve_parent_chain(&pn, pack_models, visited);
        visited.remove(&p);
        inner?
    };

    if let Some(res_obj) = resolved.as_object_mut() {
        for field in ["display", "textures"] {
            if let Some(src_obj) = model.get(field).and_then(|v| v.as_object()) {
                let dst = res_obj
                    .entry(field.to_string())
                    .or_insert_with(|| Value::Object(Map::new()));
                if let Some(dst_obj) = dst.as_object_mut() {
                    for (k, v) in src_obj {
                        dst_obj.insert(k.clone(), v.clone());
                    }
                }
            }
        }
    }
    Some(resolved)
}

fn match_profile<'a>(model: &Value, relative_path: &str) -> Option<&'a PoseProfile> {
    if model.get("elements").is_some() {
        return None;
    }
    let data = display_data();
    let item_prefix = "assets/minecraft/models/item/";
    if relative_path.starts_with(item_prefix) && relative_path.ends_with(".json") {
        let mut item_name = &relative_path[item_prefix.len()..relative_path.len() - 5];
        if let Some(modern) = legacy_item_model_map().get(item_name) {
            item_name = modern.as_str();
        }
        if let Some(pk) = data.models.get(item_name)
            && let Some(prof) = data.profiles.get(pk)
        {
            return Some(prof);
        }
    }
    let p = model
        .get("parent")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .replace("minecraft:", "");
    if p == "item/handheld" {
        return data.profiles.get("profile_2");
    }
    if p == "item/handheld_rod" {
        return data.profiles.get("profile_5");
    }
    if p == "item/generated" {
        return data.profiles.get("profile_0");
    }
    data.profiles.get("profile_0")
}

fn convert_transform(
    raw: &Map<String, Value>,
    from: &Transform,
    to: &Transform,
    mirror: bool,
) -> Value {
    fn read_vec(obj: &Map<String, Value>, k: &str, def: [f64; 3]) -> [f64; 3] {
        let Some(arr) = obj.get(k).and_then(|v| v.as_array()) else {
            return def;
        };
        if arr.len() != 3 {
            return def;
        }
        [
            arr[0].as_f64().unwrap_or(def[0]),
            arr[1].as_f64().unwrap_or(def[1]),
            arr[2].as_f64().unwrap_or(def[2]),
        ]
    }

    let input = Transform {
        rotation: read_vec(raw, "rotation", [0.0, 0.0, 0.0]),
        translation: read_vec(raw, "translation", [0.0, 0.0, 0.0]),
        scale: read_vec(raw, "scale", [1.0, 1.0, 1.0]),
    };

    let mut rot = [0.0; 3];
    let mut trans = [0.0; 3];
    let mut sc = [0.0; 3];
    for i in 0..3 {
        let sign = if mirror && i > 0 { -1.0 } else { 1.0 };
        rot[i] = round9(to.rotation[i] + sign * (input.rotation[i] - from.rotation[i]));
        trans[i] = round9(to.translation[i] + input.translation[i] - from.translation[i]);
        sc[i] = round9(if from.scale[i] == 0.0 {
            input.scale[i]
        } else {
            to.scale[i] * input.scale[i] / from.scale[i]
        });
    }
    to_json(&Transform {
        rotation: rot,
        translation: trans,
        scale: sc,
    })
}

fn round9(v: f64) -> f64 {
    (v * 1_000_000_000.0).round() / 1_000_000_000.0
}

fn to_json(t: &Transform) -> Value {
    json!({
        "rotation": [t.rotation[0], t.rotation[1], t.rotation[2]],
        "translation": [t.translation[0], t.translation[1], t.translation[2]],
        "scale": [t.scale[0], t.scale[1], t.scale[2]],
    })
}
