mod common;

use std::fs;
use std::sync::OnceLock;
use tempfile::TempDir;

use rpc_core::resources::PackAssetCatalog;
use rpc_core::target_profile::TargetProfiles;
use rpc_core::{CancellationToken, ConversionEngine, ConvertOptions};

fn matrix_pack_path() -> &'static std::path::Path {
    static PATH: OnceLock<(TempDir, std::path::PathBuf)> = OnceLock::new();
    &PATH
        .get_or_init(|| {
            let dir = tempfile::tempdir().unwrap();
            let old_shaders = PackAssetCatalog::vanilla_shaders_old();
            let text_see_through = String::from_utf8(
                old_shaders["assets/minecraft/shaders/core/rendertype_text_see_through.fsh"].clone(),
            )
            .unwrap()
            .replace("discard;", "discard; /* custom */");

            let p = common::write_temp_zip(
                dir.path(),
                "rpc-matrix-src.zip",
                &[
                    ("pack.mcmeta", br#"{"pack":{"description":"matrix","pack_format":15}}"#),
                    (
                        "assets/minecraft/optifine/cit/item/diamond/diamond_1.properties",
                        b"items=diamond\nstackSize=1\nmodel=diamond_1.json\n",
                    ),
                    (
                        "assets/minecraft/optifine/cit/item/diamond/diamond_1.json",
                        br#"{"display":{"ground":{"scale":[3,3,3],"translation":[0,2,0]}},"parent":"item/generated","textures":{"layer0":"./diamond_1"}}"#,
                    ),
                    ("assets/minecraft/optifine/cit/item/diamond/diamond_1.png", &[1, 2, 3]),
                    (
                        "assets/minecraft/models/item/compass.json",
                        br#"{"parent":"item/compass/compass_item","textures":{"layer0":"item/compass_16"},"overrides":[{"predicate":{"angle":0},"model":"item/compass"},{"predicate":{"angle":0.01563},"model":"item/compass_17"}]}"#,
                    ),
                    (
                        "assets/minecraft/models/item/compass/compass_item.json",
                        br#"{"parent":"item/generated","textures":{"layer0":"item/compass_16"}}"#,
                    ),
                    (
                        "assets/minecraft/models/item/overridden.json",
                        br#"{"parent":"item/generated","textures":{"layer0":"item/overridden"},"overrides":[{"predicate":{"custom_model_data":1},"model":"item/overridden_alt"}]}"#,
                    ),
                    (
                        "assets/minecraft/font/default.json",
                        "{\"providers\":[{\"type\":\"space\",\"advances\":{\"❤\":35}}]}".as_bytes(),
                    ),
                    (
                        "assets/minecraft/shaders/core/rendertype_crumbling.json",
                        &old_shaders["assets/minecraft/shaders/core/rendertype_crumbling.json"],
                    ),
                    (
                        "assets/minecraft/shaders/core/rendertype_crumbling.vsh",
                        &old_shaders["assets/minecraft/shaders/core/rendertype_crumbling.vsh"],
                    ),
                    (
                        "assets/minecraft/shaders/core/rendertype_crumbling.fsh",
                        &old_shaders["assets/minecraft/shaders/core/rendertype_crumbling.fsh"],
                    ),
                    (
                        "assets/minecraft/shaders/core/rendertype_entity_translucent_cull.vsh",
                        &old_shaders["assets/minecraft/shaders/core/rendertype_entity_translucent_cull.vsh"],
                    ),
                    (
                        "assets/minecraft/shaders/core/rendertype_text_see_through.fsh",
                        text_see_through.as_bytes(),
                    ),
                    (
                        "assets/minecraft/models/block/grass.json",
                        br#"{"parent":"block/tinted_cross","textures":{"cross":"block/grass"}}"#,
                    ),
                    (
                        "assets/minecraft/blockstates/grass.json",
                        br#"{"variants":{"":{"model":"block/grass"}}}"#,
                    ),
                    ("assets/minecraft/textures/block/grass.png", &[4, 5, 6]),
                    ("assets/minecraft/textures/trims/color_palettes/amethyst.png", &[7, 8, 9]),
                ],
            );
            (dir, p)
        })
        .1
}

#[test]
fn version_matrix_all_generations_match_profile_switches() {
    let out_dir = tempfile::tempdir().unwrap();
    let src_path = matrix_pack_path().to_string_lossy().into_owned();

    for profile in TargetProfiles::all() {
        let version = &profile.id;
        let out_path = out_dir.path().join(format!("matrix-{version}.zip"));
        let opts = ConvertOptions {
            input_path: src_path.clone(),
            output_path: Some(out_path.to_string_lossy().into_owned()),
            target: version.clone(),
            prefix: Some("mx".to_string()),
            ..Default::default()
        };
        let result = ConversionEngine::convert(&opts, None, &CancellationToken::new()).unwrap();
        let entries = common::entries(&out_path);

        let mut failures: Vec<String> = Vec::new();
        let mut check = |cond: bool, what: String| {
            if !cond {
                failures.push(what);
            }
        };

        // 1. pack.mcmeta
        let mcmeta_bytes = common::read_entry(&out_path, "pack.mcmeta");
        let mcmeta_json = common::parse_json(&mcmeta_bytes);
        let pack = mcmeta_json["pack"].as_object().unwrap();
        if profile.use_min_max_format() {
            check(!pack.contains_key("pack_format"), format!("{version}: 新体系不应保留 pack_format"));
            let min = pack.get("min_format").and_then(|v| v.as_array());
            check(
                min.is_some_and(|a| {
                    a.len() >= 2
                        && a[0].as_i64() == Some(profile.pack_format as i64)
                        && a[1].as_i64() == Some(profile.format_minor as i64)
                }),
                format!(
                    "{version}: min_format 应为 [{},{}]",
                    profile.pack_format, profile.format_minor
                ),
            );
            check(
                pack.get("max_format").and_then(|v| v.as_i64()) == Some(profile.pack_format as i64),
                format!("{version}: max_format 应为 {}", profile.pack_format),
            );
        } else {
            check(
                pack.get("pack_format").and_then(|v| v.as_i64()) == Some(profile.pack_format as i64),
                format!("{version}: pack_format 应为 {}", profile.pack_format),
            );
            check(
                !pack.contains_key("min_format") && !pack.contains_key("max_format"),
                format!("{version}: 旧体系不应有 min/max_format"),
            );
        }
        check(
            pack.get("description").and_then(|v| v.as_str()) == Some("matrix"),
            format!("{version}: description 应原样保留"),
        );
        check(
            !mcmeta_bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
            format!("{version}: mcmeta 不应有 BOM"),
        );

        // 2. 物品模型（CIT / overrides）
        if profile.use_item_definitions {
            check(
                entries.iter().any(|p| p == "assets/minecraft/items/diamond.json"),
                format!("{version}: 应生成 items/diamond.json"),
            );
            check(
                entries.iter().any(|p| p == "assets/minecraft/items/compass.json"),
                format!("{version}: 应生成 items/compass.json"),
            );
            check(
                entries.iter().any(|p| p == "assets/minecraft/items/overridden.json"),
                format!("{version}: 应生成 items/overridden.json"),
            );
            check(
                !entries.iter().any(|p| p.contains("/optifine/cit/")),
                format!("{version}: CIT 应删除"),
            );
            check(
                !entries.iter().any(|p| p == "assets/minecraft/models/item/compass.json"),
                format!("{version}: 旧 compass 包装模型应删除"),
            );
            check(
                entries.iter().any(|p| p == "assets/minecraft/models/item/mx/diamond/1.json"),
                format!("{version}: CIT 变体模型应搬迁到 mx 前缀下"),
            );
            let azhe_item = common::parse_json(&common::read_entry(&out_path, "assets/minecraft/items/diamond.json"));
            check(
                azhe_item["model"]["normalize"].as_bool() == Some(false),
                format!("{version}: count dispatch 必须 normalize:false（坑 1）"),
            );
        } else {
            check(
                entries.iter().any(|p| p.contains("/optifine/cit/")),
                format!("{version}: 旧体系 CIT 应保留"),
            );
            check(
                entries.iter().any(|p| p == "assets/minecraft/models/item/compass.json"),
                format!("{version}: 旧体系 overrides 模型应原样保留"),
            );
            check(
                !entries.iter().any(|p| p.contains("/items/")),
                format!("{version}: 旧体系不应生成 items 定义"),
            );
            check(
                !entries.iter().any(|p| p.contains("/models/item/mx/")),
                format!("{version}: 旧体系不应搬迁变体"),
            );
        }

        // 3. 字体
        let font = String::from_utf8(common::read_entry(&out_path, "assets/minecraft/font/default.json")).unwrap();
        if profile.use_font_reference {
            check(
                font.contains("\"minecraft:include/space\""),
                format!("{version}: 字体应前置 reference providers"),
            );
            check(
                font.contains('❤'),
                format!("{version}: 原有 space provider 应保留（字节级插入）"),
            );
        } else {
            check(
                !font.contains("minecraft:include/"),
                format!("{version}: 旧体系不应插入 reference providers"),
            );
            check(font.contains('❤'), format!("{version}: 字体内容应原样保留"));
        }

        // 4. 着色器
        let has_program_json = entries
            .iter()
            .any(|p| p == "assets/minecraft/shaders/core/rendertype_crumbling.json");
        check(
            has_program_json != profile.remove_shader_program_json,
            format!("{version}: program json 保留状态不符（阈值 1.21.5）"),
        );

        if !profile.new_shader_system {
            let crumbling = String::from_utf8(common::read_entry(
                &out_path,
                "assets/minecraft/shaders/core/rendertype_crumbling.vsh",
            ))
            .unwrap();
            check(
                crumbling.starts_with("#version 150"),
                format!("{version}: 旧体系 GLSL 应原样保留（#version 150）"),
            );
            check(
                entries.iter().any(|p| p == "assets/minecraft/shaders/core/rendertype_entity_translucent_cull.vsh"),
                format!("{version}: 旧体系不应改名 item_entity shader"),
            );
            check(
                entries.iter().any(|p| p == "assets/minecraft/shaders/core/rendertype_text_see_through.fsh"),
                format!("{version}: 旧体系自定义 shader 应原样保留"),
            );
        } else {
            let crumb_path = entries
                .iter()
                .find(|p| p.ends_with("shaders/core/rendertype_crumbling.vsh"))
                .cloned();
            check(crumb_path.is_some(), format!("{version}: crumbling GLSL 应对齐输出"));
            if let Some(cp) = crumb_path {
                let crumb = common::read_entry(&out_path, &cp);
                let baseline_map = PackAssetCatalog::vanilla_shaders_for_baseline(&profile.shader_baseline);
                check(
                    crumb == baseline_map["assets/minecraft/shaders/core/rendertype_crumbling.vsh"],
                    format!("{version}: crumbling 应与基准 {} 官方字节一致", profile.shader_baseline),
                );
                check(
                    String::from_utf8(crumb).unwrap().starts_with("#version 330"),
                    format!("{version}: 新体系应 #version 330"),
                );
            }

            let new_name = profile
                .shader_renames
                .get("rendertype_entity_translucent_cull")
                .map(String::as_str)
                .unwrap_or("rendertype_entity_translucent_cull");
            check(
                entries.iter().any(|p| p.ends_with(&format!("shaders/core/{new_name}.vsh"))),
                format!("{version}: item_entity shader 应改名输出为 {new_name}.vsh"),
            );
            check(
                !entries
                    .iter()
                    .any(|p| p.contains("rendertype_entity_translucent_cull") && !p.contains(new_name)),
                format!("{version}: 旧程序名不应残留"),
            );

            let text_see_through_kept = entries
                .iter()
                .any(|p| p == "assets/minecraft/shaders/core/rendertype_text_see_through.fsh");
            check(
                text_see_through_kept == (profile.shader_baseline == "1.21.10" || profile.shader_baseline == "1.21.11"),
                format!("{version}: 自定义 text_see_through 状态不符"),
            );
        }

        // 5. grass ID 改名
        let grass_model_name = if profile.rename_grass_to_short_grass {
            "short_grass.json"
        } else {
            "grass.json"
        };
        let other_grass_name = if profile.rename_grass_to_short_grass {
            "grass.json"
        } else {
            "short_grass.json"
        };
        check(
            entries.iter().any(|p| p == &format!("assets/minecraft/models/block/{grass_model_name}")),
            format!("{version}: grass 模型文件应改名为 {grass_model_name}"),
        );
        check(
            !entries.iter().any(|p| p == &format!("assets/minecraft/models/block/{other_grass_name}")),
            format!("{version}: 旧 grass 文件名不应残留"),
        );
        let blockstate = String::from_utf8(common::read_entry(
            &out_path,
            "assets/minecraft/blockstates/grass.json",
        ))
        .unwrap();
        let expected_bs_frag = if profile.rename_grass_to_short_grass {
            "block/short_grass"
        } else {
            "\"block/grass\""
        };
        check(
            blockstate.contains(expected_bs_frag),
            format!("{version}: blockstate 引用应随版本改名"),
        );

        // 6. trim 调色板路径
        if profile.moves_trim_palettes {
            check(
                entries.iter().any(|p| p == "assets/minecraft/textures/palettes/trim/amethyst.png"),
                format!("{version}: 26.3 应移动 trim 调色板"),
            );
            check(
                !entries.iter().any(|p| p.contains("trims/color_palettes")),
                format!("{version}: 旧调色板路径不应残留"),
            );
        } else {
            check(
                entries.iter().any(|p| p == "assets/minecraft/textures/trims/color_palettes/amethyst.png"),
                format!("{version}: 调色板应原样保留"),
            );
        }

        // 7. 校验器自洽
        assert!(
            result.verification.passed,
            "{version} 校验未通过：{}",
            common::dump_verification(&result.verification)
        );
        assert!(
            failures.is_empty(),
            "{version} 矩阵差异：\n{}",
            failures.join("\n")
        );
        let _ = fs::remove_file(&out_path);
    }
}

#[test]
fn matrix_anchors_key_thresholds() {
    assert!(!TargetProfiles::get("1.20.2").unwrap().use_item_definitions);
    assert!(TargetProfiles::get("1.21.4").unwrap().use_item_definitions);
    assert!(!TargetProfiles::get("1.21.4").unwrap().remove_shader_program_json);
    assert!(TargetProfiles::get("1.21.5").unwrap().remove_shader_program_json);
    assert!(!TargetProfiles::get("1.21.8").unwrap().new_shader_system);
    assert!(TargetProfiles::get("1.21.9").unwrap().new_shader_system);
    assert_eq!(TargetProfiles::get("1.21.11").unwrap().shader_baseline, "1.21.11");
    assert_eq!(TargetProfiles::get("26.1").unwrap().shader_baseline, "26.1");
    assert_eq!(TargetProfiles::get("26.2").unwrap().shader_baseline, "26.2");
    assert_eq!(TargetProfiles::get("26.3").unwrap().shader_baseline, "26.3");
    assert!(!TargetProfiles::get("1.20.2").unwrap().moves_trim_palettes);
    assert!(TargetProfiles::get("26.3").unwrap().moves_trim_palettes);
}
