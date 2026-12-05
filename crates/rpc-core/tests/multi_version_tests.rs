mod common;

use std::path::Path;
use tempfile::tempdir;

use rpc_core::migrators::mcmeta;
use rpc_core::resources::PackAssetCatalog;
use rpc_core::target_profile::TargetProfiles;
use rpc_core::{CancellationToken, ConversionEngine, ConvertOptions, RpcError};

#[test]
fn version_registry_covers_all_pack_format_nodes() {
    let ids = TargetProfiles::supported_ids();
    assert!(ids.iter().any(|s| s == "1.20.1"));
    assert!(ids.iter().any(|s| s == "1.21.4"));
    assert!(ids.iter().any(|s| s == "1.21.10"));
    assert_eq!(TargetProfiles::get("1.20.1").unwrap().pack_format, 15);
    assert_eq!(TargetProfiles::get("1.20.2").unwrap().pack_format, 18);
    assert_eq!(TargetProfiles::get("1.20.3").unwrap().pack_format, 22);
    assert_eq!(TargetProfiles::get("1.21.4").unwrap().pack_format, 46);
    assert_eq!(TargetProfiles::get("1.21.5").unwrap().pack_format, 55);
    assert_eq!(TargetProfiles::get("1.21.7").unwrap().pack_format, 64);
    assert_eq!(TargetProfiles::get("1.21.10").unwrap().pack_format, 69);
}

#[test]
fn unknown_version_errors_with_supported_list() {
    let err = TargetProfiles::get("1.99").unwrap_err();
    assert!(matches!(err, RpcError::UnsupportedTarget(_)));
    assert!(err.to_string().contains("1.21.10"));
}

#[test]
fn generation_thresholds_accurate() {
    let p1214 = TargetProfiles::get("1.21.4").unwrap();
    assert!(p1214.use_item_definitions);
    assert!(!p1214.remove_shader_program_json);
    assert!(!p1214.use_font_reference);
    assert!(!p1214.new_shader_system);
    assert!(p1214.rename_grass_to_short_grass);

    let p1215 = TargetProfiles::get("1.21.5").unwrap();
    assert!(p1215.remove_shader_program_json);
    assert!(!p1215.new_shader_system);

    let p1219 = TargetProfiles::get("1.21.9").unwrap();
    assert!(p1219.use_min_max_format());
    assert!(p1219.use_font_reference);
    assert!(p1219.new_shader_system);

    assert!(!TargetProfiles::get("1.20.2").unwrap().rename_grass_to_short_grass);
}

#[test]
fn old_targets_mcmeta_outputs_pack_format() {
    for (version, expected_format) in [("1.20.1", 15), ("1.21.4", 46), ("1.21.8", 64)] {
        let profile = TargetProfiles::get(version).unwrap();
        let bytes = mcmeta::generate(
            &mcmeta::parse(Some(r#"{"pack":{"description":"d","pack_format":34}}"#), profile),
            profile,
        );
        let json = common::parse_json(&bytes);
        let pack = json["pack"].as_object().unwrap();
        assert_eq!(pack["pack_format"].as_i64(), Some(expected_format));
        assert!(!pack.contains_key("min_format"));
        assert!(!pack.contains_key("max_format"));
        assert!(!pack.contains_key("supported_formats"));
    }
}

#[test]
fn new_target_mcmeta_outputs_min_max_format() {
    let profile = TargetProfiles::get("1.21.9").unwrap();
    let bytes = mcmeta::generate(
        &mcmeta::parse(Some(r#"{"pack":{"description":"d","pack_format":34}}"#), profile),
        profile,
    );
    let json = common::parse_json(&bytes);
    let pack = json["pack"].as_object().unwrap();
    assert!(!pack.contains_key("pack_format"));
    assert_eq!(pack["min_format"][0].as_i64(), Some(69));
    assert_eq!(pack["max_format"].as_i64(), Some(69));
}

#[test]
fn target_1_20_1_keeps_cit_no_items_untouched_font() {
    let dir = tempdir().unwrap();
    let result = common::convert_to_dir(
        &common::source_zip("AzheMVP-src.zip"),
        dir.path(),
        "azhe-1201.zip",
        Some("1.20.1"),
        Some("azhe"),
        false,
    );
    assert!(result.verification.passed, "{}", common::dump_verification(&result.verification));
    let out = Path::new(&result.output_path);
    let entries = common::entries(out);
    assert!(entries.iter().any(|p| p.contains("/optifine/cit/")));
    assert!(!entries.iter().any(|p| p.contains("/items/") && p.contains("azhe")));
    assert!(!entries.iter().any(|p| p.contains("/models/item/azhe/")));

    let font = String::from_utf8(common::read_entry(out, "assets/minecraft/font/default.json")).unwrap();
    assert!(!font.contains("minecraft:include/space"));
    let mcmeta_json = common::parse_json(&common::read_entry(out, "pack.mcmeta"));
    assert_eq!(mcmeta_json["pack"]["pack_format"].as_i64(), Some(15));
}

#[test]
fn target_1_21_5_deletes_program_json_keeps_glsl() {
    let dir = tempdir().unwrap();
    let result = common::convert_to_dir(
        &common::source_zip("BedWars-src.zip"),
        dir.path(),
        "bw-1215.zip",
        Some("1.21.5"),
        Some("bw"),
        false,
    );
    assert!(result.verification.passed, "{}", common::dump_verification(&result.verification));
    let out = Path::new(&result.output_path);
    let entries = common::entries(out);
    assert!(
        !entries
            .iter()
            .any(|p| p.starts_with("assets/minecraft/shaders/core/") && p.ends_with(".json"))
    );
    let vsh = String::from_utf8(common::read_entry(
        out,
        "assets/minecraft/shaders/core/rendertype_crumbling.vsh",
    ))
    .unwrap();
    assert!(vsh.starts_with("#version 150"));
    let font = String::from_utf8(common::read_entry(out, "assets/minecraft/font/default.json")).unwrap();
    assert!(!font.contains("minecraft:include/space"));
}

#[test]
fn target_1_21_9_full_new_system() {
    let dir = tempdir().unwrap();
    let result = common::convert_to_dir(
        &common::source_zip("BedWars-src.zip"),
        dir.path(),
        "bw-1219.zip",
        Some("1.21.9"),
        Some("bw"),
        false,
    );
    assert!(result.verification.passed, "{}", common::dump_verification(&result.verification));
    let out = Path::new(&result.output_path);
    let entries = common::entries(out);
    assert!(entries.iter().any(|p| p.contains("/items/")));
    assert!(
        !entries
            .iter()
            .any(|p| p.starts_with("assets/minecraft/shaders/core/") && p.ends_with(".json"))
    );
    let vsh = String::from_utf8(common::read_entry(
        out,
        "assets/minecraft/shaders/core/rendertype_crumbling.vsh",
    ))
    .unwrap();
    assert!(vsh.starts_with("#version 330"));
    let font = String::from_utf8(common::read_entry(out, "assets/minecraft/font/default.json")).unwrap();
    assert!(font.contains("minecraft:include/space"));
    let mcmeta_json = common::parse_json(&common::read_entry(out, "pack.mcmeta"));
    assert_eq!(mcmeta_json["pack"]["min_format"][0].as_i64(), Some(69));
}

#[test]
fn grass_rename_follows_target_direction() {
    let dir = tempdir().unwrap();
    let r1201 = common::convert_to_dir(
        &common::source_zip("BedWars-src.zip"),
        dir.path(),
        "bw-1201-grass.zip",
        Some("1.20.1"),
        Some("bw"),
        false,
    );
    assert!(
        common::entries(Path::new(&r1201.output_path))
            .iter()
            .any(|p| p.ends_with("/models/block/grass.json"))
    );

    let r1203 = common::convert_to_dir(
        &common::source_zip("BedWars-src.zip"),
        dir.path(),
        "bw-1203-grass.zip",
        Some("1.20.3"),
        Some("bw"),
        false,
    );
    let entries = common::entries(Path::new(&r1203.output_path));
    assert!(entries.iter().any(|p| p.ends_with("/models/block/short_grass.json")));
    assert!(!entries.iter().any(|p| p.ends_with("/models/block/grass.json")));
}

#[test]
fn downgrade_emits_warning() {
    let dir = tempdir().unwrap();
    let result = common::convert_to_dir(
        &common::source_zip("AzheMVP-src.zip"),
        dir.path(),
        "azhe-downgrade.zip",
        Some("1.19.4"),
        Some("azhe"),
        false,
    );
    assert!(result.report.warnings.iter().any(|w| w.contains("降级")));
}

#[test]
fn version_registry_contains_26x_line() {
    let ids = TargetProfiles::supported_ids();
    for v in ["1.21.11", "26.1", "26.1.1", "26.2", "26.3"] {
        assert!(ids.iter().any(|s| s == v), "missing {v}");
    }
    assert_eq!(TargetProfiles::get("1.21.11").unwrap().pack_format, 75);
    assert_eq!(TargetProfiles::get("26.1").unwrap().pack_format, 84);
    assert_eq!(TargetProfiles::get("26.2").unwrap().pack_format, 88);
    assert_eq!(TargetProfiles::get("26.3").unwrap().pack_format, 97);
    assert_eq!(TargetProfiles::get("26.3").unwrap().format_minor, 1);

    assert_eq!(TargetProfiles::get("1.21.11").unwrap().shader_baseline, "1.21.11");
    assert_eq!(TargetProfiles::get("26.1").unwrap().shader_baseline, "26.1");
    assert_eq!(TargetProfiles::get("26.2").unwrap().shader_baseline, "26.2");
    assert_eq!(TargetProfiles::get("26.3").unwrap().shader_baseline, "26.3");

    let p263 = TargetProfiles::get("26.3").unwrap();
    assert_eq!(p263.shader_renames["rendertype_item_entity_translucent_cull"], "item");
    assert_eq!(p263.shader_renames["rendertype_text"], "text");
    assert_eq!(p263.shader_renames["rendertype_clouds"], "clouds");
    assert!(p263.removed_shaders.contains("rendertype_entity_alpha"));

    let p261 = TargetProfiles::get("26.1").unwrap();
    assert!(!p261.shader_renames.contains_key("rendertype_text"));
}

#[test]
fn target_26_3_mcmeta_outputs_97_1() {
    let profile = TargetProfiles::get("26.3").unwrap();
    let bytes = mcmeta::generate(
        &mcmeta::parse(Some(r#"{"pack":{"description":"d","pack_format":34}}"#), profile),
        profile,
    );
    let json = common::parse_json(&bytes);
    let pack = json["pack"].as_object().unwrap();
    assert_eq!(pack["min_format"][0].as_i64(), Some(97));
    assert_eq!(pack["min_format"][1].as_i64(), Some(1));
    assert_eq!(pack["max_format"].as_i64(), Some(97));
}

#[test]
fn target_26_1_shader_rename_aligns_to_item() {
    let dir = tempdir().unwrap();
    let result = common::convert_to_dir(
        &common::source_zip("BedWars-src.zip"),
        dir.path(),
        "bw-261.zip",
        Some("26.1"),
        Some("bw"),
        false,
    );
    assert!(result.verification.passed, "{}", common::dump_verification(&result.verification));
    let out = Path::new(&result.output_path);
    let entries = common::entries(out);
    assert!(!entries.iter().any(|p| p.contains("rendertype_item_entity_translucent_cull")));
    let crumb = common::read_entry(out, "assets/minecraft/shaders/core/rendertype_crumbling.vsh");
    let official261 =
        &PackAssetCatalog::vanilla_shaders_for_baseline("26.1")["assets/minecraft/shaders/core/rendertype_crumbling.vsh"];
    assert_eq!(&crumb, official261);
    assert!(!entries.iter().any(|p| p.ends_with("rendertype_text_see_through.fsh")));
    assert!(result.report.warnings.iter().any(|w| w.contains("26.1")));
    let font = String::from_utf8(common::read_entry(out, "assets/minecraft/font/default.json")).unwrap();
    assert!(font.contains("minecraft:include/space"));
}

#[test]
fn target_26_3_custom_shader_dropped_with_warning() {
    let dir = tempdir().unwrap();
    let result = common::convert_to_dir(
        &common::source_zip("EnchantedSwords-src.zip"),
        dir.path(),
        "es-263.zip",
        Some("26.3"),
        Some("es"),
        false,
    );
    let entries = common::entries(Path::new(&result.output_path));
    assert!(result.report.warnings.iter().any(|w| w.contains("26.3") && w.contains("放弃")));
    assert!(!entries.iter().any(|p| p.contains("rendertype_item_entity_translucent_cull")));
}

#[test]
fn target_26_3_trim_palette_path_renamed() {
    let dir = tempdir().unwrap();
    let src_zip = common::write_temp_zip(
        dir.path(),
        "palettes-src.zip",
        &[
            ("pack.mcmeta", br#"{"pack":{"description":"t","pack_format":34}}"#),
            ("assets/minecraft/textures/trims/color_palettes/amethyst.png", &[1, 2, 3]),
            ("assets/minecraft/assets_ignore.png", &[1]),
        ],
    );

    let r263 = ConversionEngine::convert(
        &ConvertOptions {
            input_path: src_zip.to_string_lossy().into_owned(),
            output_path: Some(dir.path().join("palettes-263.zip").to_string_lossy().into_owned()),
            target: "26.3".to_string(),
            ..Default::default()
        },
        None,
        &CancellationToken::new(),
    )
    .unwrap();
    let e263 = common::entries(Path::new(&r263.output_path));
    assert!(e263.contains(&"assets/minecraft/textures/palettes/trim/amethyst.png".to_string()));
    assert!(!e263.iter().any(|p| p.contains("trims/color_palettes")));

    let r1210 = ConversionEngine::convert(
        &ConvertOptions {
            input_path: src_zip.to_string_lossy().into_owned(),
            output_path: Some(dir.path().join("palettes-1210.zip").to_string_lossy().into_owned()),
            target: "1.21.10".to_string(),
            ..Default::default()
        },
        None,
        &CancellationToken::new(),
    )
    .unwrap();
    assert!(
        common::entries(Path::new(&r1210.output_path))
            .iter()
            .any(|p| p.contains("trims/color_palettes"))
    );
}
