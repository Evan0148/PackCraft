use serde_json::Value;
use crate::ir::RuleCondition;

#[derive(Debug, Clone)]
pub struct OverridesModel {
    pub entry_path: String,
    pub item_id: String,
    pub base_json: Value,
    pub parent_is_builtin_entity: bool,
    pub overrides: Vec<ParsedOverride>,
    pub self_model_id: String,
}

#[derive(Debug, Clone)]
pub struct ParsedOverride {
    pub conditions: Vec<RuleCondition>,
    pub model_value: String,
    pub targets_base_model: bool,
    pub unsupported_aspect: Option<String>,
}

pub fn parse(entry_path: &str, json_text: &str) -> Result<Option<OverridesModel>, String> {
    let mut root: Value = serde_json::from_str(json_text).map_err(|e| e.to_string())?;
    let Some(obj) = root.as_object_mut() else {
        return Ok(None);
    };

    let marker = "/models/item/";
    let marker_idx = entry_path.find(marker).ok_or_else(|| "invalid item model path".to_string())?;
    let tail = &entry_path[marker_idx + marker.len()..];
    let item_id = tail.strip_suffix(".json").unwrap_or(tail).to_string();

    let Some(overrides_val) = obj.get("overrides").cloned() else {
        return Ok(None);
    };
    let Some(overrides_arr) = overrides_val.as_array() else {
        return Ok(None);
    };
    if overrides_arr.is_empty() {
        return Ok(None);
    }

    obj.remove("overrides");
    let parent = obj.get("parent").and_then(|v| v.as_str());
    let builtin = parent == Some("builtin/entity");

    let mut parsed = Vec::new();
    for element in overrides_arr {
        let Some(entry) = element.as_object() else {
            continue;
        };
        let mut conditions = Vec::new();
        let mut unsupported = None;

        if let Some(predicate) = entry.get("predicate").and_then(|v| v.as_object()) {
            for (key, value_node) in predicate {
                let value = value_node.as_f64();
                match (key.as_str(), value) {
                    ("custom_model_data", Some(v)) => {
                        conditions.push(RuleCondition::CustomModelData { value: v as i64 });
                    }
                    ("damage", Some(v)) => {
                        conditions.push(RuleCondition::Damage {
                            min: v,
                            max: v,
                            normalized: true,
                        });
                    }
                    ("count", Some(v)) => {
                        if v > 1.0 {
                            conditions.push(RuleCondition::Count {
                                min: v as i32,
                                max: v as i32,
                                normalized: false,
                            });
                        } else {
                            let c = ((v * 64.0).round() as i32).max(1);
                            conditions.push(RuleCondition::Count {
                                min: c,
                                max: c,
                                normalized: false,
                            });
                        }
                    }
                    ("lefthanded", Some(v)) => {
                        conditions.push(RuleCondition::MainHand {
                            left: (v - 1.0).abs() < f64::EPSILON,
                        });
                    }
                    ("cooldown", Some(v)) => {
                        conditions.push(RuleCondition::Cooldown { value: v });
                    }
                    ("time", Some(v)) => {
                        conditions.push(RuleCondition::Time { value: v });
                    }
                    ("angle", Some(v)) => {
                        conditions.push(RuleCondition::CompassAngle { angle: v });
                    }
                    ("blocking", Some(v)) if (v - 1.0).abs() < f64::EPSILON => {
                        conditions.push(RuleCondition::UsingItem);
                    }
                    (other, _) => {
                        unsupported = Some(format!("overrides 谓词 {other} 无原生等价映射"));
                    }
                }
            }
        }

        let model_value = entry
            .get("model")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let targets_base = normalize(&model_value) == format!("minecraft:item/{item_id}");
        parsed.push(ParsedOverride {
            conditions,
            model_value,
            targets_base_model: targets_base,
            unsupported_aspect: unsupported,
        });
    }

    Ok(Some(OverridesModel {
        entry_path: entry_path.to_string(),
        item_id: item_id.clone(),
        base_json: root,
        parent_is_builtin_entity: builtin,
        overrides: parsed,
        self_model_id: format!("minecraft:item/{item_id}"),
    }))
}

pub fn is_collapsible_wrapper(base_json: &Value) -> bool {
    let Some(obj) = base_json.as_object() else {
        return false;
    };
    if obj.contains_key("elements") || obj.contains_key("display") || obj.contains_key("gui_light") {
        return false;
    }
    let Some(textures) = obj.get("textures").and_then(|v| v.as_object()) else {
        return false;
    };
    let meaningful: Vec<(&String, &Value)> = textures
        .iter()
        .filter(|(k, _)| k.as_str() == "layer0" || k.as_str() == "particle")
        .collect();
    meaningful.len() == 1
        && meaningful[0].0 == "layer0"
        && textures.get("layer0").and_then(|v| v.as_str()).is_some()
}

pub fn collapse_to_model_id(base_json: &Value) -> String {
    let layer0 = base_json["textures"]["layer0"].as_str().unwrap_or("");
    normalize(layer0)
}

pub fn normalize(id: &str) -> String {
    if id.contains(':') {
        id.to_string()
    } else {
        format!("minecraft:{id}")
    }
}

pub fn model_ref(value: &str) -> String {
    normalize(value)
}
