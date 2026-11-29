use std::collections::BTreeMap;

/// 统一中间表示：OptiFine CIT 与原版 overrides 两个来源都解析成这一套规则，
/// 再统一生成 items/*.json。
#[derive(Debug, Clone)]
pub struct ItemRule {
    pub source: String,
    pub weight: i32,
    pub conditions: Vec<RuleCondition>,
    pub model_id: String,
    pub targets_base_model: bool,
}

#[derive(Debug, Clone)]
pub enum RuleCondition {
    Enchanted,
    Enchantment {
        enchantments: Vec<String>,
        levels: Option<(i32, i32)>,
    },
    UsingItem,
    MainHand {
        left: bool,
    },
    Count {
        min: i32,
        max: i32,
        normalized: bool,
    },
    Damage {
        min: f64,
        max: f64,
        normalized: bool,
    },
    Cooldown {
        value: f64,
    },
    Time {
        value: f64,
    },
    CustomModelData {
        value: i64,
    },
    CompassAngle {
        angle: f64,
    },
}

impl RuleCondition {
    /// 布尔条件的稳定标识，用于条件树化简（同属性嵌套时剪枝）；数值条件返回空串。
    pub fn bool_key(&self) -> String {
        match self {
            RuleCondition::Enchanted => "has_component:minecraft:enchantments".to_string(),
            RuleCondition::Enchantment {
                enchantments,
                levels,
            } => {
                let lvl = match levels {
                    Some((min, max)) => format!("{min}-{max}"),
                    None => "any".to_string(),
                };
                format!(
                    "component:minecraft:enchantments[{}]:{}",
                    enchantments.join(","),
                    lvl
                )
            }
            RuleCondition::UsingItem => "using_item".to_string(),
            RuleCondition::MainHand { left } => {
                format!("main_hand:{}", if *left { "left" } else { "right" })
            }
            _ => String::new(),
        }
    }

    pub fn is_boolean(&self) -> bool {
        matches!(
            self,
            RuleCondition::Enchanted
                | RuleCondition::Enchantment { .. }
                | RuleCondition::UsingItem
                | RuleCondition::MainHand { .. }
        )
    }
}

#[derive(Debug, Clone)]
pub struct DispatchEntry {
    pub threshold: f64,
    pub decimal_style: bool,
    pub model: ModelNode,
}

#[derive(Debug, Clone)]
pub enum ModelNode {
    ModelRef {
        model_id: String,
    },
    Special {
        special_type: String,
        base: String,
    },
    HasComponent {
        component: String,
        ignore_default: bool,
        on_true: Box<ModelNode>,
        on_false: Box<ModelNode>,
    },
    ComponentPredicate {
        predicate: String,
        value_json: serde_json::Value,
        bool_key: String,
        on_true: Box<ModelNode>,
        on_false: Box<ModelNode>,
    },
    PropertyCondition {
        property: String,
        bool_key: String,
        on_true: Box<ModelNode>,
        on_false: Box<ModelNode>,
    },
    Select {
        property: String,
        when: String,
        case: Box<ModelNode>,
        fallback: Box<ModelNode>,
        bool_key: String,
    },
    RangeDispatch {
        property: String,
        normalize: Option<bool>,
        entries: Vec<DispatchEntry>,
        fallback: Option<Box<ModelNode>>,
        double_extras: BTreeMap<String, f64>,
        string_extras: BTreeMap<String, String>,
    },
}

impl ModelNode {
    pub fn bool_key(&self) -> Option<&str> {
        match self {
            ModelNode::HasComponent { component, .. } => Some(component.as_str()),
            ModelNode::ComponentPredicate { bool_key, .. } => Some(bool_key.as_str()),
            ModelNode::PropertyCondition { bool_key, .. } => Some(bool_key.as_str()),
            ModelNode::Select { bool_key, .. } => Some(bool_key.as_str()),
            _ => None,
        }
    }

    pub fn full_has_component_bool_key(&self) -> Option<String> {
        match self {
            ModelNode::HasComponent { component, .. } => Some(format!("has_component:{component}")),
            ModelNode::ComponentPredicate { bool_key, .. } => Some(bool_key.clone()),
            ModelNode::PropertyCondition { bool_key, .. } => Some(bool_key.clone()),
            ModelNode::Select { bool_key, .. } => Some(bool_key.clone()),
            _ => None,
        }
    }
}
