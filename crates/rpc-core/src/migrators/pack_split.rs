use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;

use serde_json::{Map, Value, json};

use crate::contracts::{
    ConversionProgress, ConversionStage, SplitAnalysis, SplitGroup, SplitGroupInfo, SplitOptions,
    SplitOutput, SplitResult,
};
use crate::error::{CancellationToken, RpcError, RpcResult};
use crate::imaging::{RgbaImage, png_codec};
use crate::io::{OutputEntry, PackSource, PackSourceFactory, PackWriter};
use crate::migrators::font;
use crate::target_profile::{TargetProfile, TargetProfiles};

use super::overlay_builder;

struct GroupPlan {
    entries: Vec<OutputEntry>,
    bytes: u64,
}

pub fn analyze(input_path: &str, target: &str) -> RpcResult<SplitAnalysis> {
    let source = PackSourceFactory::open(input_path)?;
    let profile = TargetProfiles::get(target)?;
    let ct = CancellationToken::new();
    let mut warnings = Vec::new();
    let plans = build_plans(source.as_ref(), &profile, &ct, &mut warnings)?;
    let groups = SplitGroup::ALL
        .iter()
        .map(|group| {
            let (files, bytes) = plans
                .get(group)
                .map(|plan| (plan.entries.len(), plan.bytes))
                .unwrap_or((0, 0));
            SplitGroupInfo {
                group: *group,
                label: group.label().to_string(),
                files,
                bytes,
            }
        })
        .collect();
    Ok(SplitAnalysis {
        input_path: input_path.to_string(),
        source_pack_format: read_pack_format(source.as_ref()),
        groups,
        warnings,
    })
}

pub fn run(
    options: &SplitOptions,
    mut progress: Option<&mut dyn FnMut(ConversionProgress)>,
    ct: &CancellationToken,
) -> RpcResult<SplitResult> {
    if options.output_dir.trim().is_empty() {
        return Err(RpcError::InvalidOperation("缺少输出目录。".to_string()));
    }
    let source = PackSourceFactory::open(&options.input_path)?;
    let profile = TargetProfiles::get(&options.target)?;
    let mut warnings = Vec::new();

    report(
        &mut progress,
        ConversionStage::Analyzing,
        "分析功能分组…",
        0.05,
    );
    let plans = build_plans(source.as_ref(), &profile, ct, &mut warnings)?;

    let mut selected: Vec<SplitGroup> = SplitGroup::ALL
        .iter()
        .copied()
        .filter(|group| {
            (options.groups.is_empty() || options.groups.contains(group))
                && plans.get(group).is_some_and(|plan| !plan.entries.is_empty())
        })
        .collect();
    if selected.is_empty() {
        return Err(RpcError::InvalidOperation(
            "没有可导出的功能分组（未检测到选中功能的资源）。".to_string(),
        ));
    }
    selected.sort_by_key(|group| SplitGroup::ALL.iter().position(|g| g == group));

    fs::create_dir_all(&options.output_dir)?;
    let stem = sanitize_stem(Path::new(&options.input_path));
    let source_desc = source_description(source.as_ref());
    let mut outputs = Vec::new();

    if options.separate {
        let total = selected.len() as f64;
        for (index, group) in selected.iter().enumerate() {
            ct.check()?;
            let plan = &plans[group];
            let output_path = Path::new(&options.output_dir).join(format!("{stem}-{}.zip", group.slug()));
            let description = options
                .description
                .clone()
                .filter(|text| !text.trim().is_empty())
                .unwrap_or_else(|| format!("{source_desc} · {} 覆盖包", group.label()));
            report(
                &mut progress,
                ConversionStage::Packing,
                &format!("写出「{}」覆盖包…", group.label()),
                0.1 + 0.85 * (index as f64 / total),
            );
            write_pack(
                source.as_ref(),
                plan,
                &profile,
                &description,
                options.icon_path.as_deref(),
                &output_path,
                ct,
            )?;
            outputs.push(SplitOutput {
                group: Some(*group),
                path: output_path.to_string_lossy().into_owned(),
                files: plan.entries.len(),
            });
        }
    } else {
        let mut merged: BTreeMap<String, OutputEntry> = BTreeMap::new();
        for group in &selected {
            for entry in &plans[group].entries {
                merged.insert(entry.path().to_string(), entry.clone());
            }
        }
        let plan = GroupPlan {
            entries: merged.into_values().collect(),
            bytes: 0,
        };
        let output_path = Path::new(&options.output_dir).join(format!("{stem}-overlay.zip"));
        let description = options
            .description
            .clone()
            .filter(|text| !text.trim().is_empty())
            .unwrap_or_else(|| format!("{source_desc} · 覆盖包"));
        report(
            &mut progress,
            ConversionStage::Packing,
            "写出合并覆盖包…",
            0.6,
        );
        write_pack(
            source.as_ref(),
            &plan,
            &profile,
            &description,
            options.icon_path.as_deref(),
            &output_path,
            ct,
        )?;
        outputs.push(SplitOutput {
            group: None,
            path: output_path.to_string_lossy().into_owned(),
            files: plan.entries.len(),
        });
    }

    report(&mut progress, ConversionStage::Done, "分离完成", 1.0);
    Ok(SplitResult { outputs, warnings })
}

fn build_plans(
    source: &dyn PackSource,
    profile: &TargetProfile,
    ct: &CancellationToken,
    warnings: &mut Vec<String>,
) -> RpcResult<BTreeMap<SplitGroup, GroupPlan>> {
    let entries = source.entries();
    let mut lengths: HashMap<String, u64> = HashMap::with_capacity(entries.len());
    for entry in &entries {
        lengths.insert(entry.path.clone(), entry.length);
    }
    let mut plans: BTreeMap<SplitGroup, GroupPlan> = BTreeMap::new();
    let mut hud_items: Vec<String> = Vec::new();

    for entry in &entries {
        ct.check()?;
        let path = &entry.path;
        if path.ends_with(".mcmeta") {
            continue;
        }
        if path.starts_with("assets/") && path.contains("/items/") && path.ends_with(".json") {
            let is_hud = source
                .read_text(path)
                .map(|text| text.contains("rpc_builtin_hud"))
                .unwrap_or(false);
            if is_hud {
                hud_items.push(path.clone());
                continue;
            }
        }
        if let Some(group) = classify(path) {
            push_copy(&mut plans, group, path, entry.length);
        }
    }

    for path in hud_items {
        let length = lengths.get(&path).copied().unwrap_or(0);
        push_copy(&mut plans, SplitGroup::Hud, &path, length);
    }

    add_cit_closure(source, &mut plans, &lengths, ct)?;
    add_png_mcmeta(source, &mut plans, &lengths);
    reencode_disguised_pngs(source, &mut plans, warnings);
    rebuild_font_plan(source, profile, &mut plans, &lengths, warnings)?;
    prune_crosshair_icons(&mut plans, &lengths, warnings);
    if profile.use_item_definitions
        && plans
            .get(&SplitGroup::Cit)
            .is_some_and(|plan| plan.entries.iter().any(|entry| entry.path().contains("/optifine/cit/")))
    {
        warnings.push(
            "CIT / 物品：包含 optifine/cit 规则，需要 OptiFine 或 CitResewn 类客户端；1.21.4+ 原版会忽略（如需纯原版请先转换该包）。"
                .to_string(),
        );
    }
    Ok(plans)
}

fn classify(path: &str) -> Option<SplitGroup> {
    let lower = path.to_ascii_lowercase();
    if lower.contains("/textures/gui/sprites/hud/crosshair")
        || lower.ends_with("/textures/gui/icons.png")
    {
        return Some(SplitGroup::Crosshair);
    }
    if lower.contains("/optifine/sky/")
        || lower.ends_with("/optifine/sky.properties")
        || lower.contains("/textures/environment/")
    {
        return Some(SplitGroup::Sky);
    }
    if (lower.contains("/textures/misc/") && lower.contains("glint"))
        || lower.contains("/shaders/core/rendertype_glint")
        || lower.contains("/shaders/core/rendertype_entity_glint")
        || lower.ends_with("/rpc/glint-settings.json")
    {
        return Some(SplitGroup::Glint);
    }
    if lower.ends_with("/shaders/core/rendertype_lines.vsh")
        || lower.ends_with("/shaders/core/rendertype_lines.fsh")
        || lower.ends_with("/shaders/core/rendertype_lines.json")
        || lower.ends_with("/rpc/line-colors.json")
    {
        return Some(SplitGroup::Lines);
    }
    if is_sound_path(&lower) {
        return Some(SplitGroup::Sound);
    }
    if lower.contains("/font/") {
        return Some(SplitGroup::Font);
    }
    if lower.contains("/swordhud/") || lower.contains("/rpc/builtin-overlays/") {
        return Some(SplitGroup::Hud);
    }
    if lower.contains("/optifine/cit/") || lower.contains("/items/") || lower.contains("/models/item/")
    {
        return Some(SplitGroup::Cit);
    }
    None
}

fn is_sound_path(lower: &str) -> bool {
    if !lower.starts_with("assets/") {
        return false;
    }
    let mut parts = lower.split('/');
    let _assets = parts.next();
    let _namespace = parts.next();
    if parts.next() == Some("sounds") {
        return true;
    }
    lower.ends_with("/sounds.json") && lower.matches('/').count() == 2
}

fn push_copy(
    plans: &mut BTreeMap<SplitGroup, GroupPlan>,
    group: SplitGroup,
    path: &str,
    length: u64,
) {
    let plan = plans.entry(group).or_insert_with(|| GroupPlan {
        entries: Vec::new(),
        bytes: 0,
    });
    if plan.entries.iter().any(|entry| entry.path() == path) {
        return;
    }
    plan.entries.push(OutputEntry::CopyFromInput {
        path: path.to_string(),
        source_path: path.to_string(),
    });
    plan.bytes += length;
}

fn add_cit_closure(
    source: &dyn PackSource,
    plans: &mut BTreeMap<SplitGroup, GroupPlan>,
    lengths: &HashMap<String, u64>,
    ct: &CancellationToken,
) -> RpcResult<()> {
    let Some(plan) = plans.get(&SplitGroup::Cit) else {
        return Ok(());
    };
    let mut model_queue: Vec<String> = plan
        .entries
        .iter()
        .map(|entry| entry.path().to_string())
        .filter(|path| path.contains("/models/") && path.ends_with(".json"))
        .collect();
    let items: Vec<String> = plan
        .entries
        .iter()
        .map(|entry| entry.path().to_string())
        .filter(|path| path.contains("/items/") && path.ends_with(".json"))
        .collect();
    let mut textures: HashSet<String> = HashSet::new();
    let mut seen_models: HashSet<String> = HashSet::new();

    for path in items {
        ct.check()?;
        let Ok(text) = source.read_text(&path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        collect_model_refs(&value, &mut model_queue);
    }

    while let Some(path) = model_queue.pop() {
        ct.check()?;
        if !seen_models.insert(path.clone()) || !source.exists(&path) {
            continue;
        }
        let Ok(text) = source.read_text(&path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if let Some(parent) = value.get("parent").and_then(Value::as_str)
            && let Some(parent_path) = model_path(parent)
            && source.exists(&parent_path)
        {
            let length = lengths.get(&parent_path).copied().unwrap_or(0);
            push_copy(plans, SplitGroup::Cit, &parent_path, length);
            model_queue.push(parent_path);
        }
        if let Some(Value::Object(map)) = value.get("textures") {
            for texture in map.values() {
                if let Some(id) = texture.as_str() {
                    resolve_texture(id, map, &mut textures);
                }
            }
        }
    }

    for texture in textures {
        if !source.exists(&texture) {
            continue;
        }
        let length = lengths.get(&texture).copied().unwrap_or(0);
        push_copy(plans, SplitGroup::Cit, &texture, length);
        let meta = format!("{texture}.mcmeta");
        if source.exists(&meta) {
            let meta_length = lengths.get(&meta).copied().unwrap_or(0);
            push_copy(plans, SplitGroup::Cit, &meta, meta_length);
        }
    }
    Ok(())
}

fn collect_model_refs(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let Some(model) = map.get("model").and_then(Value::as_str)
                && let Some(path) = model_path(model)
            {
                out.push(path);
            }
            for child in map.values() {
                collect_model_refs(child, out);
            }
        }
        Value::Array(items) => {
            for child in items {
                collect_model_refs(child, out);
            }
        }
        _ => {}
    }
}

fn model_path(id: &str) -> Option<String> {
    let (ns, tail) = id.split_once(':').unwrap_or(("minecraft", id));
    if tail.is_empty() {
        return None;
    }
    Some(format!("assets/{ns}/models/{tail}.json"))
}

fn texture_path(id: &str) -> String {
    let (ns, tail) = id.split_once(':').unwrap_or(("minecraft", id));
    if tail.ends_with(".png") {
        format!("assets/{ns}/textures/{tail}")
    } else {
        format!("assets/{ns}/textures/{tail}.png")
    }
}

fn resolve_texture(id: &str, map: &Map<String, Value>, out: &mut HashSet<String>) {
    if let Some(key) = id.strip_prefix('#') {
        if let Some(next) = map.get(key).and_then(Value::as_str)
            && next != id
        {
            resolve_texture(next, map, out);
        }
    } else {
        out.insert(texture_path(id));
    }
}

fn add_png_mcmeta(
    source: &dyn PackSource,
    plans: &mut BTreeMap<SplitGroup, GroupPlan>,
    lengths: &HashMap<String, u64>,
) {
    let mut additions: Vec<(SplitGroup, String)> = Vec::new();
    for (group, plan) in plans.iter() {
        for entry in &plan.entries {
            if entry.path().ends_with(".png") {
                let meta = format!("{}.mcmeta", entry.path());
                if source.exists(&meta) {
                    additions.push((*group, meta));
                }
            }
        }
    }
    for (group, meta) in additions {
        let length = lengths.get(&meta).copied().unwrap_or(0);
        push_copy(plans, group, &meta, length);
    }
}

fn reencode_disguised_pngs(
    source: &dyn PackSource,
    plans: &mut BTreeMap<SplitGroup, GroupPlan>,
    warnings: &mut Vec<String>,
) {
    for plan in plans.values_mut() {
        for entry in plan.entries.iter_mut() {
            if !entry.path().ends_with(".png") {
                continue;
            }
            let path = entry.path().to_string();
            let bytes = match entry {
                OutputEntry::CopyFromInput { source_path, .. } => {
                    source.read_entry(source_path).ok()
                }
                OutputEntry::Bytes { .. } => None,
            };
            let Some(bytes) = bytes else {
                continue;
            };
            if !bytes.starts_with(&[0xFF, 0xD8]) {
                continue;
            }
            let Some((image, _, _)) = RgbaImage::try_decode(&bytes) else {
                warnings.push(format!("{path}：伪装 JPEG 无法解码，已原样保留。"));
                continue;
            };
            let png = png_codec::encode(&image, true);
            *entry = OutputEntry::Bytes {
                path: path.clone(),
                data: png,
            };
            warnings.push(format!("{path}：伪装 JPEG 已重编码为 PNG。"));
        }
    }
}

fn rebuild_font_plan(
    source: &dyn PackSource,
    profile: &TargetProfile,
    plans: &mut BTreeMap<SplitGroup, GroupPlan>,
    lengths: &HashMap<String, u64>,
    warnings: &mut Vec<String>,
) -> RpcResult<()> {
    let Some(plan) = plans.get_mut(&SplitGroup::Font) else {
        return Ok(());
    };
    let mut replacements: HashMap<String, Vec<u8>> = HashMap::new();
    let mut extra: Vec<(String, Vec<u8>)> = Vec::new();
    let mut deletions: HashSet<String> = HashSet::new();
    let paths: Vec<String> = plan
        .entries
        .iter()
        .map(|entry| entry.path().to_string())
        .collect();
    for path in paths {
        if !path.ends_with("/font/default.json") {
            continue;
        }
        let raw = source.read_entry(&path)?;
        match font::migrate(&path, &raw, source, profile.use_font_reference, None, warnings) {
            Some(font::FontOutcome::Replace(replacement)) => {
                replacements.insert(path, replacement.bytes);
                extra.extend(replacement.extra_files);
                deletions.extend(replacement.deletions);
            }
            Some(font::FontOutcome::Delete) => {
                deletions.insert(path);
            }
            None => {}
        }
    }

    let mut entries = Vec::new();
    let mut bytes = 0u64;
    for entry in plan.entries.drain(..) {
        let path = entry.path().to_string();
        if deletions.contains(&path) {
            continue;
        }
        if let Some(data) = replacements.remove(&path) {
            bytes += data.len() as u64;
            entries.push(OutputEntry::Bytes { path, data });
        } else {
            bytes += lengths.get(&path).copied().unwrap_or(0);
            entries.push(entry);
        }
    }
    for (path, data) in extra {
        bytes += data.len() as u64;
        entries.push(OutputEntry::Bytes { path, data });
    }
    plan.entries = entries;
    plan.bytes = bytes;
    Ok(())
}

fn prune_crosshair_icons(
    plans: &mut BTreeMap<SplitGroup, GroupPlan>,
    lengths: &HashMap<String, u64>,
    warnings: &mut Vec<String>,
) {
    let Some(plan) = plans.get_mut(&SplitGroup::Crosshair) else {
        return;
    };
    let has_sprite = plan
        .entries
        .iter()
        .any(|entry| entry.path().contains("/gui/sprites/hud/crosshair"));
    if has_sprite {
        let before = plan.entries.len();
        plan.entries
            .retain(|entry| !entry.path().ends_with("/textures/gui/icons.png"));
        if plan.entries.len() != before {
            plan.bytes = plan
                .entries
                .iter()
                .map(|entry| lengths.get(entry.path()).copied().unwrap_or(0))
                .sum();
            warnings.push(
                "准星：检测到 1.20.2+ 独立 sprite，已忽略旧版 icons.png（避免覆盖其他 GUI 图标）。"
                    .to_string(),
            );
        }
    } else if plan
        .entries
        .iter()
        .any(|entry| entry.path().ends_with("/textures/gui/icons.png"))
    {
        warnings.push(
            "准星：仅找到旧版 icons.png，会连同其他 GUI 图标一起覆盖；建议在 1.20.2+ 包中使用独立 crosshair sprite。"
                .to_string(),
        );
    }
}

fn write_pack(
    source: &dyn PackSource,
    plan: &GroupPlan,
    profile: &TargetProfile,
    description: &str,
    icon_path: Option<&str>,
    output_path: &Path,
    ct: &CancellationToken,
) -> RpcResult<()> {
    let mut entries = plan.entries.clone();
    entries.push(OutputEntry::Bytes {
        path: "pack.mcmeta".to_string(),
        data: pack_mcmeta(profile, description),
    });
    let icon_bytes = if let Some(icon) = icon_path.filter(|path| Path::new(path).is_file()) {
        fs::read(icon)
            .ok()
            .and_then(|raw| overlay_builder::prepare_icon_png(&raw).ok())
    } else if source.exists("pack.png") {
        source
            .read_entry("pack.png")
            .ok()
            .and_then(|raw| overlay_builder::prepare_icon_png(&raw).ok())
    } else {
        None
    };
    if let Some(data) = icon_bytes {
        entries.push(OutputEntry::Bytes {
            path: "pack.png".to_string(),
            data,
        });
    }
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp_path = output_path.with_extension("zip.tmp");
    PackWriter::write_stage(source, entries, &temp_path, ct)?;
    PackWriter::commit_stage(&temp_path, output_path)?;
    Ok(())
}

fn pack_mcmeta(profile: &TargetProfile, description: &str) -> Vec<u8> {
    let mut pack = Map::new();
    pack.insert(
        "description".to_string(),
        Value::String(description.to_string()),
    );
    if profile.use_min_max_format() {
        pack.insert(
            "min_format".to_string(),
            json!([profile.min_format[0], profile.min_format[1]]),
        );
        pack.insert("max_format".to_string(), json!(profile.max_format()));
    } else {
        pack.insert("pack_format".to_string(), json!(profile.pack_format));
    }
    serde_json::to_vec(&json!({ "pack": pack })).unwrap_or_default()
}

fn read_pack_format(source: &dyn PackSource) -> Option<i32> {
    let text = source.read_text("pack.mcmeta").ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let pack = value.get("pack")?;
    if let Some(format) = pack.get("pack_format").and_then(Value::as_i64) {
        return Some(format as i32);
    }
    pack.get("min_format")
        .and_then(Value::as_array)
        .and_then(|array| array.first())
        .and_then(Value::as_i64)
        .map(|format| format as i32)
}

fn source_description(source: &dyn PackSource) -> String {
    let Ok(text) = source.read_text("pack.mcmeta") else {
        return "ResourcePack".to_string();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return "ResourcePack".to_string();
    };
    match value.get("pack").and_then(|pack| pack.get("description")) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Object(object)) => object
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("ResourcePack")
            .to_string(),
        _ => "ResourcePack".to_string(),
    }
}

fn sanitize_stem(path: &Path) -> String {
    let stem = path.file_stem().and_then(|value| value.to_str()).unwrap_or("pack");
    let mut cleaned = String::with_capacity(stem.len());
    let mut chars = stem.chars();
    while let Some(ch) = chars.next() {
        if ch == '§' {
            chars.next();
            continue;
        }
        if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            cleaned.push('_');
        } else {
            cleaned.push(ch);
        }
    }
    let trimmed = cleaned.trim_matches(|ch: char| ch == '_' || ch.is_whitespace());
    if trimmed.is_empty() {
        "pack".to_string()
    } else {
        trimmed.to_string()
    }
}

fn report(
    progress: &mut Option<&mut dyn FnMut(ConversionProgress)>,
    stage: ConversionStage,
    message: &str,
    percent: f64,
) {
    if let Some(callback) = progress.as_mut() {
        callback(ConversionProgress {
            stage,
            message: message.to_string(),
            percent: Some(percent),
        });
    }
}
