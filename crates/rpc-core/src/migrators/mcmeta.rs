use serde_json::{Map, Value, json};

use crate::target_profile::TargetProfile;

#[derive(Debug, Clone)]
pub struct PackMcmetaData {
    pub description: Option<Value>,
    pub source_pack_format: Option<i32>,
    pub present: bool,
}

pub fn parse(json_text: Option<&str>, _target: &TargetProfile) -> PackMcmetaData {
    let Some(raw) = json_text else {
        return PackMcmetaData {
            description: None,
            source_pack_format: None,
            present: false,
        };
    };

    let Ok(node) = serde_json::from_str::<Value>(raw) else {
        return PackMcmetaData {
            description: None,
            source_pack_format: None,
            present: false,
        };
    };

    let pack = node.get("pack");
    let description = pack.and_then(|p| p.get("description")).cloned();
    let mut format = None;
    if let Some(p) = pack {
        if let Some(v) = p.get("pack_format").and_then(|v| v.as_i64()) {
            format = Some(v as i32);
        } else if let Some(arr) = p.get("min_format").and_then(|v| v.as_array())
            && let Some(first) = arr.first().and_then(|v| v.as_i64())
        {
            format = Some(first as i32);
        } else if let Some(v) = p.get("min_format").and_then(|v| v.as_i64()) {
            format = Some(v as i32);
        }
    }

    PackMcmetaData {
        description,
        source_pack_format: format,
        present: true,
    }
}

pub fn generate(data: &PackMcmetaData, profile: &TargetProfile) -> Vec<u8> {
    let description = data.description.clone().unwrap_or_else(|| {
        Value::String(format!(
            "Converted to Minecraft {} by ResourcePack-Conversion",
            profile.id
        ))
    });

    let mut pack = Map::new();
    pack.insert("description".to_string(), description);
    if profile.use_min_max_format() {
        pack.insert(
            "min_format".to_string(),
            json!([profile.min_format[0], profile.min_format[1]]),
        );
        pack.insert("max_format".to_string(), json!(profile.max_format()));
    } else {
        pack.insert("pack_format".to_string(), json!(profile.pack_format));
    }

    let mut root = Map::new();
    root.insert("pack".to_string(), Value::Object(pack));
    serde_json::to_vec(&Value::Object(root)).unwrap_or_default()
}
