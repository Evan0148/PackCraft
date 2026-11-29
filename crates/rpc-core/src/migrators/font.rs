use regex::Regex;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::io::PackSource;
use crate::migrators::cff_to_ttf::convert_cff_to_ttf;

const REFERENCE_PROVIDERS: &str = concat!(
    "        {\n",
    "            \"type\": \"reference\",\n",
    "            \"id\": \"minecraft:include/space\"\n",
    "        },\n",
    "        {\n",
    "            \"type\": \"reference\",\n",
    "            \"id\": \"minecraft:include/default\",\n",
    "            \"filter\": {\n",
    "                \"uniform\": false\n",
    "            }\n",
    "        },\n",
    "        {\n",
    "            \"type\": \"reference\",\n",
    "            \"id\": \"minecraft:include/unifont\"\n",
    "        },"
);

pub struct FontReplacement {
    pub bytes: Vec<u8>,
    pub extra_files: Vec<(String, Vec<u8>)>,
    pub deletions: Vec<String>,
}

pub enum FontOutcome {
    Replace(FontReplacement),
    Delete,
}

fn providers_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#""providers"\s*:\s*\["#).unwrap())
}

pub fn is_font_default(path: &str) -> bool {
    path.starts_with("assets/") && path.ends_with("/font/default.json")
}

pub fn migrate(
    path: &str,
    bytes: &[u8],
    source: &dyn PackSource,
    modern_engine: bool,
    font_size: Option<f32>,
    warnings: &mut Vec<String>,
) -> Option<FontOutcome> {
    if !is_font_default(path) {
        return None;
    }

    let has_bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let slice = if has_bom { &bytes[3..] } else { bytes };
    let Ok(mut root) = serde_json::from_slice::<Value>(slice) else {
        warnings.push(format!("{path} 不是严格 JSON，字体仅做 reference provider 插入。"));
        return add_references_preserving(path, bytes, modern_engine, warnings);
    };
    let Some(obj) = root.as_object_mut() else {
        return None;
    };

    let ns = path
        .strip_prefix("assets/")
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("minecraft");
    let font_dir = format!("assets/{ns}/font/");
    let mut changed = false;
    let mut dropped = 0usize;
    let mut has_ttf = false;
    let mut extra_files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut original_files: Vec<String> = Vec::new();
    let mut converted: HashMap<String, Option<(String, Vec<u8>)>> = HashMap::new();
    let mut used_conversions: HashSet<String> = HashSet::new();
    let mut failed_conversions: HashSet<String> = HashSet::new();

    if let Some(Value::Array(providers)) = obj.get_mut("providers") {
        let mut kept = Vec::with_capacity(providers.len());
        for mut provider in providers.drain(..) {
            let keep = match provider.get("type").and_then(Value::as_str) {
                Some("ttf") => {
                    has_ttf = true;
                    if let Some(size) = font_size {
                        let old_size = provider
                            .get("size")
                            .and_then(Value::as_f64)
                            .unwrap_or(14.0) as f32;
                        if size >= 1.0 && old_size > 0.0 {
                            provider["size"] = json!(size);
                            if let Some(Value::Array(shift)) = provider.get_mut("shift")
                                && shift.len() == 2
                            {
                                let scale = size / old_size;
                                for value in shift.iter_mut() {
                                    if let Some(number) = value.as_f64() {
                                        *value = json!((number as f32 * scale) as f64);
                                    }
                                }
                            }
                            changed = true;
                        }
                    }
                    let file = provider
                        .get("file")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let resolved = resolve_font_file(&file, &font_dir);
                    match source.read_entry(&resolved) {
                        Ok(data) if is_true_type(&data) => true,
                        Ok(data) if modern_engine => {
                            if !converted.contains_key(&resolved) {
                                let converted_ttf = convert_cff_to_ttf(&data).ok().map(|ttf| {
                                    let name = unique_ttf_name(&file, &font_dir, source, &converted);
                                    (name, ttf)
                                });
                                converted.insert(resolved.clone(), converted_ttf);
                            }
                            match converted.get(&resolved).cloned().flatten() {
                                Some((new_name, _)) => {
                                    provider["file"] = Value::String(new_name);
                                    if used_conversions.insert(resolved.clone()) {
                                        warnings.push(format!(
                                            "{path}: 字体 {file} 为 CFF/OTF，已自动转换为 TrueType（glyf）并保留该字体。"
                                        ));
                                    }
                                    changed = true;
                                    true
                                }
                                None => {
                                    if failed_conversions.insert(resolved.clone()) {
                                        warnings.push(format!(
                                            "{path}: 字体 {file}（{}）无法转换为 TrueType；已移除该 provider（Minecraft 1.21.9+ 无法加载 CFF）。",
                                            font_flavor(&data)
                                        ));
                                    }
                                    false
                                }
                            }
                        }
                        Ok(_) => true,
                        Err(_) => {
                            warnings.push(format!(
                                "{path}: 字体文件 {resolved} 不存在；已移除该 provider（否则整个默认字体会加载失败）。"
                            ));
                            false
                        }
                    }
                }
                _ => true,
            };
            if keep {
                kept.push(provider);
            } else {
                dropped += 1;
            }
        }
        *providers = kept;
    }

    for (source_path, entry) in converted {
        if used_conversions.contains(&source_path)
            && let Some((name, ttf)) = entry
        {
            extra_files.push((resolve_font_file(&name, &font_dir), ttf));
            original_files.push(source_path);
        }
    }

    if !changed && dropped == 0 && !has_ttf {
        return add_references_preserving(path, bytes, modern_engine, warnings);
    }

    let has_reference = obj
        .get("providers")
        .and_then(Value::as_array)
        .is_some_and(|arr| {
            arr.iter()
                .any(|p| p.get("type").and_then(Value::as_str) == Some("reference"))
        });
    if modern_engine && !has_reference {
        let references = vec![
            json!({"type": "reference", "id": "minecraft:include/space"}),
            json!({"type": "reference", "id": "minecraft:include/default", "filter": {"uniform": false}}),
            json!({"type": "reference", "id": "minecraft:include/unifont"}),
        ];
        let mut providers = obj
            .remove("providers")
            .and_then(|value| match value {
                Value::Array(existing) => Some(existing),
                _ => None,
            })
            .unwrap_or_default();
        providers.extend(references);
        obj.insert("providers".to_string(), Value::Array(providers));
        changed = true;
        warnings.push(format!(
            "{path} 已追加三个 reference provider（置于自定义字体之后，作为缺字回退）。"
        ));
    }

    if !changed && dropped == 0 {
        return None;
    }

    let providers_empty = obj
        .get("providers")
        .and_then(Value::as_array)
        .is_some_and(|arr| arr.is_empty());
    if providers_empty {
        warnings.push(format!(
            "{path}: 所有字体 provider 均不可用，已移除该字体定义，回退原版字体。"
        ));
        return Some(FontOutcome::Delete);
    }

    let mut deletions = Vec::new();
    for original in original_files {
        if !referenced_by_other_font(source, path, &original, &font_dir) {
            deletions.push(original);
        }
    }

    let mut out = serde_json::to_vec_pretty(&root).ok()?;
    out.push(b'\n');
    if has_bom {
        let mut with_bom = Vec::with_capacity(out.len() + 3);
        with_bom.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        with_bom.extend_from_slice(&out);
        out = with_bom;
    }
    Some(FontOutcome::Replace(FontReplacement {
        bytes: out,
        extra_files,
        deletions,
    }))
}

fn add_references_preserving(
    path: &str,
    bytes: &[u8],
    modern_engine: bool,
    warnings: &mut Vec<String>,
) -> Option<FontOutcome> {
    if !modern_engine {
        return None;
    }

    let has_bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let slice = if has_bom { &bytes[3..] } else { bytes };
    let text = String::from_utf8_lossy(slice)
        .replace("\r\n", "\n")
        .replace('\r', "\n");

    if text.contains("minecraft:include/space") {
        warnings.push(format!("{path} 已包含 reference providers，未重复插入。"));
        return None;
    }

    let out_text = if let Some(m) = providers_re().find(&text) {
        let mut s = String::with_capacity(text.len() + REFERENCE_PROVIDERS.len() + 4);
        s.push_str(&text[..m.start()]);
        s.push_str(m.as_str());
        s.push('\n');
        s.push_str(REFERENCE_PROVIDERS);
        s.push_str(&text[m.end()..]);
        warnings.push(format!(
            "{path} 已前置三个 reference provider（space/default/unifont）。"
        ));
        if s.ends_with('\n') {
            s
        } else {
            format!("{s}\n")
        }
    } else {
        warnings.push(format!(
            "{path} 没有可识别的 providers 数组，已重建文件并前置 reference providers（请人工检查）。"
        ));
        format!("{{\n    \"providers\": [\n{REFERENCE_PROVIDERS}\n\n    ]\n}}\n")
    };

    let payload = out_text.into_bytes();
    let mut out = Vec::with_capacity(payload.len() + 3);
    if has_bom {
        out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    out.extend_from_slice(&payload);
    Some(FontOutcome::Replace(FontReplacement {
        bytes: out,
        extra_files: Vec::new(),
        deletions: Vec::new(),
    }))
}

fn unique_ttf_name(
    file: &str,
    font_dir: &str,
    source: &dyn PackSource,
    converted: &HashMap<String, Option<(String, Vec<u8>)>>,
) -> String {
    let (prefix, tail) = match file.split_once(':') {
        Some((ns, rest)) => (Some(ns), rest),
        None => (None, file),
    };
    let (dir, name) = match tail.rfind('/') {
        Some(index) => (&tail[..=index], &tail[index + 1..]),
        None => ("", tail),
    };
    let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
    let mut candidate = format!("{dir}{stem}.ttf");
    let mut counter = 1;
    loop {
        let full = match prefix {
            Some(ns) => format!("{ns}:{candidate}"),
            None => candidate.clone(),
        };
        let path = resolve_font_file(&full, font_dir);
        let taken = converted.values().filter_map(|entry| entry.as_ref()).any(
            |(name, _)| resolve_font_file(name, font_dir) == path,
        );
        if !source.exists(&path) && !taken {
            return full;
        }
        counter += 1;
        candidate = format!("{dir}{stem}-glyf{counter}.ttf");
    }
}

fn referenced_by_other_font(
    source: &dyn PackSource,
    current: &str,
    original_path: &str,
    font_dir: &str,
) -> bool {
    let file_name = original_path.strip_prefix(font_dir).unwrap_or(original_path);
    source
        .entries()
        .into_iter()
        .map(|entry| entry.path)
        .filter(|p| {
            p.starts_with("assets/") && p.contains("/font/") && p.ends_with(".json") && p != current
        })
        .any(|p| {
            source
                .read_text(&p)
                .map(|text| text.contains(file_name))
                .unwrap_or(false)
        })
}

fn resolve_font_file(file: &str, font_dir: &str) -> String {
    if let Some((ns, tail)) = file.split_once(':') {
        format!("assets/{ns}/{tail}")
    } else {
        format!("{font_dir}{file}")
    }
}

fn is_true_type(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x00, 0x01, 0x00, 0x00]) || bytes.starts_with(b"true")
}

fn font_flavor(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"OTTO") {
        "CFF/OTF"
    } else if bytes.starts_with(b"ttcf") {
        "TrueType Collection"
    } else if bytes.starts_with(b"wOFF") || bytes.starts_with(b"wOF2") {
        "WOFF"
    } else {
        "未知格式"
    }
}
