use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::{Map, Value, json};

use crate::error::CancellationToken;
use crate::io::PackWorkspace;
use crate::migrators::model_integrity;
use crate::resources::PackAssetCatalog;
use crate::target_profile::TargetProfile;

#[derive(Clone)]
struct ViaRule {
    item: String,
    carrier: String,
    cmd: i32,
    nbt_key: String,
    nbt_id: i32,
    model: String,
}

struct ViaCtx<'a> {
    target: &'a TargetProfile,
    models_obj: &'a Map<String, Value>,
    installed_models: HashMap<String, String>,
}

impl<'a> ViaCtx<'a> {
    fn install_model(&mut self, ws: &mut PackWorkspace<'_>, reference: &str) -> Option<String> {
        let (ns, name) = split_ref(reference);
        if !is_safe_id(ns, name) || name.starts_with("builtin/") {
            return None;
        }
        let full = format!("{ns}:{name}");
        if let Some(existing) = self.installed_models.get(&full) {
            return Some(existing.clone());
        }
        if self.installed_models.len() >= 4096 {
            return None;
        }

        let src_path = format!("assets/{ns}/models/{name}.json");
        let has_own = ws.exists(&src_path);
        if !has_own
            && matches!(
                name,
                "item/generated" | "item/handheld" | "item/handheld_rod" | "block/block"
            )
        {
            return None;
        }

        let mut value: Map<String, Value> = if has_own {
            ws.try_parse_json(&src_path)?.as_object()?.clone()
        } else if ns == "minecraft" {
            self.models_obj.get(name)?.as_object()?.clone()
        } else {
            return None;
        };

        if value.get("rpc_via_bridge").and_then(|v| match v {
            Value::Number(n) => n.as_i64().map(|x| x.to_string()),
            Value::String(s) => Some(s.clone()),
            _ => None,
        }) == Some("1".to_string())
            && ns == "minecraft"
            && let Some(carrier) = name.strip_prefix("item/")
            && let Some(Value::Object(saved)) =
                ws.try_parse_json(&format!("rpc/via-bridge/base/{carrier}.json"))
        {
            value = saved;
        }

        let out_ref = format!("rpc:via/{ns}/{name}");
        self.installed_models.insert(full, out_ref.clone());

        let aliases: std::collections::HashSet<String> = value
            .get("textures")
            .and_then(|v| v.as_object())
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default();
        if let Some(Value::Array(elements)) = value.get_mut("elements") {
            for el in elements.iter_mut() {
                let Some(faces) = el.get_mut("faces").and_then(|v| v.as_object_mut()) else {
                    continue;
                };
                for (_, face_val) in faces.iter_mut() {
                    let Some(face_obj) = face_val.as_object_mut() else {
                        continue;
                    };
                    if let Some(t_str) = face_obj.get("texture").and_then(|v| v.as_str()).map(str::to_string)
                        && aliases.contains(&t_str)
                    {
                        face_obj.insert("texture".to_string(), Value::String(format!("#{t_str}")));
                    }
                }
            }
        }

        let mut val_wrapped = Value::Object(value);
        self.rewrite_model_refs(ws, &mut val_wrapped);
        ws.write_json(
            &format!("assets/rpc/models/via/{ns}/{name}.json"),
            &val_wrapped,
            true,
            true,
        );
        Some(out_ref)
    }

    fn ensure_texture(&self, ws: &mut PackWorkspace<'_>, tex_ref: &str) {
        let (ns, name) = split_ref(tex_ref);
        if ns != "minecraft" || !is_safe_id(ns, name) {
            return;
        }
        let out_png = format!("assets/minecraft/textures/{name}.png");
        if ws.exists(&out_png) || model_integrity::is_native_texture(self.target.pack_format, tex_ref) {
            return;
        }
        let bundle_png = format!("via-items/textures/{name}.png");
        let Some(png_bytes) = PackAssetCatalog::try_read_bundle_bytes(&bundle_png) else {
            return;
        };
        ws.write_bytes(&out_png, png_bytes.to_vec(), false);

        let bundle_meta = format!("{bundle_png}.mcmeta");
        let out_meta = format!("{out_png}.mcmeta");
        if let Some(meta_bytes) = PackAssetCatalog::try_read_bundle_bytes(&bundle_meta)
            && !ws.exists(&out_meta)
        {
            ws.write_bytes(&out_meta, meta_bytes.to_vec(), false);
        }
    }

    fn rewrite_model_refs(&mut self, ws: &mut PackWorkspace<'_>, node: &mut Value) {
        match node {
            Value::Object(obj) => {
                let keys: Vec<String> = obj.keys().cloned().collect();
                for k in keys {
                    if (k == "parent" || k == "model")
                        && let Some(ref_str) = obj.get(&k).and_then(|v| v.as_str()).map(str::to_string)
                    {
                        if let Some(out_ref) = self.install_model(ws, &ref_str) {
                            obj.insert(k, Value::String(out_ref));
                        }
                    } else if k == "textures" {
                        if let Some(Value::Object(tex_obj)) = obj.get(&k) {
                            let refs: Vec<String> = tex_obj
                                .values()
                                .filter_map(|v| v.as_str().map(str::to_string))
                                .collect();
                            for t in refs {
                                self.ensure_texture(ws, &t);
                            }
                        }
                    } else if k == "texture" {
                        if let Some(t_str) = obj.get(&k).and_then(|v| v.as_str()).map(str::to_string) {
                            self.ensure_texture(ws, &t_str);
                        }
                    } else if let Some(child) = obj.get_mut(&k) {
                        self.rewrite_model_refs(ws, child);
                    }
                }
            }
            Value::Array(arr) => {
                for it in arr.iter_mut() {
                    self.rewrite_model_refs(ws, it);
                }
            }
            _ => {}
        }
    }
}

pub fn migrate_items(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    warnings: &mut Vec<String>,
    ct: &CancellationToken,
) -> usize {
    if target.pack_format < 6
        || target.pack_format >= 98
        || (target.id.starts_with("1.16")
            && !matches!(target.id.as_str(), "1.16.2" | "1.16.3" | "1.16.4" | "1.16.5"))
    {
        return 0;
    }

    let Some(cat_bytes) = PackAssetCatalog::try_read_bundle_bytes("via-items/catalog.json") else {
        return 0;
    };
    let Ok(Value::Object(cat_root)) = serde_json::from_slice::<Value>(cat_bytes) else {
        return 0;
    };
    let (Some(profiles_obj), Some(items_obj), Some(models_obj)) = (
        cat_root.get("profiles").and_then(|v| v.as_object()),
        cat_root.get("items").and_then(|v| v.as_object()),
        cat_root.get("models").and_then(|v| v.as_object()),
    ) else {
        return 0;
    };
    let langs_obj = cat_root.get("languages").and_then(|v| v.as_object());

    let mut selected_profile: Option<&Map<String, Value>> = None;
    let mut best_format = -1i32;
    for (k, v) in profiles_obj {
        if let Ok(fmt) = k.parse::<i32>()
            && fmt <= target.pack_format
            && fmt > best_format
            && let Some(pobj) = v.as_object()
        {
            best_format = fmt;
            selected_profile = Some(pobj);
        }
    }
    let Some(selected_profile) = selected_profile else {
        return 0;
    };
    let Some(rules_arr) = selected_profile.get("rules").and_then(|v| v.as_array()) else {
        return 0;
    };
    let carriers_obj = selected_profile.get("carriers").and_then(|v| v.as_object());

    let mut ctx = ViaCtx {
        target,
        models_obj,
        installed_models: HashMap::new(),
    };
    let mut carrier_buckets: HashMap<String, Vec<ViaRule>> = HashMap::new();

    for r_node in rules_arr {
        if ct.is_cancelled() {
            return 0;
        }
        let Some(r) = r_node.as_object() else {
            continue;
        };
        let item = r.get("item").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let carrier = r.get("carrier").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let cmd = r.get("cmd").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let key = r.get("key").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let id = r.get("id").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let Some(item_model) = items_obj
            .get(&item)
            .and_then(|v| v.get("model"))
            .and_then(|v| v.as_str())
        else {
            continue;
        };

        let Some(installed_ref) = ctx.install_model(ws, &format!("minecraft:{item_model}")) else {
            continue;
        };

        if carrier.ends_with("_spawn_egg")
            || matches!(
                carrier.as_str(),
                "leather_horse_armor"
                    | "tipped_arrow"
                    | "potion"
                    | "splash_potion"
                    | "lingering_potion"
                    | "firework_star"
            )
        {
            strip_tint_index(ws, &installed_ref);
        }

        carrier_buckets.entry(carrier.clone()).or_default().push(ViaRule {
            item,
            carrier,
            cmd,
            nbt_key: key,
            nbt_id: id,
            model: installed_ref,
        });
    }

    let mut count = 0usize;
    let mut manifest_items = Vec::new();
    for (carrier, rules) in &carrier_buckets {
        if ct.is_cancelled() {
            return count;
        }
        let model_path = format!("assets/minecraft/models/item/{carrier}.json");
        let saved_base = format!("rpc/via-bridge/base/{carrier}.json");
        let current: Map<String, Value> = ws
            .try_parse_json(&model_path)
            .and_then(|v| v.as_object().cloned())
            .or_else(|| {
                model_integrity::try_get_native_model(
                    target.pack_format,
                    &format!("minecraft:item/{carrier}"),
                )
            })
            .or_else(|| {
                carriers_obj
                    .and_then(|c| c.get(carrier))
                    .and_then(|v| v.as_object().cloned())
            })
            .unwrap_or_else(|| {
                let mut m = Map::new();
                m.insert(
                    "parent".to_string(),
                    Value::String("minecraft:item/generated".to_string()),
                );
                m.insert(
                    "textures".to_string(),
                    json!({ "layer0": format!("minecraft:item/{carrier}") }),
                );
                m
            });

        let has_bridge_flag = current.get("rpc_via_bridge").is_some_and(|v| {
            v.as_i64() == Some(1) || v.as_str() == Some("1")
        });
        let original = if has_bridge_flag
            && let Some(Value::Object(saved)) = ws.try_parse_json(&saved_base)
        {
            saved
        } else {
            current
        };

        if !ws.exists(&saved_base) {
            ws.write_json(&saved_base, &Value::Object(original.clone()), true, false);
        }

        if target.pack_format < 46 {
            write_legacy_overrides_and_cit(ws, carrier, &original, rules, warnings);
        } else {
            write_modern_item_definition(ws, target, carrier, rules);
        }

        for rule in rules {
            manifest_items.push(json!({
                "item": rule.item,
                "carrier": rule.carrier,
                "custom_model_data": rule.cmd,
                "nbt_key": rule.nbt_key,
                "nbt_id": rule.nbt_id,
                "model": rule.model
            }));
            count += 1;
        }
    }

    if let Some(langs) = langs_obj {
        for (lang_key, trans_val) in langs {
            let Some(translations) = trans_val.as_object() else {
                continue;
            };
            let lang_path = format!("assets/minecraft/lang/{lang_key}.json");
            let mut existing = ws
                .try_parse_json(&lang_path)
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();
            for rules in carrier_buckets.values() {
                for rule in rules {
                    let val = translations
                        .get(&format!("item.minecraft.{}", rule.item))
                        .or_else(|| translations.get(&format!("block.minecraft.{}", rule.item)));
                    let vb_key = format!("vb.item.{}", rule.item);
                    if let Some(v) = val
                        && !existing.contains_key(&vb_key)
                    {
                        existing.insert(vb_key, v.clone());
                    }
                }
            }
            ws.write_json(&lang_path, &Value::Object(existing), true, true);
        }
    }

    let prof_ver = selected_profile
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or(&target.id);
    let manifest = json!({
        "schema": 1,
        "client": target.id,
        "registry_profile": prof_ver,
        "items": manifest_items
    });
    ws.write_json("rpc/via-bridge/manifest.json", &manifest, true, false);
    if let Some(notice) = PackAssetCatalog::try_read_bundle_bytes("via-items/NOTICE.txt") {
        ws.write_bytes("rpc/via-bridge/NOTICE.txt", notice.to_vec(), false);
    }

    if count > 0 {
        let mode_str = if target.pack_format < 46 {
            " / OptiFine CIT / Chime"
        } else {
            " / 原生选择树"
        };
        warnings.push(format!(
            "协议物品外观：已为 {} 生成 {count} 个新版物品的跨协议 CustomModelData{mode_str} 映射。",
            target.id
        ));
    }
    count
}

pub fn migrate_sounds(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    warnings: &mut Vec<String>,
) -> usize {
    if target.pack_format >= 34 {
        return 0;
    }
    let Some(sounds_bytes) = PackAssetCatalog::try_read_bundle_bytes("via-items/sounds.json") else {
        return 0;
    };
    let Ok(Value::Object(events_obj)) = serde_json::from_slice::<Value>(sounds_bytes) else {
        return 0;
    };

    const SOUNDS_PATH: &str = "assets/minecraft/sounds.json";
    const ALIAS_PATH: &str = "assets/rpc/sounds.json";
    let mut sounds = ws
        .try_parse_json(SOUNDS_PATH)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let mut aliases = ws
        .try_parse_json(ALIAS_PATH)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();

    let mut added = 0usize;
    let mut installed_ogg = 0usize;
    let mut event_records = Vec::new();

    for (ev_name, ev_val) in events_obj {
        let Some(ev_def) = ev_val.as_object() else {
            continue;
        };
        if !sounds.contains_key(&ev_name) {
            let mut def_copy = ev_def.clone();
            def_copy.insert("replace".to_string(), Value::Bool(true));
            sounds.insert(ev_name.clone(), Value::Object(def_copy));
            added += 1;
        }

        if let Some(sound_arr) = sounds
            .get(&ev_name)
            .and_then(|e| e.get("sounds"))
            .and_then(|s| s.as_array())
        {
            for s_entry in sound_arr {
                if s_entry
                    .as_object()
                    .and_then(|o| o.get("type"))
                    .and_then(|v| v.as_str())
                    == Some("event")
                {
                    continue;
                }
                let raw_name = s_entry
                    .as_str()
                    .or_else(|| s_entry.get("name").and_then(|v| v.as_str()));
                let Some(rn) = raw_name else {
                    continue;
                };
                if rn.is_empty() {
                    continue;
                }
                let (ns, name) = split_ref(rn);
                if ns != "minecraft" {
                    continue;
                }
                let rel_ogg = format!("{name}.ogg");
                if rel_ogg == "random/bow.ogg" {
                    continue;
                }
                let dest_ogg = format!("assets/minecraft/sounds/{rel_ogg}");
                if !ws.exists(&dest_ogg)
                    && let Some(ogg_bytes) =
                        PackAssetCatalog::try_read_bundle_bytes(&format!("via-items/audio/{rel_ogg}"))
                {
                    ws.write_bytes(&dest_ogg, ogg_bytes.to_vec(), false);
                    installed_ogg += 1;
                }
            }
        }

        let alias_def = json!({
            "replace": true,
            "sounds": [
                {
                    "name": format!("minecraft:{ev_name}"),
                    "type": "event"
                }
            ]
        });
        let bridge_enabled = if !aliases.contains_key(&ev_name) {
            aliases.insert(ev_name.clone(), alias_def);
            true
        } else {
            false
        };

        event_records.push(json!({
            "event": format!("minecraft:{ev_name}"),
            "bridge_event": if bridge_enabled { Value::String(format!("rpc:{ev_name}")) } else { Value::Null }
        }));
    }

    if let Some(lang_bytes) = PackAssetCatalog::try_read_bundle_bytes("via-items/audio-languages.json")
        && let Ok(Value::Object(lang_map)) = serde_json::from_slice::<Value>(lang_bytes)
    {
        for (lk, lv) in lang_map {
            let Some(trans) = lv.as_object() else {
                continue;
            };
            let lp = format!("assets/minecraft/lang/{lk}.json");
            let mut cur = ws
                .try_parse_json(&lp)
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();
            for (tk, tv) in trans {
                if !cur.contains_key(tk.as_str()) {
                    cur.insert(tk.clone(), tv.clone());
                }
            }
            ws.write_json(&lp, &Value::Object(cur), true, true);
        }
    }

    ws.write_json(SOUNDS_PATH, &Value::Object(sounds), true, true);
    ws.write_json(ALIAS_PATH, &Value::Object(aliases), true, true);
    ws.write_json(
        "rpc/via-bridge/audio.json",
        &json!({
            "schema": 1,
            "client": target.id,
            "events": event_records
        }),
        true,
        false,
    );

    warnings.push(format!(
        "协议物品音效：已为 {} 补齐 {added} 个原声事件与 {installed_ogg} 个 Ogg 音频文件，并注册 rpc: 桥接事件。",
        target.id
    ));
    added + installed_ogg
}

fn write_legacy_overrides_and_cit(
    ws: &mut PackWorkspace<'_>,
    carrier: &str,
    original: &Map<String, Value>,
    rules: &[ViaRule],
    warnings: &mut Vec<String>,
) {
    let orig_overrides: Vec<Value> = original
        .get("overrides")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut usable: Vec<&ViaRule> = Vec::new();
    for r in rules {
        let collision = orig_overrides.iter().any(|ov| {
            ov.get("predicate")
                .and_then(|p| p.get("custom_model_data"))
                .and_then(|v| v.as_f64())
                .is_some_and(|d| (d - r.cmd as f64).abs() < 0.001)
        });
        if collision {
            warnings.push(format!(
                "协议物品 {}：原包已使用 CustomModelData={}，保留原数字规则并仅生成 CIT/Chime 标签规则。",
                r.item, r.cmd
            ));
        } else {
            usable.push(r);
        }
    }

    if !usable.is_empty() {
        let base_ref = format!("rpc:via/base/{carrier}");
        let mut base_obj = original.clone();
        base_obj.shift_remove("overrides");
        ws.write_json(
            &format!("assets/rpc/models/via/base/{carrier}.json"),
            &Value::Object(base_obj),
            true,
            true,
        );

        let mut thresholds: BTreeSet<i64> = BTreeSet::new();
        for u in &usable {
            thresholds.insert(u.cmd as i64);
            thresholds.insert(u.cmd as i64 + 1);
        }
        let min_th = *thresholds.iter().next().unwrap_or(&0) as f64;
        let mut extra_floats: Vec<f64> = Vec::new();
        for ov in &orig_overrides {
            if let Some(d) = ov
                .get("predicate")
                .and_then(|p| p.get("custom_model_data"))
                .and_then(|v| v.as_f64())
                && d >= min_th
            {
                if d.fract() == 0.0 {
                    thresholds.insert(d as i64);
                } else {
                    extra_floats.push(d);
                }
            }
        }
        let mut all_thresholds: Vec<(f64, Value)> = thresholds
            .into_iter()
            .map(|i| (i as f64, Value::from(i)))
            .collect();
        for ef in extra_floats {
            if !all_thresholds.iter().any(|(x, _)| (*x - ef).abs() < 1e-9) {
                all_thresholds.push((ef, Value::from(ef)));
            }
        }
        all_thresholds.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut new_overrides = orig_overrides.clone();
        for (th_num, th_val) in all_thresholds {
            new_overrides.push(json!({
                "predicate": { "custom_model_data": th_val },
                "model": base_ref
            }));
            if (th_num - th_num.round()).abs() < 1e-9
                && let Some(matched) = usable.iter().find(|u| u.cmd as f64 == th_num.round())
            {
                new_overrides.push(json!({
                    "predicate": { "custom_model_data": th_val },
                    "model": matched.model
                }));
            }
        }

        let mut out_model = original.clone();
        out_model.insert("overrides".to_string(), Value::Array(new_overrides));
        out_model.insert("rpc_via_bridge".to_string(), Value::from(1));
        ws.write_json(
            &format!("assets/minecraft/models/item/{carrier}.json"),
            &Value::Object(out_model),
            true,
            true,
        );
    }

    // Chime + OptiFine CIT
    let chime_path = format!("assets/minecraft/overrides/item/{carrier}.json");
    let mut chime_obj = ws
        .try_parse_json(&chime_path)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_else(|| {
            let mut m = Map::new();
            m.insert("overrides".to_string(), Value::Array(Vec::new()));
            m
        });
    let mut chime_arr = chime_obj
        .get("overrides")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    for r in rules {
        let mut keys = vec![r.nbt_key.clone()];
        if let Some(mid) = r
            .nbt_key
            .strip_prefix("VB|Protocol")
            .and_then(|s| s.strip_suffix("|id"))
            && let Some(to_idx) = mid.find("To")
            && to_idx > 0
        {
            keys.push(format!(
                "VB|Protocol{}To{}|id",
                &mid[to_idx + 2..],
                &mid[..to_idx]
            ));
        }

        for (i, k) in keys.iter().enumerate() {
            let mut nbt_map = Map::new();
            nbt_map.insert(k.clone(), Value::from(r.nbt_id));
            chime_arr.push(json!({
                "predicate": { "nbt": Value::Object(nbt_map) },
                "model": r.model
            }));

            let cit_text = format!(
                "type=item\nmatchItems=minecraft:{carrier}\nmodel={}\nnbt.{k}={}\n",
                r.model, r.nbt_id
            );
            ws.write_text(
                &format!("assets/minecraft/optifine/cit/rpc_via/{}_{i}.properties", r.item),
                cit_text,
                true,
            );
        }
    }
    chime_obj.insert("overrides".to_string(), Value::Array(chime_arr));
    ws.write_json(&chime_path, &Value::Object(chime_obj), true, true);
}

fn write_modern_item_definition(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    carrier: &str,
    rules: &[ViaRule],
) {
    let path = format!("assets/minecraft/items/{carrier}.json");
    let existing = ws.try_parse_json(&path);
    let fallback = existing
        .as_ref()
        .and_then(|e| e.get("model"))
        .cloned()
        .unwrap_or_else(|| {
            json!({
                "type": "minecraft:model",
                "model": model_integrity::default_item_model(
                    target.pack_format,
                    carrier,
                    ws.exists(&format!("assets/minecraft/models/item/{carrier}.json")),
                )
            })
        });

    let mut by_threshold: BTreeMap<i32, Value> = BTreeMap::new();
    for r in rules {
        by_threshold
            .entry(r.cmd)
            .or_insert_with(|| json!({ "type": "minecraft:model", "model": r.model }));
        by_threshold
            .entry(r.cmd + 1)
            .or_insert_with(|| fallback.clone());
    }
    let entries_arr: Vec<Value> = by_threshold
        .into_iter()
        .map(|(threshold, model)| {
            json!({
                "threshold": threshold,
                "model": model
            })
        })
        .collect();

    let numeric = json!({
        "type": "minecraft:range_dispatch",
        "property": "minecraft:custom_model_data",
        "index": 0,
        "entries": entries_arr,
        "fallback": fallback
    });

    let cases_arr: Vec<Value> = rules
        .iter()
        .map(|r| {
            json!({
                "when": format!("minecraft:{}", r.item),
                "model": {
                    "type": "minecraft:model",
                    "model": r.model
                }
            })
        })
        .collect();

    let root = json!({
        "model": {
            "type": "minecraft:select",
            "property": "minecraft:custom_model_data",
            "index": 0,
            "cases": cases_arr,
            "fallback": numeric
        },
        "rpc_via_bridge": 1
    });
    ws.write_json(&path, &root, true, true);
}

fn strip_tint_index(ws: &mut PackWorkspace<'_>, model_ref: &str) {
    let (ns, name) = split_ref(model_ref);
    let path = format!("assets/{ns}/models/{name}.json");
    let Some(Value::Object(mut obj)) = ws.try_parse_json(&path) else {
        return;
    };
    if let Some(Value::Array(elements)) = obj.get_mut("elements") {
        let mut touched = false;
        for el in elements.iter_mut() {
            let Some(faces) = el.get_mut("faces").and_then(|v| v.as_object_mut()) else {
                continue;
            };
            for (_, fv) in faces.iter_mut() {
                if let Some(face_obj) = fv.as_object_mut()
                    && face_obj.shift_remove("tintindex").is_some()
                {
                    touched = true;
                }
            }
        }
        if touched {
            ws.write_json(&path, &Value::Object(obj), true, true);
        }
    }
}

fn split_ref(reference: &str) -> (&str, &str) {
    match reference.find(':') {
        Some(idx) if idx > 0 => (&reference[..idx], &reference[idx + 1..]),
        _ => ("minecraft", reference),
    }
}

fn is_safe_id(ns: &str, name: &str) -> bool {
    !ns.is_empty()
        && !name.is_empty()
        && !name.contains("..")
        && !name.starts_with('/')
        && !name.ends_with('/')
}
