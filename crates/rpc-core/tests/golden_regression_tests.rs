mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use tempfile::TempDir;

use rpc_core::io::ZipPackSource;
use rpc_core::resources::PackAssetCatalog;
use rpc_core::{ConversionResult, RpcError};

struct ConvertedFixture {
    _dir: TempDir,
    es: ConversionResult,
    bw: ConversionResult,
    azhe: ConversionResult,
    es_zip: PathBuf,
    bw_zip: PathBuf,
    azhe_zip: PathBuf,
}

fn fixture() -> &'static ConvertedFixture {
    static FX: OnceLock<ConvertedFixture> = OnceLock::new();
    FX.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let es_src = common::source_zip("EnchantedSwords-src.zip");
        let bw_src = common::source_zip("BedWars-src.zip");
        let azhe_src = common::source_zip("AzheMVP-src.zip");

        let es = common::convert_to_dir(&es_src, dir.path(), "EnchantedSwords-out.zip", None, Some("es"), false);
        let bw = common::convert_to_dir(&bw_src, dir.path(), "BedWars-out.zip", None, Some("bw"), false);
        let azhe = common::convert_to_dir(&azhe_src, dir.path(), "AzheMVP-out.zip", None, Some("azhe"), false);

        ConvertedFixture {
            es_zip: dir.path().join("EnchantedSwords-out.zip"),
            bw_zip: dir.path().join("BedWars-out.zip"),
            azhe_zip: dir.path().join("AzheMVP-out.zip"),
            _dir: dir,
            es,
            bw,
            azhe,
        }
    })
}

// ================= EnchantedSwords =================

#[test]
fn es_conversion_verification_passed() {
    let fx = fixture();
    assert!(fx.es.verification.passed, "{}", common::dump_verification(&fx.es.verification));
}

#[test]
fn es_mcmeta_format_fields_correct() {
    let fx = fixture();
    let json = common::parse_json(&common::read_entry(&fx.es_zip, "pack.mcmeta"));
    let pack = &json["pack"];
    assert_eq!(
        pack["description"].as_str(),
        Some("Converted to Minecraft 1.21.10 by ResourcePack-Conversion")
    );
    assert_eq!(pack["min_format"][0].as_i64(), Some(69));
    assert_eq!(pack["min_format"][1].as_i64(), Some(0));
    assert_eq!(pack["max_format"].as_i64(), Some(69));
}

#[test]
fn es_golden_sword_matches_golden_semantically() {
    let fx = fixture();
    let mine = common::parse_json(&common::read_entry(&fx.es_zip, "assets/minecraft/items/golden_sword.json"));
    let golden = common::parse_json(&fs::read(common::golden_dir().join("ES-items-golden_sword.json")).unwrap());
    common::assert_semantic_equal(&golden, &mine, "golden_sword");
}

#[test]
fn es_wooden_sword_matches_golden_semantically() {
    let fx = fixture();
    let mine = common::parse_json(&common::read_entry(&fx.es_zip, "assets/minecraft/items/wooden_sword.json"));
    let golden = common::parse_json(&fs::read(common::golden_dir().join("ES-items-wooden_sword.json")).unwrap());
    common::assert_semantic_equal(&golden, &mine, "wooden_sword");
}

#[test]
fn es_six_items_have_defs() {
    let fx = fixture();
    let mut items: Vec<String> = common::entries(&fx.es_zip)
        .into_iter()
        .filter(|p| p.contains("/items/"))
        .map(|p| {
            Path::new(&p)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    items.sort();
    assert_eq!(
        items,
        vec![
            "diamond_sword.json",
            "golden_sword.json",
            "iron_sword.json",
            "netherite_sword.json",
            "stone_sword.json",
            "wooden_sword.json",
        ]
    );
}

#[test]
fn es_shader_renamed_and_mechanically_upgraded() {
    let fx = fixture();
    let entries = common::entries(&fx.es_zip);
    assert!(!entries.iter().any(|p| p.contains("rendertype_entity_translucent_cull")));
    assert!(entries.iter().any(|p| p.ends_with("rendertype_item_entity_translucent_cull.vsh")));

    let vsh = String::from_utf8(common::read_entry(
        &fx.es_zip,
        "assets/minecraft/shaders/core/rendertype_item_entity_translucent_cull.vsh",
    ))
    .unwrap();
    assert!(vsh.starts_with("#version 330"));
    assert!(vsh.contains("fog_spherical_distance"));
    assert!(vsh.contains("fog_cylindrical_distance"));
    assert!(vsh.contains("#moj_import <minecraft:light.glsl>"));
    assert!(!vsh.contains("IViewRotMat"));
    assert!(!vsh.contains("FogShape"));
    assert!(!vsh.contains("uniform mat4 ModelViewMat"));

    let fsh = String::from_utf8(common::read_entry(
        &fx.es_zip,
        "assets/minecraft/shaders/core/rendertype_item_entity_translucent_cull.fsh",
    ))
    .unwrap();
    assert!(fsh.contains("case 252"));
    assert!(fsh.contains("in vec4 lightColor"));
    assert!(fsh.contains("#moj_import <minecraft:dynamictransforms.glsl>"));
}

#[test]
fn es_original_models_retained_in_models_item() {
    let fx = fixture();
    let entries = common::entries(&fx.es_zip);
    assert!(entries.contains(&"assets/minecraft/models/item/enchanted_golden_sword.json".to_string()));
    assert!(entries.contains(&"assets/minecraft/models/item/enchanted_golden_sword_bad.json".to_string()));
}

#[test]
fn es_cit_dir_deleted() {
    let fx = fixture();
    assert!(
        !common::entries(&fx.es_zip)
            .iter()
            .any(|p| p.contains("/optifine/cit/"))
    );
}

#[test]
fn es_report_lists_all_migrations() {
    let fx = fixture();
    assert_eq!(fx.es.report.items_migrated.len(), 6);
    let golden = fx
        .es
        .report
        .items_migrated
        .iter()
        .find(|i| i.item == "golden_sword")
        .unwrap();
    assert_eq!(golden.rules, 2);
    assert!(golden.condition.contains("damage"));
}

// ================= BedWars =================

#[test]
fn bw_conversion_verification_passed() {
    let fx = fixture();
    assert!(fx.bw.verification.passed, "{}", common::dump_verification(&fx.bw.verification));
}

#[test]
fn bw_diamond_count_2_to_64_normalize_false() {
    let fx = fixture();
    let model = common::item_def(&fx.bw_zip, "diamond");
    assert_eq!(model["type"].as_str(), Some("minecraft:range_dispatch"));
    assert_eq!(model["property"].as_str(), Some("minecraft:count"));
    assert_eq!(model["normalize"].as_bool(), Some(false));
    let thresholds: Vec<f64> = model["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["threshold"].as_f64().unwrap())
        .collect();
    let expected: Vec<f64> = (2..=64).map(|i| i as f64).collect();
    assert_eq!(thresholds, expected);
    assert_eq!(model["fallback"]["model"].as_str(), Some("minecraft:item/diamond"));
    assert_eq!(
        model["entries"][0]["model"]["model"].as_str(),
        Some("minecraft:item/bw/diamond/2")
    );
}

#[test]
fn bw_emerald_matches_diamond_thresholds() {
    let fx = fixture();
    let model = common::item_def(&fx.bw_zip, "emerald");
    let thresholds: Vec<f64> = model["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["threshold"].as_f64().unwrap())
        .collect();
    let expected: Vec<f64> = (2..=64).map(|i| i as f64).collect();
    assert_eq!(thresholds, expected);
}

#[test]
fn bw_126_variant_models() {
    let fx = fixture();
    let count = common::entries(&fx.bw_zip)
        .iter()
        .filter(|p| p.contains("/models/item/bw/"))
        .count();
    assert_eq!(count, 126);
}

#[test]
fn bw_compass_matches_golden_semantically() {
    let fx = fixture();
    let mine = common::parse_json(&common::read_entry(&fx.bw_zip, "assets/minecraft/items/compass.json"));
    let golden = common::parse_json(&fs::read(common::golden_dir().join("BedWars-items-compass.json")).unwrap());
    common::assert_semantic_equal(&golden, &mine, "compass");
}

#[test]
fn bw_shield_matches_golden_semantically() {
    let fx = fixture();
    let mine = common::parse_json(&common::read_entry(&fx.bw_zip, "assets/minecraft/items/shield.json"));
    let golden = common::parse_json(&fs::read(common::golden_dir().join("BedWars-items-shield.json")).unwrap());
    common::assert_semantic_equal(&golden, &mine, "shield");
}

#[test]
fn bw_old_shield_overrides_removed() {
    let fx = fixture();
    let model = common::parse_json(&common::read_entry(&fx.bw_zip, "assets/minecraft/models/item/shield.json"));
    assert!(model.get("overrides").is_none());
}

#[test]
fn bw_font_byte_equal_golden() {
    let fx = fixture();
    let mine = common::read_entry(&fx.bw_zip, "assets/minecraft/font/default.json");
    let golden = fs::read(common::golden_dir().join("BedWars-font-default.json")).unwrap();
    assert_eq!(mine, golden);
}

#[test]
fn bw_text_see_through_byte_equal_golden() {
    let fx = fixture();
    let mine = common::read_entry(
        &fx.bw_zip,
        "assets/minecraft/shaders/core/rendertype_text_see_through.fsh",
    );
    let golden = fs::read(common::golden_dir().join("BedWars-text_see_through.fsh")).unwrap();
    assert_eq!(mine, golden);
}

#[test]
fn bw_crumbling_byte_equal_official_1_21_10() {
    let fx = fixture();
    let mine = common::read_entry(
        &fx.bw_zip,
        "assets/minecraft/shaders/core/rendertype_crumbling.vsh",
    );
    let official = PackAssetCatalog::vanilla_shaders_new()
        .get("assets/minecraft/shaders/core/rendertype_crumbling.vsh")
        .unwrap();
    assert_eq!(&mine, official);
}

#[test]
fn bw_grass_renamed_to_short_grass() {
    let fx = fixture();
    let entries = common::entries(&fx.bw_zip);
    assert!(entries.contains(&"assets/minecraft/models/block/short_grass.json".to_string()));
    assert!(!entries.iter().any(|p| p.ends_with("/models/block/grass.json")));
}

#[test]
fn bw_non_cit_optifine_preserved() {
    let fx = fixture();
    let entries = common::entries(&fx.bw_zip);
    assert!(entries.contains(&"assets/minecraft/optifine/color.properties".to_string()));
    assert!(entries.contains(&"assets/minecraft/optifine/lightmap/world0.png".to_string()));
}

#[test]
fn bw_cit_and_program_json_deleted() {
    let fx = fixture();
    let entries = common::entries(&fx.bw_zip);
    assert!(!entries.iter().any(|p| p.contains("/optifine/cit/")));
    assert!(
        !entries
            .iter()
            .any(|p| p.starts_with("assets/minecraft/shaders/core/") && p.ends_with(".json"))
    );
}

#[test]
fn bw_report_records_blend_and_enchantment_ids_dropped() {
    let fx = fixture();
    assert!(fx.bw.report.dropped_features.iter().any(|d| d.feature.contains("blend")));
    assert!(
        fx.bw
            .report
            .dropped_features
            .iter()
            .any(|d| d.feature.contains("enchantmentIDs"))
    );
}

// ================= AzheMVP =================

#[test]
fn azhe_conversion_verification_passed() {
    let fx = fixture();
    assert!(fx.azhe.verification.passed, "{}", common::dump_verification(&fx.azhe.verification));
}

#[test]
fn azhe_description_preserved_with_section_codes() {
    let fx = fixture();
    let raw = common::read_entry(&fx.azhe_zip, "pack.mcmeta");
    let json = common::parse_json(&raw);
    assert_eq!(
        json["pack"]["description"].as_str(),
        Some("§e§k1 §e抖音阿哲A-zhe呀 §k1|§4§| 版本:§l§bA.0.0.1")
    );
    assert!(!raw.starts_with(&[0xEF, 0xBB, 0xBF]));
    assert!(std::str::from_utf8(&raw).unwrap().contains('§'));
}

#[test]
fn azhe_diamond_count_1_to_64() {
    let fx = fixture();
    let model = common::item_def(&fx.azhe_zip, "diamond");
    assert_eq!(model["normalize"].as_bool(), Some(false));
    let thresholds: Vec<f64> = model["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["threshold"].as_f64().unwrap())
        .collect();
    let expected: Vec<f64> = (1..=64).map(|i| i as f64).collect();
    assert_eq!(thresholds, expected);
    assert_eq!(
        model["entries"][0]["model"]["model"].as_str(),
        Some("minecraft:item/azhe/diamond/1")
    );
    assert_eq!(
        model["fallback"]["model"].as_str(),
        Some("minecraft:item/diamond")
    );
}

#[test]
fn azhe_variant_model_display_inherited_matches_golden() {
    let fx = fixture();
    let mine = common::parse_json(&common::read_entry(
        &fx.azhe_zip,
        "assets/minecraft/models/item/azhe/emerald/12.json",
    ));
    let golden = common::parse_json(&fs::read(common::golden_dir().join("Azhe-emerald-12.json")).unwrap());
    common::assert_semantic_equal(&golden, &mine, "azhe/emerald/12");
}

#[test]
fn azhe_128_variant_models_and_textures() {
    let fx = fixture();
    let entries = common::entries(&fx.azhe_zip);
    assert_eq!(entries.iter().filter(|p| p.contains("/models/item/azhe/")).count(), 128);
    assert_eq!(entries.iter().filter(|p| p.contains("/textures/item/azhe/")).count(), 128);
}

#[test]
fn azhe_cit_deleted_sky_kept_lang_untouched() {
    let fx = fixture();
    let entries = common::entries(&fx.azhe_zip);
    assert!(!entries.iter().any(|p| p.contains("/optifine/cit/")));
    assert!(entries.iter().any(|p| p.contains("/optifine/sky/")));
    let src_lang = common::read_entry(&common::source_zip("AzheMVP-src.zip"), "assets/minecraft/lang/zh_cn.json");
    let out_lang = common::read_entry(&fx.azhe_zip, "assets/minecraft/lang/zh_cn.json");
    assert_eq!(src_lang, out_lang);
}

// ================= Engineering Guarantees =================

#[test]
fn deterministic_double_conversion_byte_identical() {
    let fx = fixture();
    let dir = tempfile::tempdir().unwrap();
    let a = common::convert_to_dir(
        &common::source_zip("AzheMVP-src.zip"),
        dir.path(),
        "AzheMVP-a.zip",
        None,
        Some("azhe"),
        false,
    );
    let bytes_a = fs::read(&a.output_path).unwrap();
    let bytes_b = fs::read(&fx.azhe.output_path).unwrap();
    assert_eq!(bytes_a, bytes_b);
}

#[test]
fn keep_optifine_cit_option_works() {
    let dir = tempfile::tempdir().unwrap();
    let result = common::convert_to_dir(
        &common::source_zip("AzheMVP-src.zip"),
        dir.path(),
        "AzheMVP-keepcit.zip",
        None,
        Some("azhe"),
        true,
    );
    let entries = common::entries(Path::new(&result.output_path));
    assert!(entries.iter().any(|p| p.contains("/optifine/cit/")));
}

#[test]
fn non_pack_input_errors_invalid_pack() {
    let zip_bytes = common::create_zip_bytes(&[("readme.txt", b"not a pack")]);
    let err = match ZipPackSource::from_bytes(zip_bytes) {
        Err(e) => e,
        Ok(_) => panic!("expected InvalidPack error"),
    };
    assert!(matches!(err, RpcError::InvalidPack(_)));
}
