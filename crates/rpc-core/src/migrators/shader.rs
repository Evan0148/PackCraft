use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::contracts::DroppedFeature;
use crate::error::{CancellationToken, RpcResult};
use crate::io::PackSource;
use crate::resources::PackAssetCatalog;
use crate::target_profile::TargetProfile;

#[derive(Debug, Default)]
pub struct ShaderMigrationResult {
    pub replacements: HashMap<String, Vec<u8>>,
    pub deletions: HashSet<String>,
    pub migrated: Vec<String>,
    pub dropped_names: Vec<String>,
    pub dropped: Vec<DroppedFeature>,
    pub warnings: Vec<String>,
}

fn moj_import_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"#moj_import\s*<\s*([A-Za-z0-9_\-\.]+)\.glsl\s*>").unwrap())
}

fn version_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?m)^[ \t]*#version[^\n]*\r?\n?").unwrap())
}

fn uniform_regexes() -> &'static [Regex] {
    static RES: OnceLock<Vec<Regex>> = OnceLock::new();
    RES.get_or_init(|| {
        vec![
            Regex::new(r"uniform\s+mat4\s+ModelViewMat\s*;\s*(\r?\n)?").unwrap(),
            Regex::new(r"uniform\s+mat4\s+ProjMat\s*;\s*(\r?\n)?").unwrap(),
            Regex::new(r"uniform\s+mat3\s+IViewRotMat\s*;\s*(\r?\n)?").unwrap(),
            Regex::new(r"uniform\s+int\s+FogShape\s*;\s*(\r?\n)?").unwrap(),
            Regex::new(r"uniform\s+vec4\s+ColorModulator\s*;\s*(\r?\n)?").unwrap(),
        ]
    })
}

fn ws_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").unwrap())
}

pub fn migrate(
    source: &dyn PackSource,
    target: &TargetProfile,
    ct: &CancellationToken,
) -> RpcResult<ShaderMigrationResult> {
    let mut result = ShaderMigrationResult::default();
    let entries = source.entries();
    for entry in entries {
        ct.check()?;
        let path = &entry.path;
        let core_marker = "/shaders/core/";
        let Some(idx) = path.find(core_marker) else {
            continue;
        };
        if !path.starts_with("assets/") {
            continue;
        }
        let ns = &path["assets/".len()..idx];
        let file_name = &path[idx + core_marker.len()..];
        let core_dir = format!("assets/{ns}/shaders/core/");

        if file_name.ends_with(".json") {
            if target.remove_shader_program_json {
                handle_program_json(
                    path,
                    &core_dir,
                    file_name,
                    &mut result,
                    source,
                    target.new_shader_system,
                )?;
            }
            continue;
        }
        if file_name.ends_with(".vsh") || file_name.ends_with(".fsh") {
            if target.new_shader_system {
                handle_source(path, &core_dir, file_name, ns, target, &mut result, source)?;
            }
            continue;
        }
    }
    Ok(result)
}

fn handle_program_json(
    path: &str,
    core_dir: &str,
    file_name: &str,
    result: &mut ShaderMigrationResult,
    source: &dyn PackSource,
    new_shader_system: bool,
) -> RpcResult<()> {
    let old_key = format!("{core_dir}{file_name}");
    if let Some(official_old_bytes) = PackAssetCatalog::vanilla_shaders_old().get(&old_key) {
        let pack_text = source.read_text(path)?;
        let official_text = String::from_utf8_lossy(official_old_bytes);
        if let (Ok(Value::Object(pj)), Ok(Value::Object(oj))) = (
            serde_json::from_str::<Value>(&pack_text),
            serde_json::from_str::<Value>(&official_text),
        ) && let (Some(pack_blend), Some(official_blend)) = (pj.get("blend"), oj.get("blend"))
            && pack_blend != official_blend
        {
            let era = if new_shader_system { "1.21.9+" } else { "1.21.5+" };
            result.dropped.push(DroppedFeature {
                feature: format!("custom blend state ({file_name})"),
                item: None,
                reason: format!(
                    "{era} 管线状态（blend/深度/多边形偏移）已硬编码进渲染管线，资源包无法覆写；该混合状态无法复现（知识库 §6.1 坑 10）。"
                ),
            });
        }
    }
    result.deletions.insert(path.to_string());
    Ok(())
}

fn handle_source(
    path: &str,
    core_dir: &str,
    file_name: &str,
    ns: &str,
    target: &TargetProfile,
    result: &mut ShaderMigrationResult,
    source: &dyn PackSource,
) -> RpcResult<()> {
    let dot = file_name.rfind('.').unwrap_or(file_name.len());
    let base_name = &file_name[..dot];
    let ext = &file_name[dot..];

    let baseline_set = PackAssetCatalog::vanilla_shaders_for_baseline(&target.shader_baseline);
    let official_names: Option<HashSet<&str>> = crate::resources::shader_names_for_format(target.pack_format)
        .map(|text| text.lines().map(str::trim).filter(|line| !line.is_empty()).collect());

    if target.removed_shaders.contains(base_name) {
        result.warnings.push(format!(
            "{file_name}：着色器 '{base_name}' 在目标 {} 已被移除/合并，无法渲染，已删除并回退原版。",
            target.id
        ));
        result.dropped_names.push(base_name.to_string());
        result.deletions.insert(path.to_string());
        return Ok(());
    }

    let stripped_rename = base_name.strip_prefix("rendertype_").filter(|stripped| {
        official_names
            .as_ref()
            .is_some_and(|set| set.contains(format!("{stripped}{ext}").as_str()))
    });
    let new_base_name = target
        .shader_renames
        .get(base_name)
        .map(String::as_str)
        .or(stripped_rename)
        .unwrap_or(base_name);
    let new_official_key = format!("assets/minecraft/shaders/core/{new_base_name}{ext}");
    let old_official_key = format!("{core_dir}{base_name}{ext}");
    let bytes = source.read_entry(path)?;

    if let Some(official_new) = baseline_set.get(&new_official_key)
        && bytes_equal_loose(&bytes, official_new)
    {
        if new_base_name != base_name {
            result.replacements.insert(
                format!("assets/{ns}/shaders/core/{new_base_name}{ext}"),
                official_new.clone(),
            );
            result.deletions.insert(path.to_string());
            result.migrated.push(new_base_name.to_string());
        }
        return Ok(());
    }

    if let Some(official_old) = PackAssetCatalog::vanilla_shaders_old().get(&old_official_key)
        && bytes_equal_loose(&bytes, official_old)
    {
        if let Some(aligned) = baseline_set.get(&new_official_key) {
            result.replacements.insert(
                format!("assets/{ns}/shaders/core/{new_base_name}{ext}"),
                aligned.clone(),
            );
            result.deletions.insert(path.to_string());
            result.migrated.push(new_base_name.to_string());
            return Ok(());
        }
        result.warnings.push(format!(
            "官方 {} 没有 {new_base_name}{ext}，{file_name} 已放弃（原版将接管）。",
            target.shader_baseline
        ));
        result.dropped_names.push(base_name.to_string());
        result.deletions.insert(path.to_string());
        return Ok(());
    }

    if target.shader_baseline != "1.21.10" {
        result.warnings.push(format!(
            "{file_name} 是自定义 core shader 代码，目标 {} 的着色器体系（uniform block / OIT 管线）与 1.21.9 时代差异过大，无法安全机械升级；已放弃，回退原版（需要作者按新体系重写）。",
            target.id
        ));
        result.dropped_names.push(base_name.to_string());
        result.deletions.insert(path.to_string());
        return Ok(());
    }

    if let Some(set) = &official_names {
        let candidate = format!("{new_base_name}{ext}");
        if !set.contains(candidate.as_str()) {
            result.warnings.push(format!(
                "{file_name}：1.21.9+ 已合并/移除该着色器（目标 {} 官方不存在 {candidate}），无法机械等价升级；已删除并回退原版。",
                target.id
            ));
            result.dropped_names.push(base_name.to_string());
            result.deletions.insert(path.to_string());
            return Ok(());
        }
    }

    let text = String::from_utf8_lossy(&bytes).into_owned();
    let (upgraded, still_unsupported) = mechanical_upgrade(&text);
    if still_unsupported {
        result.warnings.push(format!(
            "{file_name} 含自定义 core shader 代码，无法与官方 1.21.10 逐行对齐，已放弃并回退到原版着色器（知识库 §6.2：宁可放弃不要猜）。"
        ));
        result.dropped_names.push(base_name.to_string());
        result.deletions.insert(path.to_string());
        return Ok(());
    }
    if upgraded != text {
        result.replacements.insert(
            format!("assets/{ns}/shaders/core/{new_base_name}{ext}"),
            upgraded.into_bytes(),
        );
        if new_base_name != base_name {
            result.deletions.insert(path.to_string());
        }
        result.migrated.push(format!("{new_base_name} (auto)"));
    }
    Ok(())
}

pub fn mechanical_upgrade(text: &str) -> (String, bool) {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let without_version = version_re().replace_all(body, "").into_owned();
    let mut result = format!("#version 330\n{without_version}");

    result = moj_import_re()
        .replace_all(&result, |caps: &regex::Captures| {
            let full = caps.get(0).unwrap().as_str();
            if full.contains(':') {
                full.to_string()
            } else {
                format!("#moj_import <minecraft:{}.glsl>", &caps[1])
            }
        })
        .into_owned();

    let nl = detect_newline(&result);
    if result.contains("fog_distance(") {
        let fog_outs = "out float sphericalVertexDistance;\r\nout float cylindricalVertexDistance;\r\n"
            .replace("\r\n", nl);
        let fog_assigns = "sphericalVertexDistance = fog_spherical_distance(Position);\r\n    cylindricalVertexDistance = fog_cylindrical_distance(Position);"
            .replace("\r\n", nl);
        result = replace_once(&result, "out float vertexDistance;", &fog_outs);
        result = replace_once(
            &result,
            "vertexDistance = fog_distance(ModelViewMat, Position, FogShape);",
            &fog_assigns,
        );
    }

    let mut removed = false;
    for re in uniform_regexes() {
        let before = result.clone();
        result = re.replace_all(&result, "").into_owned();
        if result != before {
            removed = true;
        }
    }

    {
        let nl = detect_newline(&result);
        let mut imports = String::new();
        if (removed
            && (result.contains("ModelViewMat")
                || result.contains("FogShape")
                || result.contains("IViewRotMat")
                || result.contains("ColorModulator")))
            || (!result.contains("dynamictransforms.glsl")
                && (result.contains("ColorModulator")
                    || result.contains("ModelViewMat")
                    || result.contains("FogShape")
                    || result.contains("IViewRotMat")))
        {
            imports.push_str(&format!("#moj_import <minecraft:dynamictransforms.glsl>{nl}"));
        }
        if (removed && result.contains("ProjMat"))
            || (!result.contains("projection.glsl") && result.contains("ProjMat"))
        {
            imports.push_str(&format!("#moj_import <minecraft:projection.glsl>{nl}"));
        }
        result = insert_after_last_import(&result, &imports, nl);
    }

    let still_unsupported = result.contains("fog_distance(")
        || result.contains("FogShape")
        || result.contains("IViewRotMat");

    if !result.ends_with('\n') {
        result.push('\n');
    }

    (result, still_unsupported)
}

fn detect_newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn replace_once(text: &str, needle: &str, replacement: &str) -> String {
    match text.find(needle) {
        Some(idx) => format!("{}{}{}", &text[..idx], replacement, &text[idx + needle.len()..]),
        None => text.to_string(),
    }
}

fn insert_after_last_import(text: &str, imports: &str, nl: &str) -> String {
    if imports.is_empty() {
        return text.to_string();
    }
    let last_end = moj_import_re()
        .find_iter(text)
        .map(|m| m.end())
        .last();
    let Some(mut at) = last_end else {
        return match text.find('\n') {
            Some(line_end) => format!("{}{}{}", &text[..line_end + 1], imports, &text[line_end + 1..]),
            None => format!("{text}{nl}{imports}"),
        };
    };
    let bytes = text.as_bytes();
    while at < bytes.len() && (bytes[at] == b'\r' || bytes[at] == b'\n') {
        at += 1;
        if bytes[at - 1] == b'\n' {
            break;
        }
    }
    format!("{}{}{}", &text[..at], imports, &text[at..])
}

fn bytes_equal_loose(a: &[u8], b: &[u8]) -> bool {
    if a == b {
        return true;
    }
    let a_lossy = String::from_utf8_lossy(a);
    let b_lossy = String::from_utf8_lossy(b);
    let sa = ws_re().replace_all(&a_lossy, " ");
    let sb = ws_re().replace_all(&b_lossy, " ");
    sa.trim() == sb.trim()
}
