use crate::migrators::legacy_downgrader::resolve_numeric_cit_item_ids;

#[derive(Debug, Clone)]
pub struct CitRule {
    pub source_entry: String,
    pub properties_dir: String,
    pub r#type: String,
    pub items: Vec<String>,
    pub stack_size: Option<(i32, i32)>,
    pub damage: Option<(f64, f64)>,
    pub enchantments: Option<Vec<String>>,
    pub enchantment_levels: Option<(i32, i32)>,
    pub texture: Option<String>,
    pub model: Option<String>,
    pub weight: i32,
    pub unsupported_aspects: Vec<String>,
}

pub fn parse(source_entry: &str, text: &str) -> CitRule {
    let dir = match source_entry.rfind('/') {
        Some(idx) => source_entry[..=idx].to_string(),
        None => String::new(),
    };

    let mut unsupported = Vec::new();
    let mut items = Vec::new();
    let mut stack_size = None;
    let mut damage = None;
    let mut enchantments = None;
    let mut levels = None;
    let mut texture = None;
    let mut model = None;
    let mut kind = "item".to_string();
    let mut weight = 0i32;

    for raw_line in text.split('\n') {
        let line = raw_line.trim().trim_end_matches('\r');
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let Some(eq) = line.find('=') else {
            continue;
        };
        if eq == 0 {
            continue;
        }
        let key = line[..eq].trim().to_ascii_lowercase();
        let value = line[eq + 1..].trim();
        if value.is_empty() {
            continue;
        }

        match key.as_str() {
            "type" => {
                kind = value.to_ascii_lowercase();
                if !matches!(
                    kind.as_str(),
                    "item" | "enchantment" | "armor" | "elytra"
                ) {
                    unsupported.push(format!("未知 CIT type={value}"));
                }
            }
            "items" | "matchitems" => {
                if let Some(resolved) = resolve_numeric_cit_item_ids(value) {
                    items.extend(split_ids(&resolved));
                } else {
                    unsupported.push(format!("遗留数字 CIT items={value} 包含未收录物品 ID"));
                }
            }
            "stacksize" => {
                stack_size = parse_range(value);
                if stack_size.is_none() {
                    unsupported.push(format!("stackSize 语法无法解析: {value}"));
                }
            }
            "damage" => {
                if value.contains('%') {
                    unsupported.push("damage 百分比语法需要物品最大耐久表，暂不支持".to_string());
                } else if let Some((min, max)) = parse_range(value) {
                    damage = Some((min as f64, max as f64));
                } else {
                    unsupported.push(format!("damage 语法无法解析: {value}"));
                }
            }
            "damagemask" => {
                unsupported.push("damageMask 无原生等价（知识库 §4.2）".to_string());
            }
            "enchantments" => {
                enchantments = Some(split_ids(value).into_iter().map(normalize_id).collect());
            }
            "enchantmentlevels" => {
                levels = parse_range(value);
            }
            "enchantmentids" => {
                unsupported.push("遗留 enchantmentIDs 语法（1.8 时代）不转换；请改用 enchantments".to_string());
            }
            "hand" => {
                let hand = value.to_ascii_lowercase();
                if !matches!(hand.as_str(), "any" | "main" | "off") {
                    unsupported.push(format!("hand 语法无法解析: {value}"));
                } else if hand != "any" {
                    unsupported.push(format!("hand={hand} 无原生等价（知识库 §4.2）"));
                }
            }
            "weight" => {
                if let Ok(w) = value.parse::<i32>() {
                    weight = w;
                }
            }
            "texture" => {
                texture = Some(value.to_string());
            }
            "model" => {
                model = Some(value.to_string());
            }
            _ => {
                if key.starts_with("nbt.") || key.starts_with("components.") {
                    unsupported.push(format!("NBT/组件深度匹配（{key}）无通用原生等价"));
                } else if key.starts_with("texture.") || key.starts_with("model.") {
                    unsupported.push(format!("多状态分纹理/分模型（{key}）暂不支持"));
                }
            }
        }
    }

    if kind != "item" {
        unsupported.push(format!("type={kind} 仅支持 item（armor/elytra/enchantment 无原生等价）"));
    }

    CitRule {
        source_entry: source_entry.to_string(),
        properties_dir: dir,
        r#type: kind,
        items,
        stack_size,
        damage,
        enchantments,
        enchantment_levels: levels,
        texture,
        model,
        weight,
        unsupported_aspects: unsupported,
    }
}

pub fn infer_item_id(source_entry: &str) -> String {
    let stem = match source_entry.rfind('.') {
        Some(idx) => &source_entry[..idx],
        None => source_entry,
    };
    let name = match stem.rfind('/') {
        Some(idx) => &stem[idx + 1..],
        None => stem,
    };
    normalize_id(name)
}

pub fn normalize_id(id: impl AsRef<str>) -> String {
    let s = id.as_ref();
    if s.contains(':') {
        s.to_string()
    } else {
        format!("minecraft:{s}")
    }
}

fn split_ids(value: &str) -> Vec<String> {
    value
        .split_whitespace()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

fn parse_range(value: &str) -> Option<(i32, i32)> {
    match value.find('-') {
        None => {
            let n = value.trim().parse::<i32>().ok()?;
            Some((n, n))
        }
        Some(dash) => {
            let left = value[..dash].trim();
            let right = value[dash + 1..].trim();
            let min = if left.is_empty() {
                0
            } else {
                left.parse::<i32>().ok()?
            };
            let max = if right.is_empty() {
                i32::MAX
            } else {
                right.parse::<i32>().ok()?
            };
            Some((min, max))
        }
    }
}
