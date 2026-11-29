use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::contracts::{CheckStatus, VerificationReport};
use crate::error::{CancellationToken, RpcResult};
use crate::imaging::RgbaImage;
use crate::io::PackSource;
use crate::target_profile::TargetProfile;

#[derive(Debug, Clone, Default)]
pub struct VerifyOptions {
    pub keep_optifine_cit: bool,
}

static KNOWN_DEF_TYPES: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    HashSet::from([
        "minecraft:model",
        "minecraft:composite",
        "minecraft:condition",
        "minecraft:select",
        "minecraft:range_dispatch",
        "minecraft:special",
        "minecraft:empty",
    ])
});

static PANORAMA_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^assets/[^/]+/textures/gui/title/background/panorama_[0-5]\.png$").unwrap()
});

pub struct Verifier;

impl Verifier {
    pub fn verify(
        source: &dyn PackSource,
        profile: &TargetProfile,
        options: &VerifyOptions,
        ct: &CancellationToken,
    ) -> RpcResult<VerificationReport> {
        let mut report = VerificationReport::new();
        let entries: Vec<String> = source.entries().into_iter().map(|e| e.path).collect();
        let entry_set: HashSet<String> = entries.iter().cloned().collect();

        check_mcmeta(source, &entry_set, profile, &mut report)?;
        let json_valid = check_json_strict(source, &entries, &mut report, ct)?;
        if profile.use_item_definitions {
            check_item_definitions(source, &entries, &mut report, ct)?;
        }
        check_references(source, &entries, &mut report, ct)?;
        check_cleanup(&entries, profile, options, &mut report);
        check_shaders(source, &entries, profile, &mut report, ct)?;
        check_font(source, &entry_set, profile, &mut report);
        check_images_and_assets(source, &entries, &entry_set, profile, &mut report, ct)?;

        report.add(
            "json_valid",
            "全部 JSON 严格解析通过",
            if json_valid {
                CheckStatus::Pass
            } else {
                CheckStatus::Fail
            },
            std::iter::empty::<String>(),
        );

        let mut top_level: Vec<&str> = entries
            .iter()
            .filter_map(|e| e.split('/').next())
            .collect();
        top_level.sort_unstable();
        top_level.dedup();
        if !entries.is_empty()
            && top_level.len() == 1
            && top_level[0] != "assets"
            && !entry_set.contains("pack.mcmeta")
        {
            report.add_one(
                "zip_structure",
                "zip 根目录结构",
                CheckStatus::Fail,
                format!(
                    "所有文件都在同一顶层目录 {}/ 下，pack.mcmeta 不在压缩包根目录。",
                    top_level[0]
                ),
            );
        }

        report.recompute_passed();
        Ok(report)
    }
}

fn check_mcmeta(
    source: &dyn PackSource,
    entry_set: &HashSet<String>,
    profile: &TargetProfile,
    report: &mut VerificationReport,
) -> RpcResult<()> {
    if !entry_set.contains("pack.mcmeta") {
        report.add_one(
            "mcmeta",
            "pack.mcmeta 位于根目录",
            CheckStatus::Fail,
            "缺少 pack.mcmeta。",
        );
        return Ok(());
    }

    let mut details = Vec::new();
    let raw = source.read_text("pack.mcmeta")?;
    let trimmed = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
    let parsed: Option<Value> = match serde_json::from_str(trimmed) {
        Ok(v) => Some(v),
        Err(e) => {
            details.push(format!("pack.mcmeta 解析失败：{e}"));
            None
        }
    };

    let Some(pack) = parsed
        .as_ref()
        .and_then(|r| r.get("pack"))
        .and_then(|p| p.as_object())
    else {
        report.add_one(
            "mcmeta",
            "pack.mcmeta 位于根目录",
            CheckStatus::Fail,
            "缺少 pack 对象。",
        );
        return Ok(());
    };

    if profile.use_min_max_format() {
        if !pack.contains_key("min_format") {
            details.push("缺少 min_format（1.21.9+ 必需，知识库 §2.1）。".to_string());
        }
        if pack.contains_key("supported_formats") {
            details.push("残留 supported_formats（1.21.9+ 已移除，知识库 §11 坑 11）。".to_string());
        }
        if pack.contains_key("pack_format") {
            details.push("残留旧 pack_format（转换工具不应保留）。".to_string());
        }
    } else {
        match pack.get("pack_format").and_then(|v| v.as_i64()) {
            None => details.push(format!(
                "缺少 pack_format（目标 {} 应为 {}）。",
                profile.id, profile.pack_format
            )),
            Some(fmt) if fmt as i32 != profile.pack_format => details.push(format!(
                "pack_format={fmt} 与目标版本 {}（{}）不一致。",
                profile.id, profile.pack_format
            )),
            _ => {}
        }
        if pack.contains_key("min_format") || pack.contains_key("max_format") {
            details.push("min_format/max_format 是 1.21.9+ 的字段，旧版本不识别。".to_string());
        }
    }

    let status = if details.is_empty() {
        CheckStatus::Pass
    } else {
        CheckStatus::Fail
    };
    report.add(
        "mcmeta",
        format!("pack.mcmeta 结构（目标 {}）", profile.id),
        status,
        details,
    );
    Ok(())
}

fn check_json_strict(
    source: &dyn PackSource,
    entries: &[String],
    report: &mut VerificationReport,
    ct: &CancellationToken,
) -> RpcResult<bool> {
    let mut errors = Vec::new();
    for path in entries {
        ct.check()?;
        if !path.ends_with(".json") {
            continue;
        }
        let raw = source.read_bytes(path)?;
        let slice = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
        match serde_json::from_slice::<Value>(slice) {
            Ok(doc) => {
                if path.contains("/models/")
                    && doc.as_object().is_some_and(|o| o.contains_key("format_version"))
                {
                    errors.push(format!("{path}: 残留 Bedrock 遗留字段 format_version"));
                }
            }
            Err(e) => {
                errors.push(format!("{path}: {e}"));
            }
        }
    }
    let ok = errors.is_empty();
    report.add(
        "json_strict",
        "全部 .json 严格解析（无注释/尾逗号），模型无 format_version",
        if ok { CheckStatus::Pass } else { CheckStatus::Fail },
        errors.into_iter().take(20),
    );
    Ok(ok)
}

fn check_item_definitions(
    source: &dyn PackSource,
    entries: &[String],
    report: &mut VerificationReport,
    ct: &CancellationToken,
) -> RpcResult<()> {
    let mut details = Vec::new();
    for path in entries {
        ct.check()?;
        if !path.contains("/items/") || !path.ends_with(".json") {
            continue;
        }
        let Ok(raw) = source.read_text(path) else {
            continue;
        };
        let trimmed = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
        let Ok(Value::Object(root)) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let Some(Value::Object(model)) = root.get("model") else {
            details.push(format!("{path}: 缺少 model 对象"));
            continue;
        };

        let ty = model.get("type").and_then(|v| v.as_str());
        if ty.is_none_or(|t| !KNOWN_DEF_TYPES.contains(t)) {
            details.push(format!(
                "{path}: 未知模型定义 type={}",
                ty.unwrap_or("")
            ));
        }
        walk_definition(path, model, &mut details);
    }
    let status = if details.is_empty() {
        CheckStatus::Pass
    } else {
        CheckStatus::Fail
    };
    report.add(
        "item_defs",
        "items/*.json 结构（type 合法 / entries 升序 / normalize 显式 / 有 fallback 与 on_false）",
        status,
        details,
    );
    Ok(())
}

fn walk_definition(path: &str, node: &serde_json::Map<String, Value>, details: &mut Vec<String>) {
    match node.get("type").and_then(|v| v.as_str()) {
        Some("minecraft:range_dispatch") => {
            if let Some(prop) = node.get("property").and_then(|v| v.as_str()) {
                if (prop == "minecraft:count" || prop == "minecraft:damage")
                    && !node.contains_key("normalize")
                {
                    details.push(format!(
                        "{path}: 数值属性 {prop} 缺少显式 normalize 字段（知识库 §11 坑 1）"
                    ));
                }
                match node.get("entries").and_then(|v| v.as_array()) {
                    Some(arr) if !arr.is_empty() => {
                        let mut last = f64::NEG_INFINITY;
                        for e in arr {
                            let Some(entry) = e.as_object() else {
                                continue;
                            };
                            let val = entry
                                .get("threshold")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(f64::NAN);
                            if val.is_nan() {
                                details.push(format!("{path}: entries 存在非法 threshold"));
                            } else if val < last {
                                details.push(format!(
                                    "{path}: entries 未按 threshold 升序（知识库 §11 坑 2）"
                                ));
                            } else {
                                last = val;
                            }
                        }
                    }
                    _ => {
                        details.push(format!("{path}: range_dispatch 缺少 entries"));
                    }
                }
                if !node.contains_key("fallback") && prop != "minecraft:compass" {
                    details.push(format!("{path}: range_dispatch 缺少 fallback"));
                }
            } else {
                details.push(format!("{path}: range_dispatch 缺少 property"));
            }
        }
        Some("minecraft:condition") => {
            if !node.contains_key("on_true") || !node.contains_key("on_false") {
                details.push(format!(
                    "{path}: condition 缺少 on_true/on_false（知识库 §12）"
                ));
            }
            if node.get("property").and_then(|v| v.as_str()).is_none() {
                details.push(format!("{path}: condition 缺少 property"));
            }
        }
        Some("minecraft:select") => {
            if !node.contains_key("fallback") {
                details.push(format!("{path}: select 缺少 fallback"));
            }
        }
        _ => {}
    }

    for (key, value) in node {
        if key != "threshold" && key != "value" {
            if let Some(child_obj) = value.as_object() {
                walk_definition(path, child_obj, details);
            } else if let Some(arr) = value.as_array() {
                for item in arr {
                    if let Some(item_obj) = item.as_object() {
                        walk_definition(path, item_obj, details);
                    }
                }
            }
        }
    }
}

fn check_references(
    source: &dyn PackSource,
    entries: &[String],
    report: &mut VerificationReport,
    ct: &CancellationToken,
) -> RpcResult<()> {
    let mut missing = Vec::new();
    let mut vanilla_assumed = 0usize;
    let model_files: Vec<&String> = entries
        .iter()
        .filter(|p| p.contains("/models/") && p.ends_with(".json"))
        .collect();
    let item_defs: Vec<&String> = entries
        .iter()
        .filter(|p| p.contains("/items/") && p.ends_with(".json"))
        .collect();
    let texture_files: HashSet<&str> = entries
        .iter()
        .filter(|p| p.contains("/textures/"))
        .map(String::as_str)
        .collect();
    let model_set: HashSet<&str> = model_files.iter().map(|s| s.as_str()).collect();

    fn split_id(id: &str) -> (&str, &str) {
        match id.find(':') {
            Some(c) => (&id[..c], &id[c + 1..]),
            None => ("minecraft", id),
        }
    }

    for path in item_defs.into_iter().chain(model_files.into_iter()) {
        ct.check()?;
        let Ok(raw) = source.read_text(path) else {
            continue;
        };
        let trimmed = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
        let Ok(Value::Object(root)) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        collect_refs(
            path,
            &root,
            &model_set,
            &texture_files,
            &mut missing,
            &mut vanilla_assumed,
            split_id,
        );
    }

    let status = if missing.is_empty() {
        CheckStatus::Pass
    } else {
        CheckStatus::Fail
    };
    let mut details = missing;
    if vanilla_assumed > 0 {
        details.push(format!(
            "另有 {vanilla_assumed} 处 minecraft: 引用按原版资产假定存在（校验器未内置原版清单，无法离线核实）。"
        ));
    }
    report.add(
        "references",
        "模型/贴图引用可解析（包内或原版）",
        status,
        details,
    );
    Ok(())
}

fn collect_refs(
    from: &str,
    node: &serde_json::Map<String, Value>,
    model_set: &HashSet<&str>,
    texture_files: &HashSet<&str>,
    missing: &mut Vec<String>,
    vanilla_assumed: &mut usize,
    split_id: fn(&str) -> (&str, &str),
) {
    for (key, value) in node {
        if key == "textures"
            && let Some(textures) = value.as_object()
        {
            for t in textures.values() {
                if let Some(tid) = t.as_str()
                    && !tid.starts_with('#')
                {
                    let (ns, tail) = split_id(tid);
                    let p = format!("assets/{ns}/textures/{tail}.png");
                    if !texture_files.contains(p.as_str()) {
                        if ns == "minecraft" {
                            *vanilla_assumed += 1;
                        } else {
                            missing.push(format!("{from}: 引用的贴图 {tid} 在包内找不到"));
                        }
                    }
                }
            }
            continue;
        }
        match value {
            Value::String(s) => {
                if matches!(key.as_str(), "model" | "parent" | "base") {
                    let (ns, tail) = split_id(s);
                    let p = format!("assets/{ns}/models/{tail}.json");
                    if !model_set.contains(p.as_str()) {
                        if ns == "minecraft" {
                            *vanilla_assumed += 1;
                        } else {
                            missing.push(format!("{from}: 引用的模型 {s} 在包内找不到"));
                        }
                    }
                }
            }
            Value::Object(obj) => {
                collect_refs(
                    from,
                    obj,
                    model_set,
                    texture_files,
                    missing,
                    vanilla_assumed,
                    split_id,
                );
            }
            Value::Array(arr) => {
                for item in arr {
                    if let Some(o) = item.as_object() {
                        collect_refs(
                            from,
                            o,
                            model_set,
                            texture_files,
                            missing,
                            vanilla_assumed,
                            split_id,
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

fn check_cleanup(
    entries: &[String],
    profile: &TargetProfile,
    options: &VerifyOptions,
    report: &mut VerificationReport,
) {
    let cit_count = entries
        .iter()
        .filter(|e| e.contains("/optifine/cit/"))
        .count();
    let program_json_count = entries
        .iter()
        .filter(|e| e.contains("/shaders/core/") && e.ends_with(".json"))
        .count();
    let mut details = Vec::new();
    let mut status = CheckStatus::Pass;

    if profile.use_item_definitions && !options.keep_optifine_cit && cit_count > 0 {
        status = CheckStatus::Fail;
        details.push(format!(
            "optifine/cit 残留 {cit_count} 个文件（1.21.4+ 原版不读，会与 items 定义打架，知识库 §5 案例 C）。"
        ));
    }
    if profile.remove_shader_program_json && program_json_count > 0 {
        status = CheckStatus::Fail;
        details.push(format!(
            "shaders/core/*.json 残留 {program_json_count} 个（1.21.5/25w07a 起 program 配置已不存在）。"
        ));
    }
    report.add(
        "cleanup",
        "过期文件已清除（CIT / program json 按目标版本）",
        status,
        details,
    );
}

fn check_shaders(
    source: &dyn PackSource,
    entries: &[String],
    profile: &TargetProfile,
    report: &mut VerificationReport,
    ct: &CancellationToken,
) -> RpcResult<()> {
    if !profile.new_shader_system {
        report.add_one(
            "shaders",
            "core shader（旧体系）",
            CheckStatus::Pass,
            "目标版本为旧着色器体系，文件按输入原样保留。",
        );
        return Ok(());
    }
    let mut details = Vec::new();
    for path in entries {
        ct.check()?;
        if !path.contains("/shaders/core/") {
            continue;
        }
        if path.contains("rendertype_entity_translucent_cull") {
            details.push(format!(
                "{path}: 残留旧程序名（24w34a 起改名 rendertype_item_entity_translucent_cull）。"
            ));
        }
        if path.ends_with(".vsh") || path.ends_with(".fsh") {
            let text = source.read_text(path)?;
            let first_line = text.lines().next().unwrap_or("");
            if !first_line.trim_start().starts_with("#version 330") {
                details.push(format!(
                    "{path}: 首行不是 #version 330（实际：{}）",
                    first_line.trim()
                ));
            }
        }
    }
    let status = if details.is_empty() {
        CheckStatus::Pass
    } else {
        CheckStatus::Fail
    };
    report.add(
        "shaders",
        "所有 core shader 为 #version 330 且无旧程序名残留",
        status,
        details,
    );
    Ok(())
}

fn check_font(
    source: &dyn PackSource,
    entry_set: &HashSet<String>,
    profile: &TargetProfile,
    report: &mut VerificationReport,
) {
    if !profile.use_font_reference {
        report.add_one(
            "font",
            "font/default.json",
            CheckStatus::Pass,
            "目标版本无需 reference providers，字体按输入保留。",
        );
        return;
    }
    const FONT_PATH: &str = "assets/minecraft/font/default.json";
    if !entry_set.contains(FONT_PATH) {
        report.add_one(
            "font",
            "font/default.json 包含 reference providers",
            CheckStatus::Pass,
            "包未覆写默认字体。",
        );
        return;
    }
    let root = source
        .read_text(FONT_PATH)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(t.strip_prefix('\u{FEFF}').unwrap_or(&t)).ok());
    let Some(providers) = root
        .as_ref()
        .and_then(|r| r.get("providers"))
        .and_then(|p| p.as_array())
    else {
        report.add_one(
            "font",
            "font/default.json 包含 reference providers",
            CheckStatus::Fail,
            "缺少 providers 数组。",
        );
        return;
    };

    let expected = [
        "minecraft:include/space",
        "minecraft:include/default",
        "minecraft:include/unifont",
    ];
    let mut details = Vec::new();
    for exp in expected {
        let ok = providers.iter().any(|v| {
            v.as_object().is_some_and(|obj| {
                obj.get("type").and_then(|v| v.as_str()) == Some("reference")
                    && obj.get("id").and_then(|v| v.as_str()) == Some(exp)
            })
        });
        if !ok {
            details.push(format!(
                "缺少 reference:{exp}（原版默认字体会整体丢失，知识库 §7）。"
            ));
        }
    }
    let status = if details.is_empty() {
        CheckStatus::Pass
    } else {
        CheckStatus::Fail
    };
    report.add("font", "font/default.json 包含 reference providers", status, details);
}

fn check_images_and_assets(
    source: &dyn PackSource,
    entries: &[String],
    entry_set: &HashSet<String>,
    profile: &TargetProfile,
    report: &mut VerificationReport,
    ct: &CancellationToken,
) -> RpcResult<()> {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    for path in entries {
        ct.check()?;
        if !path.to_ascii_lowercase().ends_with(".png") {
            continue;
        }
        let bytes = source.read_bytes(path)?;
        if bytes.is_empty() {
            errors.push(format!("{path}: 空 PNG 文件（0 字节）。"));
            continue;
        }
        if bytes.len() < 8 {
            continue;
        }
        if RgbaImage::has_jpeg_signature(&bytes) {
            errors.push(format!(
                "{path}: 实际内容为 JPEG 而非 PNG（1.20.3+/NeoForge NativeImage 加载会失败）。"
            ));
            continue;
        }
        if !RgbaImage::has_png_signature(&bytes) {
            continue;
        }
        let Some((w, h, _, _)) = RgbaImage::try_read_png_header(&bytes) else {
            errors.push(format!("{path}: PNG IHDR 文件头无效。"));
            continue;
        };
        if profile.requires_square_panorama() && PANORAMA_REGEX.is_match(path) && w != h {
            errors.push(format!(
                "{path}: 1.21.5+ CubeMapTexture 要求全景图为正方形（当前 {w}x{h}）。"
            ));
        }
    }

    if profile.split_celestials() {
        if entry_set.contains("assets/minecraft/textures/environment/sun.png")
            && !entry_set.contains("assets/minecraft/textures/environment/celestial/sun.png")
        {
            warnings.push(
                "1.21.11 启用了 environment/celestial/ 图集，但缺少 celestial/sun.png。"
                    .to_string(),
            );
        }
        if entry_set.contains("assets/minecraft/textures/environment/moon_phases.png")
            && !entry_set
                .contains("assets/minecraft/textures/environment/celestial/moon/full_moon.png")
        {
            warnings.push(
                "1.21.11 启用了 environment/celestial/moon/ 图集，但缺少拆分后的月相贴图。"
                    .to_string(),
            );
        }
    }

    if profile.requires_square_panorama()
        && !entry_set.contains("assets/minecraft/textures/gui/title/background/panorama_0.png")
        && entries.iter().any(|e| e.contains("panorama_"))
    {
        warnings.push("全景图文件不完整，部分面可能回落原版。".to_string());
    }

    const TITLE: &str = "贴图格式与版本维度检查（PNG 头 / Cubemap 正方形 / 现代路径）";
    if !errors.is_empty() {
        report.add("images", TITLE, CheckStatus::Fail, errors.into_iter().take(20));
    } else if !warnings.is_empty() {
        report.add(
            "images",
            TITLE,
            CheckStatus::Warning,
            warnings.into_iter().take(20),
        );
    } else {
        report.add_pass("images", TITLE);
    }
    Ok(())
}
