use std::collections::{BTreeMap, HashMap};
use serde_json::{Map, Value, json};

use super::item_model_ir::{DispatchEntry, ItemRule, ModelNode, RuleCondition};

pub const DEFAULT_MAX_STACK_SIZE: i32 = 64;

pub fn write_item_definition(root: &ModelNode) -> Vec<u8> {
    let mut out = String::from("{\n  \"model\": ");
    write_node_indented(&mut out, root, 1);
    out.push_str("\n}");
    out.into_bytes()
}

fn push_indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn format_decimal_0_0_hash(v: f64) -> String {
    let rounded = (v * 10000.0).round() / 10000.0;
    let s = format!("{rounded:.4}");
    let trimmed = s.trim_end_matches('0');
    if trimmed.ends_with('.') {
        format!("{trimmed}0")
    } else {
        trimmed.to_string()
    }
}

fn write_json_str(out: &mut String, s: &str) {
    out.push_str(&serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string()));
}

fn write_node_indented(out: &mut String, node: &ModelNode, depth: usize) {
    match node {
        ModelNode::ModelRef { model_id } => {
            out.push_str("{\n");
            push_indent(out, depth + 1);
            out.push_str("\"type\": \"minecraft:model\",\n");
            push_indent(out, depth + 1);
            out.push_str("\"model\": ");
            write_json_str(out, model_id);
            out.push('\n');
            push_indent(out, depth);
            out.push('}');
        }
        ModelNode::Special { special_type, base } => {
            out.push_str("{\n");
            push_indent(out, depth + 1);
            out.push_str("\"type\": \"minecraft:special\",\n");
            push_indent(out, depth + 1);
            out.push_str("\"base\": ");
            write_json_str(out, base);
            out.push_str(",\n");
            push_indent(out, depth + 1);
            out.push_str("\"model\": {\n");
            push_indent(out, depth + 2);
            out.push_str("\"type\": ");
            write_json_str(out, special_type);
            out.push('\n');
            push_indent(out, depth + 1);
            out.push_str("}\n");
            push_indent(out, depth);
            out.push('}');
        }
        ModelNode::HasComponent {
            component,
            ignore_default,
            on_true,
            on_false,
        } => {
            out.push_str("{\n");
            push_indent(out, depth + 1);
            out.push_str("\"type\": \"minecraft:condition\",\n");
            push_indent(out, depth + 1);
            out.push_str("\"property\": \"minecraft:has_component\",\n");
            push_indent(out, depth + 1);
            out.push_str("\"component\": ");
            write_json_str(out, component);
            if *ignore_default {
                out.push_str(",\n");
                push_indent(out, depth + 1);
                out.push_str("\"ignore_default\": true");
            }
            out.push_str(",\n");
            push_indent(out, depth + 1);
            out.push_str("\"on_true\": ");
            write_node_indented(out, on_true, depth + 1);
            out.push_str(",\n");
            push_indent(out, depth + 1);
            out.push_str("\"on_false\": ");
            write_node_indented(out, on_false, depth + 1);
            out.push('\n');
            push_indent(out, depth);
            out.push('}');
        }
        ModelNode::ComponentPredicate {
            predicate,
            value_json,
            on_true,
            on_false,
            ..
        } => {
            out.push_str("{\n");
            push_indent(out, depth + 1);
            out.push_str("\"type\": \"minecraft:condition\",\n");
            push_indent(out, depth + 1);
            out.push_str("\"property\": \"minecraft:component\",\n");
            push_indent(out, depth + 1);
            out.push_str("\"predicate\": ");
            write_json_str(out, predicate);
            out.push_str(",\n");
            push_indent(out, depth + 1);
            out.push_str("\"value\": ");
            out.push_str(&serde_json::to_string(value_json).unwrap_or_else(|_| "[]".to_string()));
            out.push_str(",\n");
            push_indent(out, depth + 1);
            out.push_str("\"on_true\": ");
            write_node_indented(out, on_true, depth + 1);
            out.push_str(",\n");
            push_indent(out, depth + 1);
            out.push_str("\"on_false\": ");
            write_node_indented(out, on_false, depth + 1);
            out.push('\n');
            push_indent(out, depth);
            out.push('}');
        }
        ModelNode::PropertyCondition {
            property,
            on_true,
            on_false,
            ..
        } => {
            out.push_str("{\n");
            push_indent(out, depth + 1);
            out.push_str("\"type\": \"minecraft:condition\",\n");
            push_indent(out, depth + 1);
            out.push_str("\"property\": ");
            write_json_str(out, property);
            out.push_str(",\n");
            push_indent(out, depth + 1);
            out.push_str("\"on_true\": ");
            write_node_indented(out, on_true, depth + 1);
            out.push_str(",\n");
            push_indent(out, depth + 1);
            out.push_str("\"on_false\": ");
            write_node_indented(out, on_false, depth + 1);
            out.push('\n');
            push_indent(out, depth);
            out.push('}');
        }
        ModelNode::Select {
            property,
            when,
            case,
            fallback,
            ..
        } => {
            out.push_str("{\n");
            push_indent(out, depth + 1);
            out.push_str("\"type\": \"minecraft:select\",\n");
            push_indent(out, depth + 1);
            out.push_str("\"property\": ");
            write_json_str(out, property);
            out.push_str(",\n");
            push_indent(out, depth + 1);
            out.push_str("\"cases\": [\n");
            push_indent(out, depth + 2);
            out.push_str("{\n");
            push_indent(out, depth + 3);
            out.push_str("\"when\": ");
            write_json_str(out, when);
            out.push_str(",\n");
            push_indent(out, depth + 3);
            out.push_str("\"model\": ");
            write_node_indented(out, case, depth + 3);
            out.push('\n');
            push_indent(out, depth + 2);
            out.push_str("}\n");
            push_indent(out, depth + 1);
            out.push_str("],\n");
            push_indent(out, depth + 1);
            out.push_str("\"fallback\": ");
            write_node_indented(out, fallback, depth + 1);
            out.push('\n');
            push_indent(out, depth);
            out.push('}');
        }
        ModelNode::RangeDispatch {
            property,
            normalize,
            entries,
            fallback,
            double_extras,
            string_extras,
        } => {
            out.push_str("{\n");
            push_indent(out, depth + 1);
            out.push_str("\"type\": \"minecraft:range_dispatch\",\n");
            push_indent(out, depth + 1);
            out.push_str("\"property\": ");
            write_json_str(out, property);
            if let Some(n) = normalize {
                out.push_str(",\n");
                push_indent(out, depth + 1);
                out.push_str(if *n { "\"normalize\": true" } else { "\"normalize\": false" });
            }
            for (k, v) in string_extras {
                out.push_str(",\n");
                push_indent(out, depth + 1);
                write_json_str(out, k);
                out.push_str(": ");
                write_json_str(out, v);
            }
            for (k, v) in double_extras {
                out.push_str(",\n");
                push_indent(out, depth + 1);
                write_json_str(out, k);
                out.push_str(": ");
                out.push_str(&format_decimal_0_0_hash(*v));
            }
            out.push_str(",\n");
            push_indent(out, depth + 1);
            out.push_str("\"entries\": [\n");
            for (idx, e) in entries.iter().enumerate() {
                push_indent(out, depth + 2);
                out.push_str("{\n");
                push_indent(out, depth + 3);
                out.push_str("\"threshold\": ");
                if e.decimal_style {
                    out.push_str(&format_decimal_0_0_hash(e.threshold));
                } else if (e.threshold - e.threshold.floor()).abs() < f64::EPSILON {
                    out.push_str(&(e.threshold as i64).to_string());
                } else {
                    out.push_str(&e.threshold.to_string());
                }
                out.push_str(",\n");
                push_indent(out, depth + 3);
                out.push_str("\"model\": ");
                write_node_indented(out, &e.model, depth + 3);
                out.push('\n');
                push_indent(out, depth + 2);
                out.push('}');
                if idx + 1 < entries.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            push_indent(out, depth + 1);
            out.push(']');
            if let Some(fb) = fallback {
                out.push_str(",\n");
                push_indent(out, depth + 1);
                out.push_str("\"fallback\": ");
                write_node_indented(out, fb, depth + 1);
            }
            out.push('\n');
            push_indent(out, depth);
            out.push('}');
        }
    }
}

pub fn build_general(
    sorted_rules: &[ItemRule],
    fallback_model_id: &str,
    max_stack: i32,
) -> ModelNode {
    let fallback = ModelNode::ModelRef {
        model_id: fallback_model_id.to_string(),
    };
    let mut assumed = HashMap::new();
    build(sorted_rules, &mut assumed, &fallback, max_stack)
}

fn build(
    rules: &[ItemRule],
    assumed: &mut HashMap<String, bool>,
    fallback: &ModelNode,
    max_stack: i32,
) -> ModelNode {
    if rules.is_empty() {
        return fallback.clone();
    }
    let head = &rules[0];
    let head_num_props = numeric_property_signature(head);
    if !head_num_props.is_empty() {
        let mut tail_index = 1usize;
        while tail_index < rules.len() {
            let sig = numeric_property_signature(&rules[tail_index]);
            if sig.is_empty() || sig != head_num_props {
                break;
            }
            tail_index += 1;
        }
        let rest = build(&rules[tail_index..], assumed, fallback, max_stack);
        return build_numeric_chain(&head_num_props, &rules[..tail_index], rest, max_stack);
    }

    let bools: Vec<&RuleCondition> = head.conditions.iter().filter(|c| c.is_boolean()).collect();
    let numerics: Vec<&RuleCondition> = head.conditions.iter().filter(|c| !c.is_boolean()).collect();

    let mut effective_bools = Vec::new();
    for c in &bools {
        let key = c.bool_key();
        if let Some(&v) = assumed.get(&key) {
            if !v {
                return build(&rules[1..], assumed, fallback, max_stack);
            }
            continue;
        }
        effective_bools.push(*c);
    }
    if effective_bools.is_empty() && numerics.is_empty() {
        return ModelNode::ModelRef {
            model_id: head.model_id.clone(),
        };
    }

    let lower = build(&rules[1..], assumed, fallback, max_stack);

    let inner = if !numerics.is_empty() {
        let mut assumed_true = assumed.clone();
        for c in &effective_bools {
            assumed_true.insert(c.bool_key(), true);
        }
        let inner_fallback = build(&rules[1..], &mut assumed_true, fallback, max_stack);
        let mut props = Vec::new();
        for c in &numerics {
            let p = numeric_property_of(c).to_string();
            if !props.contains(&p) {
                props.push(p);
            }
        }
        build_numeric_chain(&props, &[head.clone()], inner_fallback, max_stack)
    } else {
        ModelNode::ModelRef {
            model_id: head.model_id.clone(),
        }
    };

    let mut node = inner;
    for c in effective_bools.into_iter().rev() {
        let key = c.bool_key();
        let on_false = simplify_false(lower.clone(), &key);
        node = make_boolean_node(c, node, on_false);
    }
    node
}

fn simplify_false(mut node: ModelNode, key: &str) -> ModelNode {
    loop {
        match node {
            ModelNode::HasComponent {
                ref component,
                on_false,
                ..
            } if format!("has_component:{component}") == key => {
                node = *on_false;
            }
            ModelNode::PropertyCondition {
                ref bool_key,
                on_false,
                ..
            } if bool_key == key => {
                node = *on_false;
            }
            ModelNode::ComponentPredicate {
                ref bool_key,
                on_false,
                ..
            } if bool_key == key => {
                node = *on_false;
            }
            ModelNode::Select {
                ref bool_key,
                fallback,
                ..
            } if bool_key == key => {
                node = *fallback;
            }
            other => return other,
        }
    }
}

fn make_boolean_node(condition: &RuleCondition, on_true: ModelNode, on_false: ModelNode) -> ModelNode {
    match condition {
        RuleCondition::Enchanted => ModelNode::HasComponent {
            component: "minecraft:enchantments".to_string(),
            ignore_default: true,
            on_true: Box::new(on_true),
            on_false: Box::new(on_false),
        },
        RuleCondition::Enchantment {
            enchantments,
            levels,
        } => ModelNode::ComponentPredicate {
            predicate: "minecraft:enchantments".to_string(),
            value_json: build_enchantment_predicate(enchantments, *levels),
            bool_key: condition.bool_key(),
            on_true: Box::new(on_true),
            on_false: Box::new(on_false),
        },
        RuleCondition::UsingItem => ModelNode::PropertyCondition {
            property: "minecraft:using_item".to_string(),
            bool_key: condition.bool_key(),
            on_true: Box::new(on_true),
            on_false: Box::new(on_false),
        },
        RuleCondition::MainHand { left } => ModelNode::Select {
            property: "minecraft:main_hand".to_string(),
            when: if *left { "left" } else { "right" }.to_string(),
            case: Box::new(on_true),
            fallback: Box::new(on_false),
            bool_key: condition.bool_key(),
        },
        _ => unreachable!("non-boolean condition passed to make_boolean_node"),
    }
}

fn build_enchantment_predicate(enchantments: &[String], levels: Option<(i32, i32)>) -> Value {
    let mut obj = Map::new();
    obj.insert(
        "enchantments".to_string(),
        Value::Array(enchantments.iter().map(|s| Value::String(s.clone())).collect()),
    );
    if let Some((min, max)) = levels {
        if min == max {
            obj.insert("levels".to_string(), json!(min));
        } else {
            let mut lv = Map::new();
            lv.insert("min".to_string(), json!(min));
            lv.insert("max".to_string(), json!(max));
            obj.insert("levels".to_string(), Value::Object(lv));
        }
    }
    Value::Array(vec![Value::Object(obj)])
}

fn numeric_property_of(c: &RuleCondition) -> &'static str {
    match c {
        RuleCondition::Count { .. } => "minecraft:count",
        RuleCondition::Damage { .. } => "minecraft:damage",
        RuleCondition::Cooldown { .. } => "minecraft:cooldown",
        RuleCondition::Time { .. } => "minecraft:time",
        RuleCondition::CustomModelData { .. } => "minecraft:custom_model_data",
        RuleCondition::CompassAngle { .. } => "minecraft:compass",
        _ => panic!("unexpected non-numeric condition"),
    }
}

fn numeric_property_signature(rule: &ItemRule) -> Vec<String> {
    let mut props = Vec::new();
    for c in &rule.conditions {
        if c.is_boolean() {
            return Vec::new();
        }
        let p = numeric_property_of(c).to_string();
        if !props.contains(&p) {
            props.push(p);
        }
    }
    props
}

struct ThresholdValue<'a> {
    threshold: f64,
    decimal_style: bool,
    rule_idx: usize,
    rule: &'a ItemRule,
    cover_end: f64,
}

fn build_numeric_chain(
    properties: &[String],
    run_rules: &[ItemRule],
    innermost_fallback: ModelNode,
    max_stack: i32,
) -> ModelNode {
    let mut node = innermost_fallback;
    for prop in properties.iter().rev() {
        let mut values = Vec::new();
        for (rule_idx, rule) in run_rules.iter().enumerate() {
            for c in &rule.conditions {
                if c.is_boolean() || numeric_property_of(c) != prop {
                    continue;
                }
                match c {
                    RuleCondition::Count { min, max, .. } => {
                        if *max == i32::MAX {
                            values.push(ThresholdValue {
                                threshold: *min as f64,
                                decimal_style: false,
                                rule_idx,
                                rule,
                                cover_end: f64::INFINITY,
                            });
                        } else {
                            values.push(ThresholdValue {
                                threshold: *min as f64,
                                decimal_style: false,
                                rule_idx,
                                rule,
                                cover_end: *max as f64,
                            });
                            if *max > *min {
                                values.push(ThresholdValue {
                                    threshold: *max as f64,
                                    decimal_style: false,
                                    rule_idx,
                                    rule,
                                    cover_end: *max as f64,
                                });
                            }
                        }
                    }
                    RuleCondition::Damage { min, .. } => {
                        values.push(ThresholdValue {
                            threshold: *min,
                            decimal_style: true,
                            rule_idx,
                            rule,
                            cover_end: f64::INFINITY,
                        });
                    }
                    RuleCondition::Cooldown { value } | RuleCondition::Time { value } => {
                        values.push(ThresholdValue {
                            threshold: *value,
                            decimal_style: true,
                            rule_idx,
                            rule,
                            cover_end: f64::INFINITY,
                        });
                    }
                    RuleCondition::CustomModelData { value } => {
                        values.push(ThresholdValue {
                            threshold: *value as f64,
                            decimal_style: false,
                            rule_idx,
                            rule,
                            cover_end: f64::INFINITY,
                        });
                    }
                    RuleCondition::CompassAngle { angle } => {
                        values.push(ThresholdValue {
                            threshold: snap_compass_threshold(*angle),
                            decimal_style: true,
                            rule_idx,
                            rule,
                            cover_end: f64::INFINITY,
                        });
                    }
                    _ => {}
                }
            }
        }

        values.sort_by(|a, b| {
            a.threshold
                .total_cmp(&b.threshold)
                .then_with(|| a.rule_idx.cmp(&b.rule_idx))
        });

        let mut entries = Vec::new();
        for i in 0..values.len() {
            let v = &values[i];
            entries.push(DispatchEntry {
                threshold: v.threshold,
                decimal_style: v.decimal_style,
                model: ModelNode::ModelRef {
                    model_id: v.rule.model_id.clone(),
                },
            });
            if prop == "minecraft:count" && v.cover_end.is_finite() {
                let next_threshold = if i + 1 < values.len() {
                    values[i + 1].threshold
                } else {
                    f64::INFINITY
                };
                let cut_at = v.cover_end.floor() + 1.0;
                if next_threshold > cut_at && cut_at <= max_stack as f64 {
                    entries.push(DispatchEntry {
                        threshold: cut_at,
                        decimal_style: false,
                        model: node.clone(),
                    });
                }
            }
        }

        let normalize = match prop.as_str() {
            "minecraft:count" => run_rules[0].conditions.iter().find_map(|c| match c {
                RuleCondition::Count { normalized, .. } => Some(*normalized),
                _ => None,
            }),
            "minecraft:damage" => run_rules[0].conditions.iter().find_map(|c| match c {
                RuleCondition::Damage { normalized, .. } => Some(*normalized),
                _ => None,
            }),
            _ => None,
        };

        let mut double_extras = BTreeMap::new();
        let mut string_extras = BTreeMap::new();
        if prop == "minecraft:damage" {
            double_extras.insert("scale".to_string(), 1.0);
        }
        if prop == "minecraft:time" {
            string_extras.insert("source".to_string(), "daytime".to_string());
        }
        if prop == "minecraft:compass" {
            string_extras.insert("target".to_string(), "spawn".to_string());
            double_extras.insert("scale".to_string(), 32.0);
        }

        node = ModelNode::RangeDispatch {
            property: prop.clone(),
            normalize,
            entries,
            fallback: Some(Box::new(node)),
            double_extras,
            string_extras,
        };
    }
    node
}

pub fn snap_compass_threshold(angle: f64) -> f64 {
    (angle * 64.0).round() / 2.0
}
