use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::{Map, Value, json};

use crate::contracts::{BuiltinHudOptions, LineCustomOptions};
use crate::error::CancellationToken;
use crate::imaging::RgbaImage;
use crate::io::PackWorkspace;
use crate::migrators::{glint_and_line, legacy_downgrader, model_integrity};
use crate::resources::PackAssetCatalog;
use crate::target_profile::TargetProfile;

static MAIN_FN_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"void\s+main\s*\(\s*\)\s*\{").unwrap());
static BG_COLOR_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"vec4\s+color\s*=\s*vertexColor\s*(?:\*\s*ColorModulator\s*)?;").unwrap()
});
static TEXT_COLOR_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"vec4\s+color\s*=\s*(?:texture\(Sampler0,\s*texCoord0\)(?:\.rrrr)?|texColor)\s*\*\s*vertexColor\s*(?:\*\s*ColorModulator\s*)?;",
    )
    .unwrap()
});

pub fn supports_animated_name_background(pack_format: i32) -> bool {
    (7..55).contains(&pack_format) || pack_format >= 88
}

pub fn apply(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    opts: Option<&BuiltinHudOptions>,
    explicit_lines: Option<&LineCustomOptions>,
    warnings: &mut Vec<String>,
    ct: &CancellationToken,
) -> usize {
    let Some(opts) = opts else {
        return 0;
    };
    if !opts.any() {
        return 0;
    }

    let mut count = 0usize;
    if opts.sharpness || opts.golden_durability || opts.bow_enchantments || opts.armor_protection {
        count += install_hud_items(ws, target, opts, warnings, ct);
    }

    if opts.highlight_names || opts.clear_tooltips {
        count += install_hud_shaders(ws, target, opts, warnings);
    }

    if opts.rainbow_outline {
        count += glint_and_line::apply_lines(ws, target, explicit_lines, true, warnings);
    }

    if let Some(notice) = PackAssetCatalog::try_read_bundle_bytes("builtin-overlays/NOTICE.txt") {
        ws.write_bytes("rpc/builtin-overlays/NOTICE.txt", notice.to_vec(), false);
    }
    if let Some(cc) =
        PackAssetCatalog::try_read_bundle_bytes("builtin-overlays/CC-BY-NC-SA-4.0.txt")
    {
        ws.write_bytes(
            "rpc/builtin-overlays/CC-BY-NC-SA-4.0.txt",
            cc.to_vec(),
            false,
        );
    }

    count
}

fn install_hud_items(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    opts: &BuiltinHudOptions,
    warnings: &mut Vec<String>,
    ct: &CancellationToken,
) -> usize {
    let packs = [
        (
            opts.sharpness || opts.golden_durability,
            "builtin-overlays/sword.zip",
        ),
        (opts.bow_enchantments, "builtin-overlays/bow.zip"),
        (opts.armor_protection, "builtin-overlays/armor.zip"),
    ];

    let catalog_ids = load_custom_item_model_set(target);
    let mut definitions: HashMap<String, Map<String, Value>> = HashMap::new();
    let mut written = 0usize;

    for (enabled, zip_path) in packs {
        if !enabled {
            continue;
        }
        let Ok(files) = PackAssetCatalog::read_nested_zip(zip_path) else {
            continue;
        };
        let diamond_sword_src: Option<Map<String, Value>> = files
            .get("assets/minecraft/items/diamond_sword.json")
            .and_then(|b| serde_json::from_slice::<Value>(b).ok())
            .and_then(|v| v.as_object().cloned());

        for (name, bytes) in files {
            if ct.is_cancelled() {
                return written;
            }
            if !name.starts_with("assets/") {
                continue;
            }
            if name.contains("swordhud/")
                && ((name.contains("/dur/") && !opts.golden_durability)
                    || (name.contains("/sharp/") && !opts.sharpness))
            {
                continue;
            }

            if !name.starts_with("assets/minecraft/items/") {
                // 同时开启金剑锋利+耐久时，将耐久数字贴图向下平移 11px 避免左上角重叠
                if opts.sharpness
                    && opts.golden_durability
                    && name.starts_with("assets/swordhud/textures/item/dur/")
                    && name.ends_with(".png")
                    && let Some((dur_img, _, _)) = RgbaImage::try_decode(&bytes)
                {
                    let mut shifted = RgbaImage::new(dur_img.width, dur_img.height).unwrap();
                    shifted.paste(&dur_img, 0, 11, false);
                    ws.write_png(&name, &shifted, true);
                } else {
                    ws.write_bytes(&name, bytes, true);
                }
                written += 1;
                continue;
            }

            let item_short = &name["assets/minecraft/items/".len()..name.len() - ".json".len()];
            if !catalog_ids.is_empty() && !catalog_ids.contains(&format!("minecraft:{item_short}")) {
                continue;
            }
            if item_short.ends_with("_sword")
                && item_short != "golden_sword"
                && !opts.sharpness
            {
                continue;
            }

            let Ok(Value::Object(src_obj)) = serde_json::from_slice::<Value>(&bytes) else {
                continue;
            };
            let Some(original_gui) = find_gui_case_model(src_obj.get("model")) else {
                continue;
            };

            let mut layer = extract_marker_overlay(original_gui);
            if item_short == "golden_sword" {
                let sharp_gui = diamond_sword_src
                    .as_ref()
                    .and_then(|ds| find_gui_case_model(ds.get("model")));
                let sharp_layer = sharp_gui.map(extract_marker_overlay);
                match (opts.sharpness, sharp_layer, opts.golden_durability) {
                    (true, Some(sl), true) => {
                        layer = json!({
                            "type": "minecraft:composite",
                            "models": [layer, sl]
                        });
                    }
                    (true, Some(sl), false) => {
                        layer = sl;
                    }
                    (false, _, true) => {}
                    _ => continue,
                }
            }

            let authored_def = target.pack_format >= 46 && ws.exists(&name);
            let mut base_obj: Map<String, Value> = if authored_def
                && let Some(Value::Object(parsed)) = ws.try_parse_json(&name)
            {
                parsed
            } else if target.pack_format < 15 && item_short != "bow" {
                let mut m = Map::new();
                m.insert(
                    "model".to_string(),
                    json!({
                        "type": "minecraft:model",
                        "model": format!("minecraft:item/{item_short}")
                    }),
                );
                m
            } else {
                let fallback_ref = src_obj
                    .get("model")
                    .and_then(|m| m.get("fallback"))
                    .cloned()
                    .unwrap_or_else(|| {
                        json!({
                            "type": "minecraft:model",
                            "model": format!("minecraft:item/{item_short}")
                        })
                    });
                let mut m = Map::new();
                m.insert("model".to_string(), fallback_ref);
                m
            };

            if let Some(Value::Object(prev_base)) = base_obj.get("rpc_builtin_hud") {
                base_obj = prev_base.clone();
            }

            if !authored_def {
                prune_missing_trim_cases(ws, target, &mut base_obj);
            }

            let base_model = base_obj.get("model").cloned().unwrap_or_else(|| {
                json!({
                    "type": "minecraft:model",
                    "model": format!("minecraft:item/{item_short}")
                })
            });
            let composite = json!({
                "type": "minecraft:select",
                "property": "minecraft:display_context",
                "cases": [
                    {
                        "when": "gui",
                        "model": {
                            "type": "minecraft:composite",
                            "models": [base_model.clone(), layer]
                        }
                    }
                ],
                "fallback": base_model
            });

            let mut output = base_obj.clone();
            output.insert("model".to_string(), composite);

            if target.pack_format >= 46 {
                output.insert("rpc_builtin_hud".to_string(), Value::Object(base_obj));
                ws.write_json(&name, &Value::Object(output), true, true);
                written += 1;
            } else {
                definitions.insert(format!("minecraft:{item_short}"), output);
            }
        }
    }

    if target.pack_format < 46 && !definitions.is_empty() {
        let mut tmp_ws = PackWorkspace::new(None, None, None, None, None, false);
        for (item_id, def_json) in definitions {
            let short_id = item_id.strip_prefix("minecraft:").unwrap_or(&item_id);
            tmp_ws.write_json(
                &format!("assets/minecraft/items/{short_id}.json"),
                &Value::Object(def_json),
                true,
                false,
            );
        }
        for file in ws.list_files(Some("assets/"), None) {
            if (file.starts_with("assets/swordhud/")
                || file.starts_with("assets/bowhud/")
                || file.starts_with("assets/armorhud/"))
                && let Ok(raw) = ws.read_bytes(&file)
            {
                tmp_ws.write_bytes(&file, raw, false);
            }
        }
        let mut cit_warnings = Vec::new();
        let cit_count =
            legacy_downgrader::downgrade_native_items_to_cit(&mut tmp_ws, target, &mut cit_warnings, ct);
        for f in tmp_ws.list_files(None, None) {
            if (f.starts_with("assets/minecraft/optifine/cit/")
                || f.starts_with("assets/minecraft/mcpatcher/cit/")
                || f.starts_with("assets/minecraft/models/item/"))
                && let Ok(raw) = tmp_ws.read_bytes(&f)
            {
                ws.write_bytes(&f, raw, true);
                written += 1;
            }
        }
        if cit_count == 0 && !cit_warnings.is_empty() {
            warnings.extend(cit_warnings);
        }
    }

    if written > 0 {
        warnings.push(
            "内置 HUD 覆盖：已合成背包附魔/耐久等级层，完整保留原物品纹理、染色、纹饰与拉弓状态。"
                .to_string(),
        );
    }
    written
}

fn install_hud_shaders(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    opts: &BuiltinHudOptions,
    warnings: &mut Vec<String>,
) -> usize {
    if target.pack_format < 7 {
        warnings.push("昵称高亮与透明提示框需要 1.17+ 原版核心着色器，当前目标保留原样。".to_string());
        return 0;
    }

    let Some(shader_bytes) = PackAssetCatalog::try_read_bundle_bytes("builtin-overlays/shaders.json")
    else {
        return 0;
    };
    let Ok(doc) = serde_json::from_slice::<Value>(shader_bytes) else {
        return 0;
    };
    let Some(profile) = glint_and_line::try_resolve_version_profile(&doc, target).and_then(|v| v.as_object()) else {
        warnings.push(format!("内置文字效果：缺少目标版本 {} 的原生着色器参考。", target.id));
        return 0;
    };

    let bg_rgb = glint_and_line::try_parse_hex_color(opts.highlight_bg_color_hex.as_deref())
        .unwrap_or((255, 153, 204));
    let bg_vec = format!(
        "vec3({:.6}, {:.6}, {:.6})",
        bg_rgb.0 as f64 / 255.0,
        bg_rgb.1 as f64 / 255.0,
        bg_rgb.2 as f64 / 255.0
    );

    let mut installed = 0usize;
    for (file_name, val) in profile {
        let Some(dot_idx) = file_name.rfind('.') else {
            continue;
        };
        if dot_idx == 0 {
            continue;
        }
        let stem = &file_name[..dot_idx];
        let is_text = matches!(
            stem,
            "text"
                | "rendertype_text"
                | "rendertype_text_intensity"
                | "rendertype_text_see_through"
                | "rendertype_text_intensity_see_through"
        );
        let is_bg = matches!(
            stem,
            "rendertype_text_background" | "rendertype_text_background_see_through" | "text_background"
        );
        let is_tooltip = matches!(stem, "gui" | "rendertype_gui" | "position_color");

        if !((opts.highlight_names && (is_text || is_bg)) || (opts.clear_tooltips && is_tooltip)) {
            continue;
        }

        let mut shader = val.as_str().unwrap_or("").to_string();
        if opts.highlight_names
            && (is_text || is_bg)
            && (file_name.ends_with(".vsh") || file_name.ends_with(".fsh"))
        {
            if !MAIN_FN_REGEX.is_match(&shader) {
                continue;
            }
            let location_prefix = if shader.contains("layout(location") {
                "layout(location = 4) "
            } else {
                ""
            };
            let decl = if file_name.ends_with(".vsh") {
                format!(
                    "{location_prefix}out float rpcWorldText;\nvoid main() {{\n    rpcWorldText = ProjMat[3][3] == 0.0 ? 1.0 : 0.0;"
                )
            } else {
                format!("{location_prefix}in float rpcWorldText;\nvoid main() {{")
            };
            shader = MAIN_FN_REGEX.replace(&shader, decl.as_str()).into_owned();
        }

        if opts.highlight_names && (is_text || is_bg) && file_name.ends_with(".fsh") {
            let re = if is_bg {
                &*BG_COLOR_REGEX
            } else {
                &*TEXT_COLOR_REGEX
            };
            if !re.is_match(&shader) {
                continue;
            }
            let guard = if stem == "text" || stem == "text_background" {
                "#ifndef IS_GUI\n"
            } else {
                ""
            };
            let end = if stem == "text" || stem == "text_background" {
                "#endif\n"
            } else {
                ""
            };

            shader = re
                .replace(&shader, |caps: &Captures<'_>| {
                    let orig = &caps[0];
                    let mod_str = if orig.contains("ColorModulator") {
                        " * ColorModulator"
                    } else {
                        ""
                    };
                    if is_bg {
                        format!(
                            "{orig}\n// ResourcePackConversion: selected nameplate background.\n{guard}if (rpcWorldText > 0.5 && vertexColor.a > 0.0) {{ color = vec4({bg_vec}, 0.7){mod_str}; }}\n{end}"
                        )
                    } else {
                        let alpha_expr = if orig.contains(".rrrr") {
                            "texture(Sampler0, texCoord0).r"
                        } else if orig.contains("texture(") {
                            "texture(Sampler0, texCoord0).a"
                        } else {
                            "texColor.a"
                        };
                        format!(
                            "{orig}\n// ResourcePackConversion: supplied name highlight.\n{guard}if (rpcWorldText > 0.5 && vertexColor.a > 0.0) {{\n    bool rpcBackground = max(vertexColor.r, max(vertexColor.g, vertexColor.b)) == 0.0;\n    vec3 rpcTint = rpcBackground ? {bg_vec} : vec3(1.0);\n    float rpcOpacity = rpcBackground ? 0.7 : (vertexColor.a < 0.5 ? 0.9 : vertexColor.a);\n    color = vec4(rpcTint, {alpha_expr} * rpcOpacity){mod_str};\n}}\n{end}"
                        )
                    }
                })
                .into_owned();
        }

        if opts.clear_tooltips
            && is_tooltip
            && file_name.ends_with(".vsh")
            && shader.contains("vertexColor = Color;")
        {
            shader = shader.replace(
                "vertexColor = Color;",
                "vertexColor = Color;\n    // ResourcePackConversion: transparent tooltip background.\n    if (abs(Color.r - 0.0627451) < 0.00001 && Color.a >= 0.7 && Color.a < 0.9) { vertexColor.a = 0.0; }",
            );
        }

        ws.write_text(&format!("assets/minecraft/shaders/core/{file_name}"), shader, true);
        installed += 1;
    }

    if installed > 0 {
        warnings.push(format!(
            "内置 HUD 着色器：按 {} 原生管线写入 {installed} 个文字/提示框着色器文件。",
            target.id
        ));
    }
    installed
}

fn find_gui_case_model(node: Option<&Value>) -> Option<&Value> {
    let arr = node?.get("cases")?.as_array()?;
    for c in arr {
        if c.get("when").and_then(|v| v.as_str()) == Some("gui") {
            return c.get("model");
        }
    }
    None
}

fn extract_marker_overlay(node: &Value) -> Value {
    if node.get("type").and_then(|v| v.as_str()) == Some("minecraft:model")
        && node
            .get("model")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s.starts_with("minecraft:"))
    {
        return json!({ "type": "minecraft:empty" });
    }

    if node.get("type").and_then(|v| v.as_str()) == Some("minecraft:composite")
        && let Some(models) = node.get("models").and_then(|v| v.as_array())
    {
        if models.len() == 2 {
            return models[1].clone();
        }
        let rest: Vec<Value> = models.iter().skip(1).cloned().collect();
        return json!({
            "type": "minecraft:composite",
            "models": rest
        });
    }

    if let Some(obj) = node.as_object() {
        let mut copy = Map::new();
        for (k, v) in obj {
            if matches!(k.as_str(), "model" | "on_true" | "on_false" | "fallback") && v.is_object() {
                copy.insert(k.clone(), extract_marker_overlay(v));
            } else if k == "entries"
                && let Some(arr) = v.as_array()
            {
                let mut new_arr = Vec::with_capacity(arr.len());
                for entry in arr {
                    if let Some(eo) = entry.as_object() {
                        let mut neo = eo.clone();
                        if let Some(em) = eo.get("model") {
                            neo.insert("model".to_string(), extract_marker_overlay(em));
                        }
                        new_arr.push(Value::Object(neo));
                    }
                }
                copy.insert(k.clone(), Value::Array(new_arr));
            } else {
                copy.insert(k.clone(), v.clone());
            }
        }
        return Value::Object(copy);
    }

    node.clone()
}

fn prune_missing_trim_cases(
    ws: &PackWorkspace<'_>,
    target: &TargetProfile,
    obj: &mut Map<String, Value>,
) {
    if obj.get("type").and_then(|v| v.as_str()) == Some("minecraft:select")
        && obj.get("property").and_then(|v| v.as_str()) == Some("minecraft:trim_material")
        && let Some(Value::Array(cases)) = obj.get_mut("cases")
    {
        cases.retain(|c| {
            let model_ref = c
                .get("model")
                .and_then(|m| m.get("model"))
                .and_then(|v| v.as_str());
            if let Some(mr) = model_ref
                && !mr.is_empty()
                && model_integrity::try_get_native_model(target.pack_format, mr).is_none()
            {
                let norm = mr.strip_prefix("minecraft:").unwrap_or(mr);
                return ws.exists(&format!("assets/minecraft/models/{norm}.json"));
            }
            true
        });
        if cases.is_empty()
            && let Some(fb) = obj.get("fallback").cloned()
        {
            obj.clear();
            if let Some(fbo) = fb.as_object() {
                for (k, v) in fbo {
                    obj.insert(k.clone(), v.clone());
                }
            }
            return;
        }
    }

    let keys: Vec<String> = obj.keys().cloned().collect();
    for k in keys {
        if let Some(val) = obj.get_mut(&k) {
            prune_missing_trim_value(ws, target, val);
        }
    }
}

fn prune_missing_trim_value(ws: &PackWorkspace<'_>, target: &TargetProfile, node: &mut Value) {
    match node {
        Value::Object(obj) => prune_missing_trim_cases(ws, target, obj),
        Value::Array(arr) => {
            for item in arr {
                prune_missing_trim_value(ws, target, item);
            }
        }
        _ => {}
    }
}

fn load_custom_item_model_set(target: &TargetProfile) -> HashSet<String> {
    let mut set = HashSet::new();
    let Some(bytes) = PackAssetCatalog::try_read_catalog_bytes("custom-items.json") else {
        return set;
    };
    let Ok(root) = serde_json::from_slice::<Value>(bytes) else {
        return set;
    };
    let (Some(versions), Some(profiles), Some(entries)) = (
        root.get("versions").and_then(|v| v.as_object()),
        root.get("profiles").and_then(|v| v.as_object()),
        root.get("entries").and_then(|v| v.as_array()),
    ) else {
        return set;
    };

    let mut profile_name = None;
    for cand in [target.id.as_str(), target.shader_baseline.as_str()] {
        if !cand.is_empty()
            && let Some(p) = versions.get(cand).and_then(|v| v.as_str())
        {
            profile_name = Some(p);
            break;
        }
    }
    let Some(pname) = profile_name else {
        return set;
    };
    let Some(idx_arr) = profiles.get(pname).and_then(|v| v.as_array()) else {
        return set;
    };

    for idx_elem in idx_arr {
        if let Some(idx) = idx_elem.as_u64().map(|n| n as usize)
            && let Some(item_id) = entries
                .get(idx)
                .and_then(|e| e.get(0))
                .and_then(|v| v.as_str())
        {
            set.insert(item_id.to_string());
        }
    }
    set
}
