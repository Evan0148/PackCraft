use std::collections::{BTreeMap, HashMap, HashSet};
use serde_json::{Value, json};

use crate::contracts::{DroppedFeature, ItemMigrationRecord};
use crate::error::{CancellationToken, RpcResult};
use crate::io::{OutputEntry, PackSource};
use crate::ir::item_model_gen::{self, snap_compass_threshold};
use crate::ir::{DispatchEntry, ItemRule, ModelNode, RuleCondition};
use crate::migrators::model_integrity;
use crate::parsers::cit_parser::{self, CitRule};
use crate::parsers::overrides_parser::{self, OverridesModel, ParsedOverride};

#[derive(Debug, Default)]
pub struct ItemModelMigrationResult {
    pub outputs: Vec<OutputEntry>,
    pub replacements: HashMap<String, Vec<u8>>,
    pub deletions: HashSet<String>,
    pub records: Vec<ItemMigrationRecord>,
    pub dropped: Vec<DroppedFeature>,
    pub warnings: Vec<String>,
}

fn sanitize_item_id(item_id: &str) -> &str {
    match item_id.rfind('/') {
        Some(idx) => &item_id[idx + 1..],
        None => item_id,
    }
}

pub fn migrate(
    source: &dyn PackSource,
    prefix: &str,
    target_format: i32,
    ct: &CancellationToken,
) -> RpcResult<ItemModelMigrationResult> {
    let mut result = ItemModelMigrationResult::default();
    let entries: Vec<String> = source.entries().into_iter().map(|e| e.path).collect();
    let mut relocated: HashMap<String, String> = HashMap::new();

    // ---- 修正包内既有 items 定义里失效的方块物品模型引用 ----
    for entry in entries
        .iter()
        .filter(|p| p.starts_with("assets/") && p.contains("/items/") && p.ends_with(".json"))
    {
        ct.check()?;
        let raw = source.read_entry(entry)?;
        let Ok(mut value) = serde_json::from_slice::<Value>(&raw) else {
            continue;
        };
        let mut pack_has = |name: &str| {
            source.exists(&format!("assets/minecraft/models/item/{name}.json"))
        };
        if model_integrity::repair_item_definition_models(&mut value, target_format, &mut pack_has) {
            result
                .replacements
                .insert(entry.clone(), serialize_compact(&value));
        }
    }

    // ---- 收集并解析 CIT ----
    let mut cit_rules: Vec<(CitRule, String)> = Vec::new();
    for entry in entries.iter().filter(|p| is_cit_properties(p)) {
        ct.check()?;
        let ns = ns_of(entry);
        let text = source.read_text(entry)?;
        cit_rules.push((cit_parser::parse(entry, &text), ns));
    }

    // ---- 收集并解析 overrides ----
    let mut overrides_models: Vec<OverridesModel> = Vec::new();
    for entry in entries.iter().filter(|p| {
        p.starts_with("assets/") && p.ends_with(".json") && p.contains("/models/item/")
    }) {
        ct.check()?;
        let text = source.read_text(entry)?;
        if !text.contains("\"overrides\"") {
            continue;
        }
        if let Ok(Some(model)) = overrides_parser::parse(entry, &text) {
            overrides_models.push(model);
        }
    }

    // ---- overrides 模型 ----
    for model in &overrides_models {
        ct.check()?;
        handle_overrides_model(model, &mut result, source)?;
    }

    // ---- CIT 规则按物品分组 ----
    let mut by_item: BTreeMap<String, Vec<(CitRule, String)>> = BTreeMap::new();
    for (rule, ns) in cit_rules {
        if !rule.unsupported_aspects.is_empty() {
            let item_label = if !rule.items.is_empty() {
                rule.items.join(",")
            } else {
                cit_parser::infer_item_id(&rule.source_entry)
            };
            for aspect in &rule.unsupported_aspects {
                result.dropped.push(DroppedFeature {
                    feature: aspect.clone(),
                    item: Some(item_label.clone()),
                    reason: format!("CIT 规则整体放弃：{aspect}"),
                });
            }
            continue;
        }
        let item_ids = if !rule.items.is_empty() {
            rule.items.clone()
        } else {
            vec![cit_parser::infer_item_id(&rule.source_entry)]
        };
        for item in item_ids {
            by_item
                .entry(item)
                .or_default()
                .push((rule.clone(), ns.clone()));
        }
    }

    for (item, rules) in &by_item {
        ct.check()?;
        handle_cit_item(
            item,
            rules,
            &mut result,
            &mut relocated,
            source,
            prefix,
            target_format,
            ct,
        )?;
    }

    Ok(result)
}

fn handle_cit_item(
    item: &str,
    cit_rules: &[(CitRule, String)],
    result: &mut ItemModelMigrationResult,
    relocated: &mut HashMap<String, String>,
    source: &dyn PackSource,
    prefix: &str,
    target_format: i32,
    ct: &CancellationToken,
) -> RpcResult<()> {
    let item_simple = match item.find(':') {
        Some(idx) => &item[idx + 1..],
        None => item,
    };
    let mut sorted = cit_rules.to_vec();
    sorted.sort_by(|a, b| {
        b.0.weight
            .cmp(&a.0.weight)
            .then_with(|| a.0.source_entry.cmp(&b.0.source_entry))
    });

    let mut rules = Vec::new();
    for (cit, ns) in &sorted {
        ct.check()?;
        let mut conditions = Vec::new();
        if let Some(encs) = &cit.enchantments {
            conditions.push(RuleCondition::Enchantment {
                enchantments: encs.clone(),
                levels: cit.enchantment_levels,
            });
        } else if cit.enchantment_levels.is_some() {
            conditions.push(RuleCondition::Enchanted);
        }
        if let Some((min, max)) = cit.stack_size {
            conditions.push(RuleCondition::Count {
                min,
                max,
                normalized: false,
            });
        }
        if let Some((min, max)) = cit.damage {
            conditions.push(RuleCondition::Damage {
                min,
                max,
                normalized: false,
            });
        }

        let model_id = if let Some(mv) = &cit.model {
            resolve_cit_model(mv, cit, item_simple, prefix, ns, source, result, relocated)?
        } else if let Some(tv) = &cit.texture {
            relocate_texture_as_wrapper(tv, cit, item_simple, prefix, ns, source, result, relocated)?
        } else {
            None
        };

        let Some(model_id) = model_id else {
            result.warnings.push(format!(
                "CIT 规则 {} 没有 model/texture 或解析失败，已跳过。",
                cit.source_entry
            ));
            continue;
        };

        rules.push(ItemRule {
            source: format!("cit:{}", cit.source_entry),
            weight: cit.weight,
            conditions,
            model_id,
            targets_base_model: false,
        });
    }

    if rules.is_empty() {
        return Ok(());
    }

    let node = item_model_gen::build_general(
        &rules,
        &model_integrity::default_item_model(
            target_format,
            item_simple,
            source.exists(&format!("assets/minecraft/models/item/{item_simple}.json")),
        ),
        item_model_gen::DEFAULT_MAX_STACK_SIZE,
    );
    emit_item_definition(item_simple, &node, result);
    result.records.push(ItemMigrationRecord {
        item: item_simple.to_string(),
        source: format!("cit:{}", cit_root_label(&cit_rules[0].0.source_entry)),
        rules: rules.len(),
        condition: describe(&rules),
    });
    Ok(())
}

fn cit_root_label(source_entry: &str) -> &str {
    match source_entry.find("/optifine/") {
        Some(idx) => &source_entry[idx + 1..],
        None => source_entry,
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_cit_model(
    value: &str,
    cit: &CitRule,
    item_simple: &str,
    prefix: &str,
    ns: &str,
    source: &dyn PackSource,
    result: &mut ItemModelMigrationResult,
    relocated: &mut HashMap<String, String>,
) -> RpcResult<Option<String>> {
    let v = strip_suffix_ci(value, ".json");
    let candidates = [
        format!("{}.json", join_rel(&cit.properties_dir, v)),
        format!("{}.json", join_rel(&optifine_root(ns), v)),
    ];
    for candidate in &candidates {
        if source.exists(candidate) {
            return Ok(Some(relocate_model_file(
                candidate,
                item_simple,
                prefix,
                source,
                result,
                relocated,
            )?));
        }
    }

    let (ns_part, path_part) = match v.split_once(':') {
        Some((a, b)) => (a, b),
        None => ("minecraft", v),
    };
    let vanilla_path = format!("assets/{ns_part}/models/{path_part}.json");
    if source.exists(&vanilla_path) {
        return Ok(Some(format!("{ns_part}:{path_part}")));
    }

    result.warnings.push(format!(
        "CIT 模型 '{}'（{}）在包内找不到，规则已跳过。",
        value, cit.source_entry
    ));
    Ok(None)
}

#[allow(clippy::too_many_arguments)]
fn relocate_texture_as_wrapper(
    value: &str,
    cit: &CitRule,
    item_simple: &str,
    prefix: &str,
    ns: &str,
    source: &dyn PackSource,
    result: &mut ItemModelMigrationResult,
    relocated: &mut HashMap<String, String>,
) -> RpcResult<Option<String>> {
    let Some(texture_id) =
        resolve_cit_texture_id(value, cit, item_simple, prefix, ns, source, result, relocated)
    else {
        return Ok(None);
    };

    let name = dest_stem(strip_ext(value), item_simple);
    let dest_entry = format!("assets/minecraft/models/item/{prefix}/{item_simple}/{name}.json");
    let wrapper = json!({
        "parent": "minecraft:item/generated",
        "textures": { "layer0": texture_id }
    });
    result.outputs.push(OutputEntry::Bytes {
        path: dest_entry,
        data: serialize_compact(&wrapper),
    });
    Ok(Some(format!("minecraft:item/{prefix}/{item_simple}/{name}")))
}

#[allow(clippy::too_many_arguments)]
fn resolve_cit_texture_id(
    value: &str,
    cit: &CitRule,
    item_simple: &str,
    prefix: &str,
    ns: &str,
    source: &dyn PackSource,
    result: &mut ItemModelMigrationResult,
    relocated: &mut HashMap<String, String>,
) -> Option<String> {
    let v = strip_suffix_ci(value, ".png");
    let candidates = [
        format!("{}.png", join_rel(&cit.properties_dir, v)),
        format!("{}.png", join_rel(&optifine_root(ns), v)),
    ];
    for candidate in &candidates {
        if source.exists(candidate) {
            return Some(relocate_texture_file(
                candidate,
                item_simple,
                prefix,
                result,
                relocated,
            ));
        }
    }

    if let Some((ns_part, tail)) = v.split_once(':')
        && source.exists(&format!("assets/{ns_part}/{tail}.png"))
    {
        return Some(format!("{ns_part}:{tail}"));
    }

    result.warnings.push(format!(
        "CIT 贴图 '{}'（{}）在包内找不到，规则已跳过。",
        value, cit.source_entry
    ));
    None
}

fn relocate_model_file(
    cit_model_entry: &str,
    item_simple: &str,
    prefix: &str,
    source: &dyn PackSource,
    result: &mut ItemModelMigrationResult,
    relocated: &mut HashMap<String, String>,
) -> RpcResult<String> {
    if let Some(existing) = relocated.get(cit_model_entry) {
        return Ok(existing.clone());
    }

    let stem = stem_of(cit_model_entry);
    let name = dest_stem(stem, item_simple);
    let dest_entry = format!("assets/minecraft/models/item/{prefix}/{item_simple}/{name}.json");
    let dest_id = format!("minecraft:item/{prefix}/{item_simple}/{name}");

    let bytes = source.read_entry(cit_model_entry)?;
    let mut root_opt: Option<Value> = serde_json::from_slice(&bytes).ok();
    let mut changed = false;

    if let Some(Value::Object(obj)) = &mut root_opt {
        let model_dir = match cit_model_entry.rfind('/') {
            Some(i) => &cit_model_entry[..=i],
            None => "",
        };
        if let Some(parent) = obj.get("parent").and_then(|v| v.as_str()).map(str::to_string) {
            let normalized = normalize_model_id(&parent);
            if normalized != parent {
                obj.insert("parent".to_string(), Value::String(normalized));
                changed = true;
            }
        }
        if let Some(Value::Object(textures)) = obj.get_mut("textures") {
            let keys: Vec<String> = textures.keys().cloned().collect();
            for key in keys {
                let Some(tex_ref) = textures.get(&key).and_then(|v| v.as_str()).map(str::to_string)
                else {
                    continue;
                };
                let new_tex = rewrite_texture_ref(
                    &tex_ref,
                    model_dir,
                    item_simple,
                    prefix,
                    source,
                    result,
                    relocated,
                );
                if new_tex != tex_ref {
                    textures.insert(key, Value::String(new_tex));
                    changed = true;
                }
            }
        }
    }

    if changed && let Some(root) = &root_opt {
        result.outputs.push(OutputEntry::Bytes {
            path: dest_entry,
            data: serialize_compact(root),
        });
    } else {
        result.outputs.push(OutputEntry::CopyFromInput {
            path: dest_entry,
            source_path: cit_model_entry.to_string(),
        });
    }

    relocated.insert(cit_model_entry.to_string(), dest_id.clone());
    Ok(dest_id)
}

fn rewrite_texture_ref(
    tex_ref: &str,
    model_dir: &str,
    item_simple: &str,
    prefix: &str,
    source: &dyn PackSource,
    result: &mut ItemModelMigrationResult,
    relocated: &mut HashMap<String, String>,
) -> String {
    if tex_ref.starts_with("./") || tex_ref.starts_with("../") {
        let clean = if tex_ref.starts_with("../") {
            None
        } else {
            Some(clean_relative(&format!("{model_dir}{tex_ref}")))
        };
        if let Some(clean_path) = clean
            && !clean_path.is_empty()
        {
            let file = if clean_path.to_ascii_lowercase().ends_with(".png") {
                clean_path
            } else {
                format!("{clean_path}.png")
            };
            if source.exists(&file) {
                return relocate_texture_file(&file, item_simple, prefix, result, relocated);
            }
        }
        result.warnings.push(format!(
            "CIT 模型内的相对贴图引用 '{tex_ref}' 无法解析，保持原样。"
        ));
        return tex_ref.to_string();
    }
    normalize_model_id(tex_ref)
}

fn relocate_texture_file(
    cit_texture_entry: &str,
    item_simple: &str,
    prefix: &str,
    result: &mut ItemModelMigrationResult,
    relocated: &mut HashMap<String, String>,
) -> String {
    if let Some(existing) = relocated.get(cit_texture_entry) {
        return existing.clone();
    }
    let stem = stem_of(cit_texture_entry);
    let name = dest_stem(stem, item_simple);
    let dest_entry = format!("assets/minecraft/textures/item/{prefix}/{item_simple}/{name}.png");
    let dest_id = format!("minecraft:item/{prefix}/{item_simple}/{name}");
    result.outputs.push(OutputEntry::CopyFromInput {
        path: dest_entry,
        source_path: cit_texture_entry.to_string(),
    });
    relocated.insert(cit_texture_entry.to_string(), dest_id.clone());
    dest_id
}

fn handle_overrides_model(
    model: &OverridesModel,
    result: &mut ItemModelMigrationResult,
    _source: &dyn PackSource,
) -> RpcResult<()> {
    let item_id = sanitize_item_id(&model.item_id);
    let mut usable: Vec<&ParsedOverride> = Vec::new();
    for o in &model.overrides {
        if let Some(aspect) = &o.unsupported_aspect {
            result.dropped.push(DroppedFeature {
                feature: aspect.clone(),
                item: Some(item_id.to_string()),
                reason: format!("overrides 条目放弃：{aspect}"),
            });
        } else {
            usable.push(o);
        }
    }
    if usable.is_empty() {
        result
            .replacements
            .insert(model.entry_path.clone(), serialize_compact(&model.base_json));
        return Ok(());
    }

    // 特殊路由 1：盾牌
    if model.parent_is_builtin_entity
        && item_id == "shield"
        && usable
            .iter()
            .all(|o| o.conditions.len() == 1 && matches!(o.conditions[0], RuleCondition::UsingItem))
    {
        let blocking = usable[0];
        let node = ModelNode::PropertyCondition {
            property: "minecraft:using_item".to_string(),
            bool_key: "using_item".to_string(),
            on_true: Box::new(ModelNode::Special {
                special_type: "minecraft:shield".to_string(),
                base: overrides_parser::model_ref(&blocking.model_value),
            }),
            on_false: Box::new(ModelNode::Special {
                special_type: "minecraft:shield".to_string(),
                base: model.self_model_id.clone(),
            }),
        };
        emit_item_definition(item_id, &node, result);
        result
            .replacements
            .insert(model.entry_path.clone(), serialize_compact(&model.base_json));
        result.records.push(ItemMigrationRecord {
            item: item_id.to_string(),
            source: format!("overrides:{}", model.entry_path),
            rules: 1,
            condition: "condition:using_item+special".to_string(),
        });
        return Ok(());
    }

    // 特殊路由 2：指南针 angle 谓词
    if usable.iter().all(|o| {
        o.conditions.len() == 1 && matches!(o.conditions[0], RuleCondition::CompassAngle { .. })
    }) && overrides_parser::is_collapsible_wrapper(&model.base_json)
    {
        let collapsed = overrides_parser::collapse_to_model_id(&model.base_json);
        let base_ref = ModelNode::ModelRef {
            model_id: collapsed,
        };
        let mut raw_entries: Vec<(f64, ModelNode)> = usable
            .iter()
            .map(|o| {
                let angle = match o.conditions[0] {
                    RuleCondition::CompassAngle { angle } => angle,
                    _ => 0.0,
                };
                let mdl = if o.targets_base_model {
                    base_ref.clone()
                } else {
                    ModelNode::ModelRef {
                        model_id: overrides_parser::model_ref(&o.model_value),
                    }
                };
                (snap_compass_threshold(angle), mdl)
            })
            .collect();
        raw_entries.push((0.0, base_ref));

        let mut deduped: Vec<(f64, ModelNode)> = Vec::new();
        for (th, m) in raw_entries {
            if !deduped.iter().any(|(x, _)| (x - th).abs() < 1e-12) {
                deduped.push((th, m));
            }
        }
        deduped.sort_by(|a, b| a.0.total_cmp(&b.0));

        let entries: Vec<DispatchEntry> = deduped
            .into_iter()
            .map(|(threshold, mdl)| DispatchEntry {
                threshold,
                decimal_style: true,
                model: mdl,
            })
            .collect();

        let mut extras_s = BTreeMap::new();
        extras_s.insert("target".to_string(), "spawn".to_string());
        let mut extras_l = BTreeMap::new();
        extras_l.insert("target".to_string(), "lodestone".to_string());
        let mut scale = BTreeMap::new();
        scale.insert("scale".to_string(), 32.0);

        let spawn = ModelNode::RangeDispatch {
            property: "minecraft:compass".to_string(),
            normalize: None,
            entries: entries.clone(),
            fallback: None,
            double_extras: scale.clone(),
            string_extras: extras_s,
        };
        let lodestone = ModelNode::RangeDispatch {
            property: "minecraft:compass".to_string(),
            normalize: None,
            entries,
            fallback: None,
            double_extras: scale,
            string_extras: extras_l,
        };
        let root = ModelNode::HasComponent {
            component: "minecraft:lodestone_tracker".to_string(),
            ignore_default: false,
            on_true: Box::new(lodestone),
            on_false: Box::new(spawn),
        };
        emit_item_definition(item_id, &root, result);
        result.deletions.insert(model.entry_path.clone());
        result.records.push(ItemMigrationRecord {
            item: item_id.to_string(),
            source: format!("overrides:{}", model.entry_path),
            rules: usable.len(),
            condition: "compass:special".to_string(),
        });
        result.warnings.push(format!(
            "{item_id}：angle 谓词已按原版 1.21.10 compass 结构重写（lodestone 分支复制自 spawn 分支）。"
        ));
        return Ok(());
    }

    // 通用路径
    let rules: Vec<ItemRule> = usable
        .iter()
        .map(|o| ItemRule {
            source: format!("overrides:{}", model.entry_path),
            weight: 0,
            conditions: o.conditions.clone(),
            model_id: if o.targets_base_model {
                if overrides_parser::is_collapsible_wrapper(&model.base_json) {
                    overrides_parser::collapse_to_model_id(&model.base_json)
                } else {
                    model.self_model_id.clone()
                }
            } else {
                overrides_parser::model_ref(&o.model_value)
            },
            targets_base_model: false,
        })
        .collect();

    let general_node = item_model_gen::build_general(
        &rules,
        &model.self_model_id,
        item_model_gen::DEFAULT_MAX_STACK_SIZE,
    );
    emit_item_definition(item_id, &general_node, result);
    result
        .replacements
        .insert(model.entry_path.clone(), serialize_compact(&model.base_json));
    result.records.push(ItemMigrationRecord {
        item: item_id.to_string(),
        source: format!("overrides:{}", model.entry_path),
        rules: rules.len(),
        condition: describe(&rules),
    });
    Ok(())
}

fn emit_item_definition(item_simple: &str, node: &ModelNode, result: &mut ItemModelMigrationResult) {
    let entry = format!("assets/minecraft/items/{item_simple}.json");
    result.outputs.push(OutputEntry::Bytes {
        path: entry,
        data: item_model_gen::write_item_definition(node),
    });
}

fn describe(rules: &[ItemRule]) -> String {
    let mut bools = Vec::new();
    let mut nums = Vec::new();
    for r in rules {
        for c in &r.conditions {
            if c.is_boolean() {
                let s = match c {
                    RuleCondition::Enchanted => "has_component",
                    RuleCondition::Enchantment { .. } => "component",
                    RuleCondition::UsingItem => "using_item",
                    RuleCondition::MainHand { .. } => "main_hand",
                    _ => "condition",
                };
                if !bools.contains(&s) {
                    bools.push(s);
                }
            } else {
                let s = match c {
                    RuleCondition::Count { .. } => "count",
                    RuleCondition::Damage { .. } => "damage",
                    RuleCondition::Cooldown { .. } => "cooldown",
                    RuleCondition::Time { .. } => "time",
                    RuleCondition::CustomModelData { .. } => "custom_model_data",
                    RuleCondition::CompassAngle { .. } => "compass",
                    _ => "numeric",
                };
                if !nums.contains(&s) {
                    nums.push(s);
                }
            }
        }
    }
    let mut parts = Vec::new();
    if !bools.is_empty() {
        parts.push(format!("condition:{}", bools.join("+")));
    }
    if !nums.is_empty() {
        parts.push(format!("range_dispatch:{}", nums.join("+")));
    }
    if parts.is_empty() {
        "unconditional".to_string()
    } else {
        parts.join("+")
    }
}

fn is_cit_properties(path: &str) -> bool {
    path.starts_with("assets/") && path.contains("/optifine/cit/") && path.ends_with(".properties")
}

fn ns_of(entry: &str) -> String {
    let rest = &entry["assets/".len()..];
    match rest.find('/') {
        Some(idx) => rest[..idx].to_string(),
        None => "minecraft".to_string(),
    }
}

fn optifine_root(ns: &str) -> String {
    format!("assets/{ns}/optifine/")
}

fn join_rel(dir: &str, rel: &str) -> String {
    let d = if dir.ends_with('/') {
        dir.to_string()
    } else {
        format!("{dir}/")
    };
    let r = rel.trim_start_matches(['.', '\\', '/']);
    format!("{d}{r}")
}

fn clean_relative(combined: &str) -> String {
    let mut stack: Vec<&str> = Vec::new();
    for p in combined.split('/').filter(|s| !s.is_empty()) {
        if p == "." {
            continue;
        }
        if p == ".." {
            if stack.is_empty() {
                return String::new();
            }
            stack.pop();
            continue;
        }
        stack.push(p);
    }
    stack.join("/")
}

fn stem_of(entry: &str) -> &str {
    let name = match entry.rfind('.') {
        Some(idx) => &entry[..idx],
        None => entry,
    };
    match name.rfind('/') {
        Some(idx) => &name[idx + 1..],
        None => name,
    }
}

fn strip_ext(value: &str) -> &str {
    let v = value.trim_start_matches(['.', '/']);
    strip_suffix_ci(strip_suffix_ci(v, ".json"), ".png")
}

fn strip_suffix_ci<'a>(s: &'a str, suffix: &str) -> &'a str {
    if s.len() >= suffix.len() && s[s.len() - suffix.len()..].eq_ignore_ascii_case(suffix) {
        &s[..s.len() - suffix.len()]
    } else {
        s
    }
}

fn dest_stem<'a>(stem: &'a str, item_simple: &str) -> &'a str {
    let k = format!("{item_simple}_");
    if stem.len() >= k.len() && stem[..k.len()].eq_ignore_ascii_case(&k) {
        &stem[k.len()..]
    } else {
        stem
    }
}

fn normalize_model_id(id: &str) -> String {
    if id.contains(':') {
        id.to_string()
    } else {
        format!("minecraft:{id}")
    }
}

pub fn serialize_compact(node: &Value) -> Vec<u8> {
    serde_json::to_vec(node).unwrap_or_default()
}
