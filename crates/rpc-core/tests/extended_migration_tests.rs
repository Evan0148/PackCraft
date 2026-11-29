mod common;

use std::collections::HashMap;
use std::fs;
use tempfile::tempdir;

use rpc_core::imaging::RgbaImage;
use rpc_core::io::{PackSourceFactory, PackWorkspace, PackWriter};
use rpc_core::migrators::client_audio::{self, NbtTag};
use rpc_core::migrators::sky::{self, AtlasLayout};
use rpc_core::migrators::{
    crosshair, glint_and_line, mcmeta, model_integrity, overlay_builder,
};
use rpc_core::target_profile::TargetProfiles;
use rpc_core::{
    BuiltinHudOptions, CancellationToken, ConversionEngine, ConvertOptions, CrosshairCustomOptions,
    CrosshairGeneratorSpec, CrosshairStyle, CustomItemRule, GlintCustomOptions, LineCustomOptions,
    OverlayPackOptions, SkyTargetRuntime,
};

fn solid_png(w: usize, h: usize, r: u8, g: u8, b: u8) -> Vec<u8> {
    let mut img = RgbaImage::new(w, h).unwrap();
    img.fill_rect(0, 0, w, h, (r, g, b, 255));
    img.to_png_bytes(false)
}

#[test]
fn rar_input_rar4_and_solid_rar5_convert_and_pass_verify() {
    for rar_name in ["rar4.rar", "rar5-solid.rar"] {
        let dir = tempdir().unwrap();
        let rar_path = common::source_zip(rar_name);
        let ct = CancellationToken::new();
        let analysis = ConversionEngine::analyze(&rar_path, &ct).unwrap();
        assert!(analysis.is_rar_input, "{rar_name} should detect RAR");
        assert!(analysis.mcmeta_present, "{rar_name} should have mcmeta");

        let out_zip = dir.path().join(format!("{rar_name}-converted.zip"));
        let res = ConversionEngine::convert(
            &ConvertOptions {
                input_path: rar_path.to_string_lossy().into_owned(),
                output_path: Some(out_zip.to_string_lossy().into_owned()),
                target: "1.21.10".to_string(),
                ..Default::default()
            },
            None,
            &ct,
        )
        .unwrap();
        assert!(
            res.verification.passed,
            "{rar_name}: {}",
            common::dump_verification(&res.verification)
        );
        assert!(PackWriter::has_entry(&out_zip, "pack.mcmeta"));
    }
}

#[test]
fn misnamed_rar_with_zip_extension_auto_detected() {
    let dir = tempdir().unwrap();
    let src_rar = common::source_zip("rar4.rar");
    let fake_zip = dir.path().join("misnamed.zip");
    fs::copy(&src_rar, &fake_zip).unwrap();

    assert!(PackSourceFactory::is_rar_signature(&fake_zip));
    let ct = CancellationToken::new();
    let analysis = ConversionEngine::analyze(&fake_zip, &ct).unwrap();
    assert!(analysis.is_rar_input);
    assert!(ConversionEngine::verify(&fake_zip, "1.16.2", false, &ct).unwrap().passed);
}

#[test]
fn apple_double_and_macosx_entries_filtered() {
    let dir = tempdir().unwrap();
    let diamond = solid_png(16, 16, 0, 220, 255);
    let src_zip = common::write_temp_zip(
        dir.path(),
        "mac.zip",
        &[
            ("pack.mcmeta", br#"{"pack":{"pack_format":15,"description":"mac"}}"#),
            ("__MACOSX/._pack.mcmeta", &[0, 5, 22]),
            ("assets/minecraft/textures/item/._diamond.png", &[1, 2, 3]),
            ("assets/minecraft/textures/item/diamond.png", &diamond),
        ],
    );

    let src = PackSourceFactory::open(&src_zip).unwrap();
    let paths: Vec<String> = src.entries().into_iter().map(|e| e.path).collect();
    assert!(!paths.iter().any(|p| {
        p.contains("__MACOSX")
            || std::path::Path::new(p)
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n.starts_with("._"))
    }));
    assert!(paths.iter().any(|p| p == "assets/minecraft/textures/item/diamond.png"));
}

#[test]
fn target_264_snapshots_and_min_format_only_supported() {
    let p1 = TargetProfiles::get("26.4-snapshot-1").unwrap();
    let p2 = TargetProfiles::get("26.4-snapshot-2").unwrap();
    let p3 = TargetProfiles::get("26.4").unwrap();
    assert_eq!(p1.pack_format, 98);
    assert_eq!(p2.pack_format, 99);
    assert_eq!(p3.pack_format, 100);

    let parsed = mcmeta::parse(
        Some(r#"{"pack":{"description":"new","min_format":[75,0],"max_format":75}}"#),
        p3,
    );
    assert!(parsed.present);
    assert_eq!(parsed.source_pack_format, Some(75));

    let dir = tempdir().unwrap();
    let src_zip = common::write_temp_zip(
        dir.path(),
        "minfmt.zip",
        &[(
            "pack.mcmeta",
            br#"{"pack":{"description":"minfmt","min_format":[75,0],"max_format":75}}"#,
        )],
    );
    let ct = CancellationToken::new();
    let analysis = ConversionEngine::analyze(&src_zip, &ct).unwrap();
    assert!(analysis.has_min_format_only);
    assert_eq!(analysis.source_pack_format, Some(75));

    let out_zip = dir.path().join("out264.zip");
    let res = ConversionEngine::convert(
        &ConvertOptions {
            input_path: src_zip.to_string_lossy().into_owned(),
            output_path: Some(out_zip.to_string_lossy().into_owned()),
            target: "26.4".to_string(),
            ..Default::default()
        },
        None,
        &ct,
    )
    .unwrap();
    assert!(res.verification.passed);
    let out_meta = common::parse_json(&common::read_entry(&out_zip, "pack.mcmeta"));
    assert_eq!(out_meta["pack"]["min_format"][0].as_i64(), Some(100));
    assert_eq!(out_meta["pack"]["max_format"].as_i64(), Some(100));
}

#[test]
fn downgrade_native_items_and_components_and_moon_to_1201_passes_verify() {
    let moon_names = [
        "full_moon",
        "waning_gibbous",
        "third_quarter",
        "waning_crescent",
        "new_moon",
        "waxing_crescent",
        "first_quarter",
        "waxing_gibbous",
    ];
    let item_def = br#"{
      "model": {
        "type": "minecraft:select",
        "property": "minecraft:display_context",
        "cases": [
          {
            "when": "gui",
            "model": {
              "type": "minecraft:condition",
              "property": "minecraft:component",
              "predicate": "minecraft:custom_model_data",
              "value": 9,
              "on_true": { "type": "minecraft:model", "model": "custom:item/gui_sword" },
              "on_false": { "type": "minecraft:model", "model": "minecraft:item/diamond_sword" }
            }
          }
        ],
        "fallback": { "type": "minecraft:model", "model": "minecraft:item/diamond_sword" }
      }
    }"#;
    let gui_sword_tex = solid_png(16, 16, 255, 64, 64);
    let moon_tex = solid_png(16, 16, 200, 200, 220);

    let mut owned_entries: Vec<(String, Vec<u8>)> = vec![
        ("pack.mcmeta".into(), br#"{"pack":{"description":"modern","pack_format":46}}"#.to_vec()),
        ("assets/minecraft/items/diamond_sword.json".into(), item_def.to_vec()),
        (
            "assets/custom/models/item/gui_sword.json".into(),
            br#"{"parent":"minecraft:item/generated","textures":{"layer0":"custom:item/gui_sword"}}"#.to_vec(),
        ),
        ("assets/custom/textures/item/gui_sword.png".into(), gui_sword_tex),
        (
            "assets/minecraft/optifine/cit/test_cmd.properties".into(),
            b"type=item\nitems=276\ncomponents.custom_model_data=7\nmodel=custom:item/gui_sword\n".to_vec(),
        ),
    ];
    for mn in moon_names {
        owned_entries.push((
            format!("assets/minecraft/textures/environment/celestial/moon/{mn}.png"),
            moon_tex.clone(),
        ));
    }
    let refs: Vec<(&str, &[u8])> = owned_entries
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();

    let dir = tempdir().unwrap();
    let src_zip = common::write_temp_zip(dir.path(), "modern-downgrade.zip", &refs);
    let out_zip = dir.path().join("downgraded-1201.zip");
    let res = ConversionEngine::convert(
        &ConvertOptions {
            input_path: src_zip.to_string_lossy().into_owned(),
            output_path: Some(out_zip.to_string_lossy().into_owned()),
            target: "1.20.1".to_string(),
            keep_optifine_cit: true,
            ..Default::default()
        },
        None,
        &CancellationToken::new(),
    )
    .unwrap();

    assert!(res.verification.passed, "{}", common::dump_verification(&res.verification));
    let out_entries = common::entries(&out_zip);
    assert!(!out_entries.contains(&"assets/minecraft/items/diamond_sword.json".to_string()));
    assert!(out_entries.contains(&"assets/minecraft/textures/environment/moon_phases.png".to_string()));
    assert!(
        out_entries
            .iter()
            .any(|p| p.starts_with("assets/minecraft/optifine/cit/rpc_downgrade/"))
    );
    let legacy_cit = String::from_utf8(common::read_entry(
        &out_zip,
        "assets/minecraft/optifine/cit/test_cmd.properties",
    ))
    .unwrap();
    assert!(legacy_cit.contains("nbt.CustomModelData=7"));
    assert!(legacy_cit.contains("items=minecraft:diamond_sword"));
}

#[test]
fn downgrade_12110_to_189_flattens_models_boats_and_poses() {
    let mut boat_img = RgbaImage::new(128, 64).unwrap();
    boat_img.set_pixel(20, 20, 120, 80, 40, 255);
    let boat_bytes = boat_img.to_png_bytes(false);
    let blade = br##"{
      "parent": "minecraft:item/handheld",
      "textures": { "layer0": "minecraft:item/diamond_sword" },
      "elements": [{"from":[0,0,7.5],"to":[16,16,8.5],"faces":{"north":{"texture":"#layer0"}}}],
      "display": {
        "firstperson_righthand": {"rotation":[0,-90,25],"translation":[1,3,0],"scale":[0.7,0.7,0.7]},
        "thirdperson_righthand": {"rotation":[0,-90,55],"translation":[0,4,1],"scale":[0.9,0.9,0.9]}
      }
    }"##;

    let dir = tempdir().unwrap();
    let src_zip = common::write_temp_zip(
        dir.path(),
        "to189.zip",
        &[
            ("pack.mcmeta", br#"{"pack":{"description":"from121","pack_format":34}}"#),
            ("assets/minecraft/textures/entity/boat/oak.png", &boat_bytes),
            ("assets/minecraft/models/item/fancy_blade.json", blade),
        ],
    );
    let out_zip = dir.path().join("out189.zip");
    let res = ConversionEngine::convert(
        &ConvertOptions {
            input_path: src_zip.to_string_lossy().into_owned(),
            output_path: Some(out_zip.to_string_lossy().into_owned()),
            target: "1.8.9".to_string(),
            ..Default::default()
        },
        None,
        &CancellationToken::new(),
    )
    .unwrap();

    assert!(res.verification.passed, "{}", common::dump_verification(&res.verification));
    let entries = common::entries(&out_zip);
    assert!(entries.contains(&"assets/minecraft/textures/entity/boat.png".to_string()));
    let model = common::parse_json(&common::read_entry(
        &out_zip,
        "assets/minecraft/models/item/fancy_blade.json",
    ));
    assert!(model.get("parent").is_none());
    assert!(model["display"].get("firstperson").is_some());
    assert!(model["display"].get("thirdperson").is_some());
    assert_eq!(
        model["textures"]["layer0"].as_str(),
        Some("minecraft:items/diamond_sword")
    );
}

#[test]
fn sky_migration_optifine_fsb_nuit_roundtrip_and_missing_retire_and_preview() {
    let mut atlas = RgbaImage::new(24, 16).unwrap();
    let face_colors = [
        (255, 0, 0),
        (0, 255, 0),
        (0, 0, 255),
        (255, 255, 0),
        (0, 255, 255),
        (255, 0, 255),
    ];
    for (idx, &(r, g, b)) in face_colors.iter().enumerate() {
        let fx = (idx % 3) * 8;
        let fy = (idx / 3) * 8;
        for y in 0..8 {
            for x in 0..8 {
                atlas.set_pixel(fx + x, fy + y, r, g, b, 255);
            }
        }
    }

    let remapped_to_nuit = sky::remap_atlas(&atlas, AtlasLayout::Optifine, AtlasLayout::Nuit, true);
    let remapped_back = sky::remap_atlas(&remapped_to_nuit, AtlasLayout::Nuit, AtlasLayout::Optifine, true);
    assert_eq!(atlas.pixels, remapped_back.pixels);

    let dir = tempdir().unwrap();
    let atlas_bytes = atlas.to_png_bytes(false);
    let src_zip = common::write_temp_zip(
        dir.path(),
        "sky-pack.zip",
        &[
            ("pack.mcmeta", br#"{"pack":{"description":"sky","pack_format":15}}"#),
            (
                "assets/minecraft/optifine/sky/world0/sky1.properties",
                b"source=./sky1.png\nstartFadeIn=05:00\nendFadeIn=06:00\nstartFadeOut=18:00\nendFadeOut=19:00\nblend=add\n",
            ),
            ("assets/minecraft/optifine/sky/world0/sky1.png", &atlas_bytes),
            (
                "assets/minecraft/optifine/sky/world0/sky2.properties",
                b"source=./missing_sky.png\nblend=alpha\n",
            ),
        ],
    );

    let src = PackSourceFactory::open(&src_zip).unwrap();
    let ws = PackWorkspace::new(Some(src.as_ref()), None, None, None, None, false);
    let prev = sky::build_preview(&ws).unwrap();
    assert_eq!(prev.image.width, 32);
    assert_eq!(prev.image.height, 8);
    drop(ws);
    drop(src);

    let nuit_zip = dir.path().join("sky-nuit.zip");
    let res = ConversionEngine::convert(
        &ConvertOptions {
            input_path: src_zip.to_string_lossy().into_owned(),
            output_path: Some(nuit_zip.to_string_lossy().into_owned()),
            target: "26.1".to_string(),
            sky_runtime: SkyTargetRuntime::Nuit,
            ..Default::default()
        },
        None,
        &CancellationToken::new(),
    )
    .unwrap();
    assert!(res.verification.passed);
    let entries = common::entries(&nuit_zip);
    assert!(entries.iter().any(|p| p.starts_with("assets/nuit/sky/")));
    assert!(!entries.iter().any(|p| p.ends_with("sky2.properties")));
    assert!(
        res.report
            .warnings
            .iter()
            .any(|w| w.contains("missing_sky") || w.contains("sky2"))
    );
}

#[test]
fn model_integrity_repairs_broken_parent_slots_and_blocks_atlas() {
    let mut ws = PackWorkspace::new(None, None, None, None, None, false);
    let cube = serde_json::from_str(
        r##"{
          "parent": "custom:block/broken_parent",
          "textures": { "side": "custom:misc/my_plank" },
          "elements": [{"from":[0,0,0],"to":[16,16,16],"faces":{"north":{"texture":"#side"}}}]
        }"##,
    )
    .unwrap();
    ws.write_json("assets/minecraft/models/item/custom_cube.json", &cube, true, false);
    ws.write_bytes(
        "assets/custom/textures/misc/my_plank.png",
        solid_png(16, 16, 180, 120, 60),
        false,
    );

    let mut warnings = Vec::new();
    let fixed_count = model_integrity::repair_integrity(
        &mut ws,
        TargetProfiles::get("1.21.10").unwrap(),
        &mut warnings,
        &CancellationToken::new(),
    );
    assert!(fixed_count > 0);
    let repaired = ws
        .try_parse_json("assets/minecraft/models/item/custom_cube.json")
        .unwrap();
    assert!(repaired.get("parent").is_none());
    assert!(ws.exists("assets/minecraft/atlases/blocks.json"));
}

#[test]
fn auto_netherite_synthesizes_armor_and_optional_sword() {
    let dir = tempdir().unwrap();
    let diamond_tex = solid_png(16, 16, 90, 230, 220);
    let src_zip = common::write_temp_zip(
        dir.path(),
        "netherite.zip",
        &[
            ("pack.mcmeta", br#"{"pack":{"description":"pvp","pack_format":15}}"#),
            ("assets/minecraft/textures/item/diamond_pickaxe.png", &diamond_tex),
            ("assets/minecraft/textures/item/diamond_sword.png", &diamond_tex),
            ("assets/minecraft/textures/item/diamond_chestplate.png", &diamond_tex),
        ],
    );

    let out_zip = dir.path().join("netherite-out.zip");
    let res = ConversionEngine::convert(
        &ConvertOptions {
            input_path: src_zip.to_string_lossy().into_owned(),
            output_path: Some(out_zip.to_string_lossy().into_owned()),
            target: "1.21.10".to_string(),
            auto_netherite: true,
            auto_netherite_sword: true,
            ..Default::default()
        },
        None,
        &CancellationToken::new(),
    )
    .unwrap();

    assert!(res.verification.passed);
    let entries = common::entries(&out_zip);
    assert!(entries.contains(&"assets/minecraft/textures/item/netherite_pickaxe.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/item/netherite_sword.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/item/netherite_chestplate.png".to_string()));
}

#[test]
fn glint_and_lines_custom_and_rainbow_pass_12110_and_warn_below_117() {
    let dir = tempdir().unwrap();
    let out_modern = dir.path().join("glint-lines.zip");
    let res = overlay_builder::build(
        &OverlayPackOptions {
            output_path: out_modern.to_string_lossy().into_owned(),
            target: "1.21.10".to_string(),
            glint: Some(GlintCustomOptions {
                rainbow: true,
                ..Default::default()
            }),
            lines: Some(LineCustomOptions {
                fishing_color_hex: Some("#00FFCC".to_string()),
                outline_color_hex: Some("#FF4466".to_string()),
                fishing_rainbow: true,
                outline_rainbow: false,
                fishing_width: Some(2.5),
                outline_width: Some(3.0),
            }),
            ..Default::default()
        },
        None,
        &CancellationToken::new(),
    )
    .unwrap();

    assert!(res.verification.passed, "{}", common::dump_verification(&res.verification));
    let vsh = String::from_utf8(common::read_entry(
        &out_modern,
        "assets/minecraft/shaders/core/rendertype_lines.vsh",
    ))
    .unwrap();
    assert!(vsh.starts_with("#version 330"));
    assert!(vsh.contains("rpc_line_color"));
    assert!(vsh.contains("rpc_line_width"));
    assert!(PackWriter::has_entry(
        &out_modern,
        "assets/minecraft/textures/misc/enchanted_glint_item.png"
    ));

    let mut ws_legacy = PackWorkspace::new(None, None, None, None, None, false);
    let mut leg_warnings = Vec::new();
    glint_and_line::apply_lines(
        &mut ws_legacy,
        TargetProfiles::get("1.16.5").unwrap(),
        Some(&LineCustomOptions {
            fishing_color_hex: Some("#FFFFFF".to_string()),
            ..Default::default()
        }),
        false,
        &mut leg_warnings,
    );
    assert!(leg_warnings.iter().any(|w| w.contains("1.17")));
    assert!(ws_legacy.exists("rpc/line-colors.json"));
}

#[test]
fn crosshair_builtins_generator_rainbow_and_attack_indicator() {
    assert_eq!(crosshair::builtin_presets().len(), 33);
    let generated = crosshair::generate(&CrosshairGeneratorSpec {
        style: CrosshairStyle::Ring,
        length: 5,
        thickness: 1,
        gap: 1,
        outline: true,
        color_hex: "#FF00FF".to_string(),
    });
    assert_eq!((generated.width, generated.height), (15, 15));

    let dir = tempdir().unwrap();
    let ct = CancellationToken::new();
    let out_zip = dir.path().join("crosshair-pvp.zip");
    let res = overlay_builder::build(
        &OverlayPackOptions {
            output_path: out_zip.to_string_lossy().into_owned(),
            target: "1.21.10".to_string(),
            crosshair: Some(CrosshairCustomOptions {
                builtin_id: Some(crosshair::builtin_presets()[1].id.clone()),
                rainbow: true,
                attack_indicator: Some(false),
                ..Default::default()
            }),
            ..Default::default()
        },
        None,
        &ct,
    )
    .unwrap();

    assert!(res.verification.passed);
    assert!(PackWriter::has_entry(
        &out_zip,
        "assets/minecraft/textures/gui/sprites/hud/crosshair.png"
    ));
    assert!(PackWriter::has_entry(
        &out_zip,
        "assets/minecraft/textures/gui/sprites/hud/crosshair.png.mcmeta"
    ));
    assert!(PackWriter::has_entry(
        &out_zip,
        "assets/minecraft/textures/gui/sprites/hud/crosshair_attack_indicator_full.png"
    ));

    let out_legacy = dir.path().join("crosshair-leg.zip");
    let leg_res = overlay_builder::build(
        &OverlayPackOptions {
            output_path: out_legacy.to_string_lossy().into_owned(),
            target: "1.8.9".to_string(),
            crosshair: Some(CrosshairCustomOptions {
                generator: Some(CrosshairGeneratorSpec {
                    style: CrosshairStyle::Diamond,
                    ..Default::default()
                }),
                rainbow: true,
                ..Default::default()
            }),
            ..Default::default()
        },
        None,
        &ct,
    )
    .unwrap();
    assert!(leg_res.verification.passed);
    assert!(PackWriter::has_entry(
        &out_legacy,
        "assets/minecraft/textures/gui/icons.png"
    ));
    assert!(PackWriter::has_entry(
        &out_legacy,
        "assets/minecraft/optifine/anim/rpc_rainbow/crosshair.properties"
    ));
}

#[test]
fn builtin_hud_all_7_features_modern_12110_and_legacy_1201() {
    let dir = tempdir().unwrap();
    let ct = CancellationToken::new();
    let hud = BuiltinHudOptions {
        sharpness: true,
        golden_durability: true,
        bow_enchantments: true,
        armor_protection: true,
        highlight_names: true,
        highlight_bg_color_hex: Some("#FF88CC".to_string()),
        clear_tooltips: true,
        rainbow_outline: true,
    };

    let modern_zip = dir.path().join("hud-modern.zip");
    let res_mod = overlay_builder::build(
        &OverlayPackOptions {
            output_path: modern_zip.to_string_lossy().into_owned(),
            target: "1.21.10".to_string(),
            builtin_hud: Some(hud),
            ..Default::default()
        },
        None,
        &ct,
    )
    .unwrap();
    assert!(res_mod.verification.passed, "{}", common::dump_verification(&res_mod.verification));
    assert!(PackWriter::has_entry(&modern_zip, "assets/minecraft/items/diamond_sword.json"));
    assert!(PackWriter::has_entry(&modern_zip, "assets/minecraft/items/golden_sword.json"));
    assert!(PackWriter::has_entry(&modern_zip, "assets/minecraft/shaders/core/rendertype_text.vsh"));
    assert!(PackWriter::has_entry(&modern_zip, "assets/minecraft/shaders/core/gui.vsh"));
    assert!(PackWriter::has_entry(&modern_zip, "assets/minecraft/shaders/core/rendertype_lines.vsh"));

    let (dur_img, _, _) = RgbaImage::try_decode(&common::read_entry(
        &modern_zip,
        "assets/swordhud/textures/item/dur/1.png",
    ))
    .unwrap();
    let mut top_has_pixels = false;
    for y in 0..11 {
        for x in 0..dur_img.width {
            if dur_img.get_pixel(x, y).3 > 0 {
                top_has_pixels = true;
            }
        }
    }
    assert!(!top_has_pixels);

    let legacy_zip = dir.path().join("hud-1201.zip");
    let res_leg = overlay_builder::build(
        &OverlayPackOptions {
            output_path: legacy_zip.to_string_lossy().into_owned(),
            target: "1.20.1".to_string(),
            builtin_hud: Some(BuiltinHudOptions {
                sharpness: true,
                golden_durability: true,
                ..Default::default()
            }),
            ..Default::default()
        },
        None,
        &ct,
    )
    .unwrap();
    assert!(res_leg.verification.passed);
    assert!(
        common::entries(&legacy_zip)
            .iter()
            .any(|p| p.starts_with("assets/minecraft/optifine/cit/rpc_downgrade/"))
    );
}

#[test]
fn custom_item_rules_rich_description_and_icon_pass_verify() {
    let dir = tempdir().unwrap();
    let out_zip = dir.path().join("custom-items.zip");
    let icon_path = dir.path().join("raw-icon.png");
    fs::write(&icon_path, solid_png(64, 32, 80, 190, 255)).unwrap();

    let res = overlay_builder::build(
        &OverlayPackOptions {
            output_path: out_zip.to_string_lossy().into_owned(),
            target: "1.21.10".to_string(),
            description: Some("§bAqua &#FF5500CustomPack".to_string()),
            icon_path: Some(icon_path.to_string_lossy().into_owned()),
            custom_items: Some(vec![CustomItemRule {
                item_id: "minecraft:diamond_sword".to_string(),
                hand_scale: Some(1.5),
                gui_scale: Some(1.2),
                outline_color_hex: Some("#FF0000".to_string()),
                rainbow_outline: true,
                custom_display_name: Some("星辰长剑".to_string()),
            }]),
            ..Default::default()
        },
        None,
        &CancellationToken::new(),
    )
    .unwrap();

    assert!(res.verification.passed, "{}", common::dump_verification(&res.verification));
    let mcmeta_json = common::parse_json(&common::read_entry(&out_zip, "pack.mcmeta"));
    assert!(mcmeta_json["pack"]["description"]["extra"].is_array());

    let (out_icon, _, _) = RgbaImage::try_decode(&common::read_entry(&out_zip, "pack.png")).unwrap();
    assert_eq!((out_icon.width, out_icon.height), (128, 128));

    let lang = common::parse_json(&common::read_entry(
        &out_zip,
        "assets/minecraft/lang/zh_cn.json",
    ));
    assert_eq!(lang["item.minecraft.diamond_sword"].as_str(), Some("星辰长剑"));
}

#[test]
fn via_compat_items_and_sounds_on_1201_passes_verify() {
    let dir = tempdir().unwrap();
    let out_zip = dir.path().join("via-1201.zip");
    let res = overlay_builder::build(
        &OverlayPackOptions {
            output_path: out_zip.to_string_lossy().into_owned(),
            target: "1.20.1".to_string(),
            enable_via_items: true,
            enable_via_sounds: true,
            ..Default::default()
        },
        None,
        &CancellationToken::new(),
    )
    .unwrap();

    assert!(res.verification.passed, "{}", common::dump_verification(&res.verification));
    let entries = common::entries(&out_zip);
    assert!(entries.iter().any(|p| p.starts_with("assets/minecraft/optifine/cit/rpc_via/")));
    assert!(entries.iter().any(|p| p.starts_with("assets/minecraft/overrides/item/")));
    assert!(entries.iter().any(|p| p.starts_with("assets/rpc/models/via/minecraft/")));
    assert!(entries.contains(&"assets/minecraft/sounds.json".to_string()));
    assert!(entries.contains(&"assets/rpc/sounds.json".to_string()));
    assert!(entries.iter().any(|p| p.ends_with(".ogg")));
    assert!(entries.contains(&"rpc/via-bridge/manifest.json".to_string()));
    assert!(entries.contains(&"rpc/via-bridge/audio.json".to_string()));
}

#[test]
fn client_audio_nbt_reader_writer_updates_official_chinese_names() {
    let mut jar_compound = HashMap::new();
    let mut item_names = HashMap::new();
    item_names.insert("300".to_string(), NbtTag::String("1.21 Mace".to_string()));
    item_names.insert("301".to_string(), NbtTag::String("Wind Charge".to_string()));
    jar_compound.insert("itemnames".to_string(), NbtTag::Compound(item_names));

    let mut ench_names = HashMap::new();
    ench_names.insert("40".to_string(), NbtTag::String("1.21 Wind Burst".to_string()));
    ench_names.insert("41".to_string(), NbtTag::String("Density".to_string()));
    ench_names.insert("42".to_string(), NbtTag::String("Breach".to_string()));
    jar_compound.insert("enchantmentnames".to_string(), NbtTag::Compound(ench_names));

    let mut user_compound = HashMap::new();
    let count = client_audio::apply_official_chinese_names(&mut user_compound, &jar_compound);
    assert_eq!(count, 5);

    let bytes = client_audio::write_nbt_compound(&user_compound);
    let round_trip = client_audio::read_nbt_compound(&bytes).unwrap();
    let NbtTag::Compound(ref items) = round_trip["itemnames"] else {
        panic!("expected compound");
    };
    let NbtTag::Compound(ref enchs) = round_trip["enchantmentnames"] else {
        panic!("expected compound");
    };
    assert!(matches!(&items["300"], NbtTag::String(s) if s == "重锤"));
    assert!(matches!(&items["301"], NbtTag::String(s) if s == "风弹"));
    assert!(matches!(&enchs["40"], NbtTag::String(s) if s == "风爆"));
    assert!(matches!(&enchs["41"], NbtTag::String(s) if s == "致密"));
    assert!(matches!(&enchs["42"], NbtTag::String(s) if s == "破甲"));
}

#[test]
fn same_path_input_equals_output_overwrites_without_lock_error() {
    let dir = tempdir().unwrap();
    let diamond = solid_png(16, 16, 0, 200, 255);
    let pack_path = common::write_temp_zip(
        dir.path(),
        "inplace.zip",
        &[
            ("pack.mcmeta", br#"{"pack":{"description":"inplace","pack_format":15}}"#),
            ("assets/minecraft/textures/item/diamond.png", &diamond),
        ],
    );

    let res = ConversionEngine::convert(
        &ConvertOptions {
            input_path: pack_path.to_string_lossy().into_owned(),
            output_path: Some(pack_path.to_string_lossy().into_owned()),
            target: "1.21.10".to_string(),
            ..Default::default()
        },
        None,
        &CancellationToken::new(),
    )
    .unwrap();

    assert!(res.verification.passed);
    let meta = common::parse_json(&common::read_entry(&pack_path, "pack.mcmeta"));
    assert_eq!(meta["pack"]["min_format"][0].as_i64(), Some(69));
}
