use std::collections::HashSet;
use serde_json::Value;

use crate::error::{CancellationToken, RpcResult};
use crate::io::PackSource;
use crate::resources::PackAssetCatalog;

#[derive(Debug, Clone, Default)]
pub struct SoundDiagnosticsResult {
    pub warnings: Vec<String>,
    pub ogg_count: usize,
    pub custom_unreferenced_count: usize,
    pub missing_reference_count: usize,
    pub dead_resource_count: usize,
    pub wrong_format_count: usize,
}

const KNOWN_AUDIO_EXTENSIONS: &[&str] = &[".ogg", ".wav", ".mp3", ".flac", ".m4a", ".fsb"];

pub fn diagnose(source: &dyn PackSource, ct: &CancellationToken) -> RpcResult<SoundDiagnosticsResult> {
    let mut result = SoundDiagnosticsResult::default();
    let entries: Vec<String> = source.entries().into_iter().map(|e| e.path).collect();
    let entry_set_ci: HashSet<String> = entries.iter().map(|s| s.to_ascii_lowercase()).collect();

    let mut audio_files = Vec::new();
    for path in &entries {
        ct.check()?;
        if !path.starts_with("assets/") {
            continue;
        }
        let Some(idx) = path.find("/sounds/") else {
            continue;
        };
        let rel = &path[idx + "/sounds/".len()..];
        let ext = match rel.rfind('.') {
            Some(dot) => rel[dot..].to_ascii_lowercase(),
            None => String::new(),
        };

        if !KNOWN_AUDIO_EXTENSIONS.contains(&ext.as_str()) {
            if rel.to_ascii_lowercase().starts_with("lang/") {
                result.dead_resource_count += 1;
                result.warnings.push(format!(
                    "{path}: sounds/lang/ 目录不是有效的音效位置（原版音效字幕在 lang/*.json 的 subtitle_* 键中），原版不读取此文件，已原样保留。"
                ));
            }
            continue;
        }
        if rel.to_ascii_lowercase().starts_with("lang/") {
            result.dead_resource_count += 1;
            result.warnings.push(format!(
                "{path}: sounds/lang/ 目录不是有效的音效位置，原版不读取此文件，已原样保留。"
            ));
            continue;
        }

        audio_files.push(path.clone());
        if ext == ".ogg" {
            result.ogg_count += 1;
        } else {
            result.wrong_format_count += 1;
            let trimmed_ext = ext.trim_start_matches('.');
            result.warnings.push(format!(
                "{path}: Minecraft 仅支持 .ogg 音频（Vorbis），此文件为 .{trimmed_ext}，不会被读取。请转码为 ogg（如 ffmpeg -i in.wav -c:a libvorbis out.ogg）。"
            ));
        }
    }

    for path in &entries {
        let lower = path.to_ascii_lowercase();
        if path.contains("/sound/")
            && (lower.ends_with(".ogg") || lower.ends_with(".wav") || lower.ends_with(".mp3"))
        {
            result.dead_resource_count += 1;
            result.warnings.push(format!(
                "{path}: sound/（单数）目录不是有效的音效位置（正确目录为 sounds/），原版不读取此文件。"
            ));
        }
    }

    let vanilla_sounds = PackAssetCatalog::vanilla_sound_paths();
    let mut referenced_paths = HashSet::new();

    for path in &entries {
        ct.check()?;
        if !path.starts_with("assets/") || !path.ends_with("/sounds.json") {
            continue;
        }
        let ns = &path["assets/".len()..path.len() - "/sounds.json".len()];
        let text = source.read_text(path)?;
        match serde_json::from_str::<Value>(&text) {
            Ok(root) => {
                let Some(events) = root.get("sounds").and_then(|v| v.as_object()) else {
                    continue;
                };
                for def in events.values() {
                    let Some(def_obj) = def.as_object() else {
                        continue;
                    };
                    let mut sound_list = Vec::new();
                    if let Some(arr) = def_obj.get("sounds").and_then(|v| v.as_array()) {
                        sound_list.extend(arr.iter().cloned());
                    } else if let Some(single) = def_obj.get("sound")
                        && single.is_string()
                    {
                        sound_list.push(single.clone());
                    }
                    for s in sound_list {
                        let name = match &s {
                            Value::String(sv) => Some(sv.as_str()),
                            Value::Object(so) => so.get("name").and_then(|v| v.as_str()),
                            _ => None,
                        };
                        if let Some(n) = name
                            && !n.is_empty()
                        {
                            referenced_paths.insert(resolve_sound_path(ns, n).to_ascii_lowercase());
                        }
                    }
                }
            }
            Err(e) => {
                result.warnings.push(format!(
                    "{path}: sounds.json 解析失败（{e}），跳过引用完整性检查。"
                ));
            }
        }
    }

    for ref_path in &referenced_paths {
        if !entry_set_ci.contains(ref_path) {
            result.missing_reference_count += 1;
            result.warnings.push(format!(
                "{ref_path}: sounds.json 引用了此音效，但包内不存在该文件——播放该事件时会缺音（无声）。"
            ));
        }
    }

    for audio in &audio_files {
        let lower = audio.to_ascii_lowercase();
        if referenced_paths.contains(&lower) {
            continue;
        }
        if vanilla_sounds.contains(&lower) {
            continue;
        }
        result.custom_unreferenced_count += 1;
        result.warnings.push(format!(
            "{audio}: 自定义音效路径（原版不存在），且未被任何 sounds.json 引用——该音效永远不会被播放。需要在 sounds.json 中定义引用它的事件（同名路径替换仅对原版已有路径生效）。"
        ));
    }

    Ok(result)
}

fn resolve_sound_path(ns: &str, name: &str) -> String {
    let rest = name.replace('\\', "/");
    let (sound_ns, mut sound_name) = match rest.find(':') {
        Some(colon) => (&rest[..colon], rest[colon + 1..].to_string()),
        None => (ns, rest),
    };
    let lower = sound_name.to_ascii_lowercase();
    if !lower.ends_with(".ogg") && !lower.ends_with(".wav") {
        sound_name.push_str(".ogg");
    }
    format!("assets/{sound_ns}/sounds/{sound_name}")
}
