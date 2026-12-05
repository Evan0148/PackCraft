mod common;

use tempfile::tempdir;

use rpc_core::io::{OutputEntry, PackSource, ZipPackSource};
use rpc_core::ir::{ItemRule, RuleCondition, item_model_gen};
use rpc_core::migrators::{font, item_model, mcmeta, shader};
use rpc_core::parsers::cit_parser;
use rpc_core::target_profile::{DEFAULT_TARGET_ID, TargetProfiles};
use rpc_core::{CancellationToken, ConversionEngine, ConvertOptions};

#[test]
fn pitfall1_damage_condition_raw_requires_normalize_false() {
    let rules = vec![ItemRule {
        source: "test".to_string(),
        weight: 0,
        conditions: vec![RuleCondition::Damage {
            min: 26.0,
            max: 33.0,
            normalized: false,
        }],
        model_id: "minecraft:item/variant".to_string(),
        targets_base_model: false,
    }];
    let def = item_model_gen::build_general(&rules, "minecraft:item/golden_sword", 64);
    let json = common::parse_json(&item_model_gen::write_item_definition(&def));
    let dispatch = &json["model"];
    assert_eq!(dispatch["type"].as_str(), Some("minecraft:range_dispatch"));
    assert_eq!(dispatch["normalize"].as_bool(), Some(false));
    assert_eq!(dispatch["entries"][0]["threshold"].as_f64(), Some(26.0));
}

#[test]
fn pitfall1_count_condition_raw_requires_normalize_false() {
    let rules = vec![ItemRule {
        source: "t".to_string(),
        weight: 0,
        conditions: vec![RuleCondition::Count {
            min: 2,
            max: 64,
            normalized: false,
        }],
        model_id: "minecraft:item/v".to_string(),
        targets_base_model: false,
    }];
    let def = item_model_gen::build_general(&rules, "minecraft:item/diamond", 64);
    let json = common::parse_json(&item_model_gen::write_item_definition(&def));
    assert_eq!(json["model"]["normalize"].as_bool(), Some(false));
}

#[test]
fn pitfall2_damage_range_outputs_lower_bounds_ascending() {
    let rules = vec![
        ItemRule {
            source: "t".to_string(),
            weight: 0,
            conditions: vec![RuleCondition::Damage {
                min: 26.0,
                max: 33.0,
                normalized: false,
            }],
            model_id: "minecraft:item/bad".to_string(),
            targets_base_model: false,
        },
        ItemRule {
            source: "t2".to_string(),
            weight: -1,
            conditions: vec![RuleCondition::Damage {
                min: 10.0,
                max: 20.0,
                normalized: false,
            }],
            model_id: "minecraft:item/mid".to_string(),
            targets_base_model: false,
        },
    ];
    let def = item_model_gen::build_general(&rules, "minecraft:item/x", 64);
    let json = common::parse_json(&item_model_gen::write_item_definition(&def));
    let thresholds: Vec<f64> = json["model"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["threshold"].as_f64().unwrap())
        .collect();
    assert_eq!(thresholds, vec![10.0, 26.0]);
}

#[test]
fn pitfall2_count_range_expands_with_upper_fallback() {
    let rules = vec![ItemRule {
        source: "t".to_string(),
        weight: 0,
        conditions: vec![RuleCondition::Count {
            min: 2,
            max: 8,
            normalized: false,
        }],
        model_id: "minecraft:item/n".to_string(),
        targets_base_model: false,
    }];
    let def = item_model_gen::build_general(&rules, "minecraft:item/x", 64);
    let json = common::parse_json(&item_model_gen::write_item_definition(&def));
    let entries = json["model"]["entries"].as_array().unwrap();
    let thresholds: Vec<f64> = entries
        .iter()
        .map(|e| e["threshold"].as_f64().unwrap())
        .collect();
    let models: Vec<&str> = entries
        .iter()
        .map(|e| e["model"]["model"].as_str().unwrap())
        .collect();
    assert_eq!(thresholds, vec![2.0, 8.0, 9.0]);
    assert_eq!(
        models,
        vec!["minecraft:item/n", "minecraft:item/n", "minecraft:item/x"]
    );
}

#[test]
fn pitfall3_main_hand_uses_select() {
    let rules = vec![ItemRule {
        source: "t".to_string(),
        weight: 0,
        conditions: vec![RuleCondition::MainHand { left: true }],
        model_id: "minecraft:item/left".to_string(),
        targets_base_model: false,
    }];
    let def = item_model_gen::build_general(&rules, "minecraft:item/x", 64);
    let json = common::parse_json(&item_model_gen::write_item_definition(&def));
    let model = &json["model"];
    assert_eq!(model["type"].as_str(), Some("minecraft:select"));
    assert_eq!(model["cases"][0]["when"].as_str(), Some("left"));
    assert_eq!(
        model["cases"][0]["model"]["model"].as_str(),
        Some("minecraft:item/left")
    );
    assert_eq!(model["fallback"]["model"].as_str(), Some("minecraft:item/x"));
}

#[test]
fn pitfall3_count_rules_use_range_dispatch_ascending() {
    let rules = vec![
        ItemRule {
            source: "t".to_string(),
            weight: 0,
            conditions: vec![RuleCondition::Count {
                min: 5,
                max: 5,
                normalized: false,
            }],
            model_id: "minecraft:item/five".to_string(),
            targets_base_model: false,
        },
        ItemRule {
            source: "t".to_string(),
            weight: 0,
            conditions: vec![RuleCondition::Count {
                min: 2,
                max: 2,
                normalized: false,
            }],
            model_id: "minecraft:item/two".to_string(),
            targets_base_model: false,
        },
    ];
    let def = item_model_gen::build_general(&rules, "minecraft:item/x", 64);
    let json = common::parse_json(&item_model_gen::write_item_definition(&def));
    assert_eq!(
        json["model"]["type"].as_str(),
        Some("minecraft:range_dispatch")
    );
    let thresholds: Vec<f64> = json["model"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["threshold"].as_f64().unwrap())
        .collect();
    assert_eq!(thresholds, vec![2.0, 3.0, 5.0, 6.0]);
}

#[test]
fn pitfall4_enchantment_levels_uses_has_component() {
    let rules = vec![ItemRule {
        source: "t".to_string(),
        weight: 0,
        conditions: vec![RuleCondition::Enchanted],
        model_id: "minecraft:item/ench".to_string(),
        targets_base_model: false,
    }];
    let def = item_model_gen::build_general(&rules, "minecraft:item/x", 64);
    let json = common::parse_json(&item_model_gen::write_item_definition(&def));
    let model = &json["model"];
    assert_eq!(model["type"].as_str(), Some("minecraft:condition"));
    assert_eq!(
        model["property"].as_str(),
        Some("minecraft:has_component")
    );
    assert_eq!(
        model["component"].as_str(),
        Some("minecraft:enchantments")
    );
    assert_eq!(model["ignore_default"].as_bool(), Some(true));
}

#[test]
fn bool_outer_numeric_inner_nests_correctly() {
    let rules = vec![
        ItemRule {
            source: "t".to_string(),
            weight: 999,
            conditions: vec![
                RuleCondition::Enchanted,
                RuleCondition::Damage {
                    min: 26.0,
                    max: 33.0,
                    normalized: false,
                },
            ],
            model_id: "minecraft:item/bad".to_string(),
            targets_base_model: false,
        },
        ItemRule {
            source: "t2".to_string(),
            weight: 998,
            conditions: vec![RuleCondition::Enchanted],
            model_id: "minecraft:item/ench".to_string(),
            targets_base_model: false,
        },
    ];
    let def = item_model_gen::build_general(&rules, "minecraft:item/plain", 64);
    let json = common::parse_json(&item_model_gen::write_item_definition(&def));
    let outer = &json["model"];
    assert_eq!(outer["type"].as_str(), Some("minecraft:condition"));
    let inner = &outer["on_true"];
    assert_eq!(inner["type"].as_str(), Some("minecraft:range_dispatch"));
    assert_eq!(inner["normalize"].as_bool(), Some(false));
    assert_eq!(
        outer["on_false"]["model"].as_str(),
        Some("minecraft:item/plain")
    );
    assert_eq!(
        inner["fallback"]["model"].as_str(),
        Some("minecraft:item/ench")
    );
}

#[test]
fn pitfall5_plain_model_without_overrides_no_item_def() {
    let zip_bytes = common::create_zip_bytes(&[
        (
            "assets/minecraft/models/item/diamond.json",
            br#"{"parent":"minecraft:item/generated","textures":{"layer0":"minecraft:item/diamond"}}"#,
        ),
        ("assets/minecraft/textures/item/diamond.png", &[1, 2, 3, 4]),
    ]);
    let source = ZipPackSource::from_bytes(zip_bytes).unwrap();
    let result = item_model::migrate(&source, "azhe", 46, &CancellationToken::new()).unwrap();
    assert!(!result.outputs.iter().any(|o| o.path().contains("/items/")));
}

#[test]
fn pitfall6_cit_model_display_preserved_on_relocation() {
    let model_json = br#"{"display":{"ground":{"scale":[3,3,3],"translation":[0,2,0]}},"parent":"item/generated","textures":{"layer0":"./diamond_1"}}"#;
    let zip_bytes = common::create_zip_bytes(&[
        (
            "assets/minecraft/optifine/cit/item/diamond/diamond_1.properties",
            b"items=diamond\nstackSize=1\nmodel=diamond_1.json\n",
        ),
        (
            "assets/minecraft/optifine/cit/item/diamond/diamond_1.json",
            model_json,
        ),
        (
            "assets/minecraft/optifine/cit/item/diamond/diamond_1.png",
            &[1, 2, 3, 4],
        ),
    ]);
    let source = ZipPackSource::from_bytes(zip_bytes).unwrap();
    let result = item_model::migrate(&source, "azhe", 46, &CancellationToken::new()).unwrap();
    let variant = result
        .outputs
        .iter()
        .find_map(|o| match o {
            OutputEntry::Bytes { path, data } if path.contains("/models/item/azhe/diamond/") => {
                Some(data)
            }
            _ => None,
        })
        .expect("变体模型应为生成字节");
    let json = common::parse_json(variant);
    assert!(json["display"]["ground"].is_object());
    assert_eq!(json["display"]["ground"]["scale"][0].as_f64(), Some(3.0));
    assert_eq!(
        json["parent"].as_str(),
        Some("minecraft:item/generated")
    );
    assert_eq!(
        json["textures"]["layer0"].as_str(),
        Some("minecraft:item/azhe/diamond/1")
    );
}

#[test]
fn pitfall7_mcmeta_utf8_no_bom_section_sign_preserved() {
    let src = r#"{"pack":{"description":"§e§k1 §e抖音 §k1|§4§|","pack_format":34}}"#;
    let profile = TargetProfiles::get(DEFAULT_TARGET_ID).unwrap();
    let bytes = mcmeta::generate(&mcmeta::parse(Some(src), profile), profile);
    assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
    assert!(std::str::from_utf8(&bytes).unwrap().contains('§'));
    let json = common::parse_json(&bytes);
    let pack = &json["pack"];
    assert_eq!(
        pack["description"].as_str(),
        Some("§e§k1 §e抖音 §k1|§4§|")
    );
    assert_eq!(pack["max_format"].as_i64(), Some(69));
    assert_eq!(pack["min_format"][0].as_i64(), Some(69));
    assert_eq!(pack["min_format"][1].as_i64(), Some(0));
}

#[test]
fn pitfall8_missing_mcmeta_still_verified_in_dry_run() {
    let dir = tempdir().unwrap();
    let src_zip = common::write_temp_zip(
        dir.path(),
        "no-mcmeta.zip",
        &[("assets/minecraft/textures/item/diamond.png", &[1, 2, 3, 4])],
    );
    let opts = ConvertOptions {
        input_path: src_zip.to_string_lossy().into_owned(),
        dry_run: true,
        ..Default::default()
    };
    let result = ConversionEngine::convert(&opts, None, &CancellationToken::new()).unwrap();
    assert!(
        result.verification.passed,
        "{}",
        common::dump_verification(&result.verification)
    );
}

#[test]
fn pitfall11_legacy_mcmeta_fields_not_retained() {
    let src = r#"{"pack":{"description":"d","pack_format":15,"supported_formats":[15,32]}}"#;
    let profile = TargetProfiles::get(DEFAULT_TARGET_ID).unwrap();
    let data = mcmeta::parse(Some(src), profile);
    assert_eq!(data.source_pack_format, Some(15));
    let json = common::parse_json(&mcmeta::generate(&data, profile));
    let pack = json["pack"].as_object().unwrap();
    assert!(!pack.contains_key("supported_formats"));
    assert!(!pack.contains_key("pack_format"));
}

#[test]
fn cit_parser_records_unsupported_aspects() {
    let rule = cit_parser::parse(
        "t.properties",
        "type=item\nitems=potion\ndamageMask=65535\nnbt.display.Name=hello\nhand=main\n",
    );
    assert!(rule.unsupported_aspects.iter().any(|a| a.contains("damageMask")));
    assert!(rule.unsupported_aspects.iter().any(|a| a.contains("nbt.")));
    assert!(rule.unsupported_aspects.iter().any(|a| a.contains("hand=main")));
}

#[test]
fn cit_parser_damage_percent_explicitly_unsupported() {
    let rule = cit_parser::parse("t.properties", "items=potion\ndamage=10-20%\n");
    assert!(rule.unsupported_aspects.iter().any(|a| a.contains("百分比")));
}

#[test]
fn cit_parser_empty_items_infers_from_filename() {
    let rule = cit_parser::parse(
        "assets/minecraft/optifine/cit/sword/emerald_sword.properties",
        "stackSize=3\n",
    );
    assert_eq!(
        cit_parser::infer_item_id(&rule.source_entry),
        "minecraft:emerald_sword"
    );
}

#[test]
fn cit_parser_legacy_enchantment_ids_unsupported() {
    let rule = cit_parser::parse(
        "t.properties",
        "items=diamond_axe\nenchantmentIDs=efficiency\nenchantmentLevels=1\nmodel=x\n",
    );
    assert!(rule.unsupported_aspects.iter().any(|a| a.contains("enchantmentIDs")));
}

#[test]
fn rules_weight_descending_prunes_false_branch() {
    let rules = vec![
        ItemRule {
            source: "b".to_string(),
            weight: 999,
            conditions: vec![RuleCondition::Enchanted],
            model_id: "minecraft:item/high".to_string(),
            targets_base_model: false,
        },
        ItemRule {
            source: "a".to_string(),
            weight: 1,
            conditions: vec![RuleCondition::Enchanted],
            model_id: "minecraft:item/low".to_string(),
            targets_base_model: false,
        },
    ];
    let def = item_model_gen::build_general(&rules, "minecraft:item/x", 64);
    let json = common::parse_json(&item_model_gen::write_item_definition(&def));
    assert_eq!(
        json["model"]["on_true"]["model"].as_str(),
        Some("minecraft:item/high")
    );
    assert_eq!(
        json["model"]["on_false"]["model"].as_str(),
        Some("minecraft:item/x")
    );
}


#[test]
fn pitfall9_cit_block_item_uses_block_model_on_1_21_11() {
    let zip_bytes = common::create_zip_bytes(&[
        (
            "assets/minecraft/optifine/cit/end_stone/end_stone_1.properties",
            b"items=end_stone\nstackSize=1\nmodel=end_stone_1.json\n",
        ),
        (
            "assets/minecraft/optifine/cit/end_stone/end_stone_1.json",
            br#"{"parent":"minecraft:block/end_stone"}"#,
        ),
    ]);
    let source = ZipPackSource::from_bytes(zip_bytes).unwrap();
    let result = item_model::migrate(&source, "azhe", 75, &CancellationToken::new()).unwrap();
    let def = result
        .outputs
        .iter()
        .find_map(|o| match o {
            OutputEntry::Bytes { path, data } if path == "assets/minecraft/items/end_stone.json" => {
                Some(data)
            }
            _ => None,
        })
        .expect("items/end_stone.json 应被生成");
    let json = common::parse_json(def);
    fn collect_models(node: &serde_json::Value, out: &mut Vec<String>) {
        match node {
            serde_json::Value::Object(map) => {
                if map.get("type").and_then(|v| v.as_str()) == Some("minecraft:model")
                    && let Some(model) = map.get("model").and_then(|v| v.as_str())
                {
                    out.push(model.to_string());
                }
                for child in map.values() {
                    collect_models(child, out);
                }
            }
            serde_json::Value::Array(items) => {
                for child in items {
                    collect_models(child, out);
                }
            }
            _ => {}
        }
    }
    let mut refs = Vec::new();
    collect_models(&json, &mut refs);
    assert!(
        refs.iter().any(|r| r == "minecraft:block/end_stone"),
        "refs: {refs:?}"
    );
    assert!(
        !refs.iter().any(|r| r == "minecraft:item/end_stone"),
        "refs: {refs:?}"
    );
}


#[test]
fn font_cff_provider_converted_and_references_added() {
    let cff = include_bytes!("TestData/cff-sample.otf");
    let zip_bytes = common::create_zip_bytes(&[
        (
            "assets/minecraft/font/default.json",
            br#"{"providers":[{"type":"ttf","file":"sample.otf","size":14}]}"#,
        ),
        ("assets/minecraft/font/sample.otf", cff),
    ]);
    let source = ZipPackSource::from_bytes(zip_bytes).unwrap();
    let raw = source.read_entry("assets/minecraft/font/default.json").unwrap();
    let mut warnings = Vec::new();
    let outcome = font::migrate(
        "assets/minecraft/font/default.json",
        &raw,
        &source,
        true,
        None,
        &mut warnings,
    )
    .expect("should migrate");
    let replacement = match outcome {
        font::FontOutcome::Replace(replacement) => replacement,
        font::FontOutcome::Delete => panic!("font should be kept"),
    };
    let json = common::parse_json(&replacement.bytes);
    let providers = json["providers"].as_array().unwrap();
    assert!(providers
        .iter()
        .any(|p| p["type"] == "ttf" && p["file"] == "sample.ttf"));
    assert!(providers.iter().any(|p| p["id"] == "minecraft:include/space"));
    let ttf_pos = providers.iter().position(|p| p["type"] == "ttf").unwrap();
    let ref_pos = providers
        .iter()
        .position(|p| p["id"] == "minecraft:include/space")
        .unwrap();
    assert!(ttf_pos < ref_pos);
    let (_, extra_data) = replacement
        .extra_files
        .iter()
        .find(|(path, _)| path == "assets/minecraft/font/sample.ttf")
        .expect("converted ttf should be added");
    assert!(extra_data.starts_with(&[0x00, 0x01, 0x00, 0x00]));
    assert!(replacement
        .deletions
        .iter()
        .any(|path| path == "assets/minecraft/font/sample.otf"));
    assert!(warnings.iter().any(|w| w.contains("CFF")));
}

#[test]
fn font_invalid_cff_falls_back_to_dropping_provider() {
    let zip_bytes = common::create_zip_bytes(&[
        (
            "assets/minecraft/font/default.json",
            br#"{"providers":[{"type":"ttf","file":"broken.otf","size":14}]}"#,
        ),
        ("assets/minecraft/font/broken.otf", b"OTTO\x00\x01\x00\x00"),
    ]);
    let source = ZipPackSource::from_bytes(zip_bytes).unwrap();
    let raw = source.read_entry("assets/minecraft/font/default.json").unwrap();
    let mut warnings = Vec::new();
    let outcome = font::migrate(
        "assets/minecraft/font/default.json",
        &raw,
        &source,
        true,
        None,
        &mut warnings,
    )
    .expect("should migrate");
    let replacement = match outcome {
        font::FontOutcome::Replace(replacement) => replacement,
        font::FontOutcome::Delete => panic!("references should keep the font"),
    };
    let json = common::parse_json(&replacement.bytes);
    let providers = json["providers"].as_array().unwrap();
    assert!(!providers.iter().any(|p| p["type"] == "ttf"));
    assert!(providers.iter().any(|p| p["id"] == "minecraft:include/space"));
    assert!(warnings.iter().any(|w| w.contains("无法转换")));
}

#[test]
fn font_cff_kept_for_legacy_engine() {
    let cff = include_bytes!("TestData/cff-sample.otf");
    let zip_bytes = common::create_zip_bytes(&[
        (
            "assets/minecraft/font/default.json",
            br#"{"providers":[{"type":"ttf","file":"sample.otf","size":14}]}"#,
        ),
        ("assets/minecraft/font/sample.otf", cff),
    ]);
    let source = ZipPackSource::from_bytes(zip_bytes).unwrap();
    let raw = source.read_entry("assets/minecraft/font/default.json").unwrap();
    let mut warnings = Vec::new();
    assert!(font::migrate(
        "assets/minecraft/font/default.json",
        &raw,
        &source,
        false,
        None,
        &mut warnings,
    )
    .is_none());
}

#[test]
fn font_true_type_provider_kept() {
    let zip_bytes = common::create_zip_bytes(&[
        (
            "assets/minecraft/font/default.json",
            br#"{"providers":[{"type":"ttf","file":"ok.ttf","size":14}]}"#,
        ),
        (
            "assets/minecraft/font/ok.ttf",
            b"\x00\x01\x00\x00\x00\x00\x00\x00",
        ),
    ]);
    let source = ZipPackSource::from_bytes(zip_bytes).unwrap();
    let raw = source.read_entry("assets/minecraft/font/default.json").unwrap();
    let mut warnings = Vec::new();
    let outcome = font::migrate(
        "assets/minecraft/font/default.json",
        &raw,
        &source,
        true,
        None,
        &mut warnings,
    )
    .unwrap();
    let replacement = match outcome {
        font::FontOutcome::Replace(replacement) => replacement,
        font::FontOutcome::Delete => panic!("font should be kept"),
    };
    let json = common::parse_json(&replacement.bytes);
    let providers = json["providers"].as_array().unwrap();
    assert!(providers
        .iter()
        .any(|p| p["type"] == "ttf" && p["file"] == "ok.ttf"));
    assert!(providers.iter().any(|p| p["id"] == "minecraft:include/space"));
    let ttf_pos = providers.iter().position(|p| p["type"] == "ttf").unwrap();
    let ref_pos = providers
        .iter()
        .position(|p| p["id"] == "minecraft:include/space")
        .unwrap();
    assert!(ttf_pos < ref_pos);
}

#[test]
fn font_size_override_applies_and_scales_shift() {
    let cff = include_bytes!("TestData/cff-sample.otf");
    let zip_bytes = common::create_zip_bytes(&[
        (
            "assets/minecraft/font/default.json",
            br#"{"providers":[{"type":"ttf","file":"sample.otf","size":14,"shift":[-0.5,0]}]}"#,
        ),
        ("assets/minecraft/font/sample.otf", cff),
    ]);
    let source = ZipPackSource::from_bytes(zip_bytes).unwrap();
    let raw = source.read_entry("assets/minecraft/font/default.json").unwrap();
    let mut warnings = Vec::new();
    let outcome = font::migrate(
        "assets/minecraft/font/default.json",
        &raw,
        &source,
        true,
        Some(8.0),
        &mut warnings,
    )
    .expect("should migrate");
    let replacement = match outcome {
        font::FontOutcome::Replace(replacement) => replacement,
        font::FontOutcome::Delete => panic!("font should be kept"),
    };
    let json = common::parse_json(&replacement.bytes);
    let providers = json["providers"].as_array().unwrap();
    let ttf = providers
        .iter()
        .find(|p| p["type"] == "ttf")
        .expect("ttf provider");
    assert_eq!(ttf["size"].as_f64(), Some(8.0));
    let shift = ttf["shift"].as_array().unwrap();
    let expected = -0.5 * 8.0 / 14.0;
    assert!((shift[0].as_f64().unwrap() - expected).abs() < 0.01);
}


#[test]
fn shader_gui_renamed_and_version_moved_to_first_line() {
    let zip_bytes = common::create_zip_bytes(&[(
        "assets/minecraft/shaders/core/rendertype_gui.vsh",
        b"// custom gui shader\n#version 150\nvoid main() {}\n",
    )]);
    let source = ZipPackSource::from_bytes(zip_bytes).unwrap();
    let profile = TargetProfiles::get("1.21.11").unwrap();
    let result = shader::migrate(&source, profile, &CancellationToken::new()).unwrap();
    let upgraded = result
        .replacements
        .get("assets/minecraft/shaders/core/gui.vsh")
        .expect("gui.vsh should be written");
    assert!(upgraded.starts_with(b"#version 330\n"));
    assert!(result
        .deletions
        .contains("assets/minecraft/shaders/core/rendertype_gui.vsh"));
    assert!(result.migrated.iter().any(|name| name.contains("gui")));
}

#[test]
fn shader_removed_name_is_dropped_with_warning() {
    let zip_bytes = common::create_zip_bytes(&[(
        "assets/minecraft/shaders/core/rendertype_gui_overlay.vsh",
        b"#version 150\nvoid main() {}\n",
    )]);
    let source = ZipPackSource::from_bytes(zip_bytes).unwrap();
    let profile = TargetProfiles::get("1.21.11").unwrap();
    let result = shader::migrate(&source, profile, &CancellationToken::new()).unwrap();
    assert!(result
        .deletions
        .contains("assets/minecraft/shaders/core/rendertype_gui_overlay.vsh"));
    assert!(result
        .warnings
        .iter()
        .any(|warning| warning.contains("官方不存在")));
}


const LINES_VSH_121_10: &str = r#"#version 150

in vec3 Position;
in vec4 Color;
in vec3 Normal;

uniform mat4 ModelViewMat;
uniform mat4 ProjMat;
uniform float LineWidth;
uniform vec2 ScreenSize;
uniform float GameTime;

out float vertexDistance;
out vec4 vertexColor;

void main() {
    vec4 linePosStart = ProjMat * ModelViewMat * vec4(Position, 1.0);
    vec4 linePosEnd = ProjMat * ModelViewMat * vec4(Position + Normal, 1.0);
    vec3 ndc1 = linePosStart.xyz / linePosStart.w;
    vec3 ndc2 = linePosEnd.xyz / linePosEnd.w;
    vec2 lineScreenDirection = normalize((ndc2.xy - ndc1.xy) * ScreenSize);
    vec2 lineOffset = vec2(-lineScreenDirection.y, lineScreenDirection.x) * LineWidth / ScreenSize;
    gl_Position = vec4((ndc1 + vec3(lineOffset, 0.0)) * linePosStart.w, linePosStart.w);
    vertexDistance = length((ModelViewMat * vec4(Position, 1.0)).xyz);
    vec4 temp = Color;
    if (Color == vec4(0,0,0,.4)) {
        float animation = GameTime * 1000.0;
        temp = vec4(.5 + sin(2.0*3.14*.5*animation), .5, .5, 1.0);
    }
    vertexColor = temp;
}
"#;

fn lines_shader_source() -> ZipPackSource {
    ZipPackSource::from_bytes(common::create_zip_bytes(&[(
        "assets/minecraft/shaders/core/rendertype_lines.vsh",
        LINES_VSH_121_10.as_bytes(),
    )]))
    .unwrap()
}

#[test]
fn shader_lines_upgraded_to_valid_1_21_10_program() {
    let source = lines_shader_source();
    let profile = TargetProfiles::get("1.21.10").unwrap();
    let result = shader::migrate(&source, profile, &CancellationToken::new()).unwrap();
    let text = String::from_utf8(
        result
            .replacements
            .get("assets/minecraft/shaders/core/rendertype_lines.vsh")
            .expect("lines shader should be rewritten")
            .clone(),
    )
    .unwrap();

    assert!(text.starts_with("#version 330"));
    assert!(text.contains("#moj_import <minecraft:dynamictransforms.glsl>"));
    assert!(text.contains("#moj_import <minecraft:projection.glsl>"));
    assert!(text.contains("#moj_import <minecraft:globals.glsl>"));
    assert!(text.contains("#moj_import <minecraft:fog.glsl>"));
    assert!(text.contains("out float sphericalVertexDistance;"));
    assert!(text.contains("out float cylindricalVertexDistance;"));
    assert!(text.contains("fog_spherical_distance(Position)"));
    assert!(!text.contains("uniform float LineWidth;"));
    assert!(!text.contains("uniform vec2 ScreenSize;"));
    assert!(!text.contains("uniform float GameTime;"));
    assert!(!text.contains("out float vertexDistance;"));
    assert!(!text.contains("in float LineWidth;"));
}

#[test]
fn shader_lines_uses_linewidth_vertex_attribute_on_1_21_11() {
    let source = lines_shader_source();
    let profile = TargetProfiles::get("1.21.11").unwrap();
    let result = shader::migrate(&source, profile, &CancellationToken::new()).unwrap();
    let text = String::from_utf8(
        result
            .replacements
            .get("assets/minecraft/shaders/core/rendertype_lines.vsh")
            .expect("lines shader should be rewritten")
            .clone(),
    )
    .unwrap();

    assert!(text.contains("in float LineWidth;"));
    assert!(!text.contains("uniform float LineWidth;"));
    assert!(text.contains("#moj_import <minecraft:globals.glsl>"));
    assert!(text.contains("#moj_import <minecraft:fog.glsl>"));
    assert!(text.contains("sphericalVertexDistance = fog_spherical_distance(Position);"));
}

#[test]
fn cit_relative_parent_texture_is_relocated_and_referenced() {
    const PNG_1X1: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let dir = tempdir().unwrap();
    let src = common::write_temp_zip(
        dir.path(),
        "cit-relative-src.zip",
        &[
            ("pack.mcmeta", br#"{"pack":{"description":"cit","pack_format":15}}"#),
            (
                "assets/minecraft/optifine/cit/diamond/10.properties",
                b"items=diamond\nstackSize=10\nmodel=10\n",
            ),
            (
                "assets/minecraft/optifine/cit/diamond/10.json",
                br#"{"parent":"minecraft:item/generated","textures":{"layer0":"minecraft:item/diamond","layer1":"../num64/10"}}"#,
            ),
            ("assets/minecraft/optifine/cit/num64/10.png", PNG_1X1),
        ],
    );
    let out = dir.path().join("cit-relative-out.zip");
    let opts = ConvertOptions {
        input_path: src.to_string_lossy().into_owned(),
        output_path: Some(out.to_string_lossy().into_owned()),
        target: "1.21.11".to_string(),
        prefix: Some("mx".to_string()),
        ..Default::default()
    };
    ConversionEngine::convert(&opts, None, &CancellationToken::new()).unwrap();

    let model = common::parse_json(&common::read_entry(
        &out,
        "assets/minecraft/models/item/mx/diamond/10.json",
    ));
    assert_eq!(
        model["textures"]["layer1"].as_str(),
        Some("minecraft:item/mx/diamond/10")
    );
    assert!(common::entries(&out)
        .iter()
        .any(|p| p == "assets/minecraft/textures/item/mx/diamond/10.png"));
}

#[test]
fn mcmeta_accepts_raw_control_chars_in_description() {
    let profile = TargetProfiles::get("1.21.10").unwrap();
    let data = mcmeta::parse(
        Some("{\"pack\":{\"pack_format\":15,\"description\":\"first\r\nsecond\"}}"),
        profile,
    );
    assert!(data.present);
    assert_eq!(data.source_pack_format, Some(15));
    assert_eq!(
        data.description.and_then(|v| v.as_str().map(str::to_string)),
        Some("first\r\nsecond".to_string())
    );
}
