use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::contracts::{
    CheckStatus, ConversionProgress, ConversionReport, ConversionResult, ConversionStage,
    ConvertOptions, DroppedFeature, PackAnalysis, SkyTargetRuntime, VerificationReport,
};
use crate::error::{CancellationToken, RpcError, RpcResult};
use crate::io::{OutputEntry, PackEntry, PackSource, PackSourceFactory, PackWorkspace, PackWriter};
use crate::migrators::{
    block_model, builtin_hud, client_audio, crosshair, custom_item, display_pose, font,
    glint_and_line, item_model, legacy_downgrader, mcmeta, model_integrity, netherite,
    overlay_builder, pixel_rebuild, shader, sky, sound, texture_asset, via_compat,
};
use crate::target_profile::{
    DEFAULT_TARGET_ID, TRIM_PALETTE_NEW_PREFIX, TRIM_PALETTE_OLD_PREFIX, TargetProfile,
    TargetProfiles,
};
use crate::verification::{Verifier, VerifyOptions};

static DERIVE_PREFIX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[-_. ]+v?\d+(\.\d+)*$").unwrap());

/// 包装转换计划（替换/新增/复制/删除），供 DryRun 校验复用同一套 Verifier。
pub struct PlannedPackSource<'a> {
    inner: &'a dyn PackSource,
    bytes: HashMap<String, Vec<u8>>,
    deletions: HashSet<String>,
    copy_aliases: HashMap<String, String>,
}

impl<'a> PlannedPackSource<'a> {
    pub fn new(
        inner: &'a dyn PackSource,
        bytes: HashMap<String, Vec<u8>>,
        deletions: HashSet<String>,
        copy_aliases: HashMap<String, String>,
    ) -> Self {
        Self {
            inner,
            bytes,
            deletions,
            copy_aliases,
        }
    }
}

impl PackSource for PlannedPackSource<'_> {
    fn root_prefix(&self) -> &str {
        self.inner.root_prefix()
    }

    fn is_rar(&self) -> bool {
        self.inner.is_rar()
    }

    fn entries(&self) -> Vec<PackEntry> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for e in self.inner.entries() {
            if seen.contains(&e.path) {
                continue;
            }
            if let Some(b) = self.bytes.get(&e.path) {
                seen.insert(e.path.clone());
                out.push(PackEntry {
                    path: e.path,
                    length: b.len() as u64,
                });
                continue;
            }
            if self.deletions.contains(&e.path) {
                continue;
            }
            seen.insert(e.path.clone());
            out.push(e);
        }
        for (k, v) in &self.bytes {
            if seen.insert(k.clone()) {
                out.push(PackEntry {
                    path: k.clone(),
                    length: v.len() as u64,
                });
            }
        }
        for k in self.copy_aliases.keys() {
            if seen.insert(k.clone()) {
                out.push(PackEntry {
                    path: k.clone(),
                    length: 1,
                });
            }
        }
        out
    }

    fn exists(&self, relative_path: &str) -> bool {
        self.bytes.contains_key(relative_path)
            || self.copy_aliases.contains_key(relative_path)
            || (!self.deletions.contains(relative_path) && self.inner.exists(relative_path))
    }

    fn read_entry(&self, relative_path: &str) -> RpcResult<Vec<u8>> {
        if let Some(b) = self.bytes.get(relative_path) {
            return Ok(b.clone());
        }
        if let Some(src_path) = self.copy_aliases.get(relative_path) {
            return self.inner.read_entry(src_path);
        }
        if self.deletions.contains(relative_path) {
            return Err(RpcError::FileNotFound(relative_path.to_string()));
        }
        self.inner.read_entry(relative_path)
    }
}

pub struct ConversionEngine;

fn protected_pack_report(error: &RpcError) -> Option<VerificationReport> {
    let notice = error.protection_notice()?;
    let mut report = VerificationReport::new();
    report.add_one(
        "pack_protected",
        notice,
        CheckStatus::Fail,
        "校验无法读取该包：疑似启用了防提取混淆/加密保护，或压缩包结构已损坏。",
    );
    Some(report)
}

impl ConversionEngine {
    pub fn analyze(
        input_path: impl AsRef<Path>,
        ct: &CancellationToken,
    ) -> RpcResult<PackAnalysis> {
        let path_str = input_path.as_ref().to_string_lossy().into_owned();
        let source = PackSourceFactory::open(input_path)?;
        Self::analyze_core(source.as_ref(), &path_str, ct)
    }

    pub fn analyze_core(
        source: &dyn PackSource,
        input_path: &str,
        ct: &CancellationToken,
    ) -> RpcResult<PackAnalysis> {
        let entries = source.entries();
        let mut analysis = PackAnalysis {
            input_path: input_path.to_string(),
            pack_root_found: true,
            is_rar_input: source.is_rar(),
            total_file_count: entries.len(),
            ..Default::default()
        };

        if entries.iter().any(|e| e.path == "pack.mcmeta") {
            let raw_mcmeta = source.read_text("pack.mcmeta")?;
            let data = mcmeta::parse(Some(&raw_mcmeta), TargetProfiles::get(DEFAULT_TARGET_ID)?);
            analysis.mcmeta_present = data.present;
            analysis.source_pack_format = data.source_pack_format;
            if let Ok(Value::Object(root)) =
                serde_json::from_str::<Value>(raw_mcmeta.strip_prefix('\u{FEFF}').unwrap_or(&raw_mcmeta))
                && let Some(Value::Object(pack_obj)) = root.get("pack")
            {
                analysis.has_min_format_only =
                    !pack_obj.contains_key("pack_format") && pack_obj.contains_key("min_format");
            }
        } else {
            analysis
                .warnings
                .push("输入包没有 pack.mcmeta，将生成默认描述（知识库 §2）。".to_string());
        }

        for entry in &entries {
            ct.check()?;
            let p = &entry.path;
            if p.contains("/optifine/cit/") {
                if p.ends_with(".properties") {
                    analysis.has_optifine_cit = true;
                    analysis.cit_rule_count += 1;
                    if let Ok(raw) = source.read_entry(p) {
                        let text = String::from_utf8_lossy(&raw);
                        let rule = crate::parsers::cit_parser::parse(p, &text);
                        let items = if !rule.items.is_empty() {
                            rule.items
                        } else {
                            vec![crate::parsers::cit_parser::infer_item_id(p)]
                        };
                        for item in items {
                            if !analysis.cit_affected_items.contains(&item) {
                                analysis.cit_affected_items.push(item);
                            }
                        }
                    }
                }
            } else if p.contains("/models/item/") && p.ends_with(".json") {
                if let Ok(raw) = source.read_entry(p) {
                    let text = String::from_utf8_lossy(&raw);
                    if text.contains("\"overrides\"") {
                        analysis.has_model_overrides = true;
                        let after_assets = &p["assets/".len()..];
                        if let Some(slash) = after_assets.find('/') {
                            let tail = &after_assets[slash + 1..];
                            if let Some(stripped) = tail
                                .strip_prefix("models/item/")
                                .and_then(|s| s.strip_suffix(".json"))
                            {
                                let item = stripped.to_string();
                                if !analysis.override_affected_items.contains(&item) {
                                    analysis.override_affected_items.push(item);
                                }
                            }
                        }
                    }
                }
            } else if p.contains("/shaders/core/") {
                analysis.has_core_shaders = true;
                analysis.shader_files.push(p.clone());
            } else if p.ends_with("/font/default.json") {
                analysis.has_font_override = true;
            } else if p.starts_with("assets/") && p.contains("/items/") && p.ends_with(".json") {
                analysis.native_item_definition_count += 1;
            }
        }

        for entry in &entries {
            let p = &entry.path;
            if !p.ends_with(".json") || !p.contains("/models/") {
                continue;
            }
            if let Ok(raw) = source.read_entry(p) {
                let text = String::from_utf8_lossy(&raw);
                if text.contains("\"format_version\"") {
                    analysis.has_format_version_fields = true;
                }
                if text.contains("\"block/grass\"")
                    || text.contains("\"minecraft:block/grass\"")
                    || text.contains("\"item/grass\"")
                {
                    analysis.has_legacy_grass_refs = true;
                }
            }
            if analysis.has_format_version_fields && analysis.has_legacy_grass_refs {
                break;
            }
        }
        if entries
            .iter()
            .any(|e| e.path.ends_with("/models/block/grass.json"))
        {
            analysis.has_legacy_grass_refs = true;
        }

        let sound_diag = sound::diagnose(source, ct)?;
        analysis.sound_file_count = sound_diag.ogg_count;
        analysis.sound_warnings = sound_diag.warnings;

        texture_asset::analyze(source, &mut analysis, ct);

        if entries
            .iter()
            .any(|e| e.path.contains("/sky/") || e.path.contains("/fabricskyboxes/") || e.path.contains("/nuit/"))
        {
            let ws = PackWorkspace::new(Some(source), None, None, None, None, false);
            let (sky_count, sky_summary) = sky::analyze_layers(&ws);
            analysis.custom_sky_layer_count = sky_count;
            analysis.custom_sky_summary = sky_summary;
        }

        Ok(analysis)
    }

    pub fn verify(
        input_path: impl AsRef<Path>,
        target: &str,
        keep_optifine_cit: bool,
        ct: &CancellationToken,
    ) -> RpcResult<VerificationReport> {
        let source = match PackSourceFactory::open(input_path) {
            Ok(source) => source,
            Err(error) => return protected_pack_report(&error).map_or(Err(error), Ok),
        };
        let profile = TargetProfiles::get(target)?;
        match Verifier::verify(
            source.as_ref(),
            profile,
            &VerifyOptions { keep_optifine_cit },
            ct,
        ) {
            Ok(report) => Ok(report),
            Err(error) => protected_pack_report(&error).map_or(Err(error), Ok),
        }
    }

    pub fn convert(
        options: &ConvertOptions,
        mut progress: Option<&mut dyn FnMut(ConversionProgress)>,
        ct: &CancellationToken,
    ) -> RpcResult<ConversionResult> {
        let profile = TargetProfiles::get(&options.target)?;
        let prefix = options
            .prefix
            .clone()
            .unwrap_or_else(|| Self::derive_prefix(&options.input_path));

        let mut report_progress = |stage: ConversionStage, msg: &str, pct: Option<f64>| {
            if let Some(ref mut cb) = progress {
                cb(ConversionProgress {
                    stage,
                    message: msg.to_string(),
                    percent: pct,
                });
            }
        };

        let mut source_opt = Some(PackSourceFactory::open(&options.input_path)?);
        let source_ref = source_opt.as_ref().unwrap().as_ref();

        report_progress(ConversionStage::Analyzing, "分析输入包…", None);
        let analysis = Self::analyze_core(source_ref, &options.input_path, ct)?;

        let mut replacements: HashMap<String, Vec<u8>> = HashMap::new();
        let mut deletions: HashSet<String> = HashSet::new();
        let mut additions: Vec<OutputEntry> = Vec::new();
        let mut report = ConversionReport {
            target: profile.id.clone(),
            source_pack_format: analysis.source_pack_format,
            ..Default::default()
        };
        report.warnings.extend(analysis.warnings.clone());

        // ---- 1. pack.mcmeta ----
        report_progress(ConversionStage::Mcmeta, "重写 pack.mcmeta…", None);
        let mcmeta_text = if source_ref.exists("pack.mcmeta") {
            Some(source_ref.read_text("pack.mcmeta")?)
        } else {
            None
        };
        let mcmeta_data = mcmeta::parse(mcmeta_text.as_deref(), profile);
        if mcmeta_text.is_some() && !mcmeta_data.present {
            report.warnings.push(
                "pack.mcmeta 无法解析（非法 JSON），已按缺失处理并生成默认描述。".to_string(),
            );
        }
        replacements.insert(
            "pack.mcmeta".to_string(),
            mcmeta::generate(&mcmeta_data, profile),
        );

        if let Some(src_format) = analysis.source_pack_format
            && src_format > profile.pack_format
        {
            report.warnings.push(format!(
                "目标版本 {}（pack_format {}）低于输入包的 pack_format {}。这是降级转换：仅做 pack.mcmeta 与 ID 改名的反向适配，不保证兼容（旧版本不认识新体系文件）。",
                profile.id, profile.pack_format, src_format
            ));
        }

        // ---- 2. 物品条件模型 ----
        if profile.use_item_definitions {
            report_progress(
                ConversionStage::ItemModels,
                "迁移物品条件模型（CIT / overrides → items 定义）…",
                None,
            );
            let item_result = item_model::migrate(source_ref, &prefix, profile.pack_format, ct)?;
            additions.extend(item_result.outputs);
            for (k, v) in item_result.replacements {
                replacements.insert(k, v);
            }
            deletions.extend(item_result.deletions);
            report.items_migrated.extend(item_result.records);
            report.dropped_features.extend(item_result.dropped);
            report.warnings.extend(item_result.warnings);
        } else {
            report_progress(
                ConversionStage::ItemModels,
                &format!(
                    "目标 {} 使用旧式物品模型体系：CIT 与 overrides 原样保留…",
                    profile.id
                ),
                None,
            );
        }

        // ---- 3. 着色器 ----
        if analysis.has_core_shaders {
            report_progress(ConversionStage::Shaders, "迁移 core shader…", None);
            let shader_result = shader::migrate(source_ref, profile, ct)?;
            for (k, v) in shader_result.replacements {
                replacements.insert(k, v);
            }
            deletions.extend(shader_result.deletions);
            report.shaders_migrated.extend(shader_result.migrated);
            report.shaders_dropped.extend(shader_result.dropped_names);
            report.dropped_features.extend(shader_result.dropped);
            report.warnings.extend(shader_result.warnings);
        }

        // ---- 4. 字体 ----
        let font_entries: Vec<String> = source_ref
            .entries()
            .into_iter()
            .map(|e| e.path)
            .filter(|p| font::is_font_default(p))
            .collect();
        if !font_entries.is_empty() {
            if profile.use_font_reference {
                report_progress(ConversionStage::Fonts, "迁移字体…", None);
            }
            for path in font_entries {
                ct.check()?;
                let raw = source_ref.read_entry(&path)?;
                match font::migrate(
                    &path,
                    &raw,
                    source_ref,
                    profile.use_font_reference,
                    options.font_size.map(|size| size as f32),
                    &mut report.warnings,
                ) {
                    Some(font::FontOutcome::Replace(replacement)) => {
                        for (extra_path, data) in replacement.extra_files {
                            additions.push(OutputEntry::Bytes {
                                path: extra_path,
                                data,
                            });
                        }
                        for deleted in replacement.deletions {
                            deletions.insert(deleted);
                        }
                        replacements.insert(path, replacement.bytes);
                    }
                    Some(font::FontOutcome::Delete) => {
                        deletions.insert(path);
                    }
                    None => {}
                }
            }
        }

        // ---- 5. 方块模型 + grass 重命名 + 清理 ----
        report_progress(ConversionStage::BlockModels, "清理与方块模型迁移…", None);
        let mut rename_map: HashMap<String, String> = HashMap::new();
        for entry in source_ref.entries() {
            ct.check()?;
            let p = &entry.path;

            if profile.use_item_definitions
                && !options.keep_optifine_cit
                && p.contains("/optifine/cit/")
            {
                deletions.insert(p.clone());
                continue;
            }

            if let Some(renamed) = block_model::try_get_renamed_path(p, profile) {
                rename_map.insert(p.clone(), renamed.clone());
                deletions.insert(p.clone());
                let mut bytes = source_ref.read_entry(p)?;
                if renamed.ends_with(".json")
                    && let Some(migrated) = block_model::migrate_json(p, &bytes, profile)
                {
                    bytes = migrated;
                }
                additions.push(OutputEntry::Bytes {
                    path: renamed,
                    data: bytes,
                });
                continue;
            }

            if let Some(renamed_path) = apply_path_prefix_renames(p, profile) {
                rename_map.insert(p.clone(), renamed_path.clone());
                deletions.insert(p.clone());
                additions.push(OutputEntry::CopyFromInput {
                    path: renamed_path,
                    source_path: p.clone(),
                });
                continue;
            }

            let raw = source_ref.read_entry(p)?;
            if let Some(model_bytes) = block_model::migrate_json(p, &raw, profile) {
                replacements.insert(p.clone(), model_bytes);
            }
        }

        // ---- 5.2 贴图、图集、实体 UV 与 OptiFine CTM/天空迁移 ----
        report_progress(
            ConversionStage::Textures,
            "迁移贴图、GUI/天体/画作图集与实体布局…",
            None,
        );
        let referenced_model_textures =
            collect_model_texture_refs(source_ref, &replacements, &additions, ct)?;
        let tex_result = texture_asset::migrate(
            source_ref,
            profile,
            analysis.source_pack_format,
            &referenced_model_textures,
            ct,
        );
        for (k, v) in tex_result.replacements {
            replacements.insert(k, v);
        }
        additions.extend(tex_result.additions);
        for del in tex_result.deletions {
            if !replacements.contains_key(&del) {
                deletions.insert(del);
            }
        }
        report.dropped_features.extend(tex_result.dropped);
        report.warnings.extend(tex_result.warnings);
        report.textures_migrated = tex_result.migrated_count;

        // ---- 5.5 音效包诊断 ----
        report_progress(ConversionStage::Sounds, "诊断音效包…", None);
        let sound_result = sound::diagnose(source_ref, ct)?;
        if sound_result.custom_unreferenced_count > 0 {
            report.dropped_features.push(DroppedFeature {
                feature: "unreferenced custom sounds".to_string(),
                item: None,
                reason: format!(
                    "{} 个自定义路径音效未被任何 sounds.json 引用，永远不会被播放（详见警告）。",
                    sound_result.custom_unreferenced_count
                ),
            });
        }
        report.warnings.extend(sound_result.warnings);

        // ---- 5.8 双向跨代兼容 / 天空 / 完整性 / 定制与 Via 管线 ----
        let src_fmt = analysis.source_pack_format;
        let needs_downgrade_pipeline = src_fmt.is_some_and(|dsf| dsf > profile.pack_format)
            || (!profile.use_item_definitions && analysis.native_item_definition_count > 0);
        let crosses_18_or_26 = src_fmt.is_some_and(|csf| {
            (csf <= 1 && profile.pack_format >= 2)
                || (csf >= 2 && profile.pack_format <= 1)
                || (csf < 84 && profile.pack_format >= 84)
        });
        let has_custom_options = options.fix_model_integrity
            || options.auto_netherite
            || options.sky_runtime != SkyTargetRuntime::Preserve
            || options.glint.is_some()
            || options.lines.is_some()
            || options.crosshair.is_some()
            || options.builtin_hud.as_ref().is_some_and(|h| h.any())
            || options.custom_items.as_ref().is_some_and(|c| !c.is_empty())
            || options.enable_via_items
            || options.enable_via_sounds
            || options.description.as_deref().is_some_and(|s| !s.trim().is_empty())
            || options.icon_path.as_deref().is_some_and(|s| !s.trim().is_empty());

        if needs_downgrade_pipeline || crosses_18_or_26 || has_custom_options {
            let mut ws = PackWorkspace::new(
                Some(source_ref),
                Some(&replacements),
                Some(&additions),
                Some(&deletions),
                None,
                options.record_backups,
            );
            let effective_src = src_fmt.unwrap_or(profile.pack_format);

            if !profile.use_item_definitions && analysis.native_item_definition_count > 0 {
                report_progress(
                    ConversionStage::ItemModels,
                    "降级编译 1.21.4+ items/*.json → OptiFine CIT / Forge separate_transforms…",
                    None,
                );
                let downgraded_cit = legacy_downgrader::downgrade_native_items_to_cit(
                    &mut ws,
                    profile,
                    &mut report.warnings,
                    ct,
                );
                if downgraded_cit > 0 {
                    report.warnings.push(format!(
                        "高版本物品定义降级：已将 {downgraded_cit} 组 items/*.json 规则编译为 OptiFine CIT 与 Forge 视角模型。"
                    ));
                }
            }

            if let Some(sf) = src_fmt
                && sf > profile.pack_format
            {
                legacy_downgrader::downgrade_legacy_assets_and_cit(&mut ws, sf, profile, ct);
            }

            if (effective_src <= 1 && profile.pack_format >= 2)
                || (effective_src >= 2 && profile.pack_format <= 1)
            {
                let pose_count =
                    display_pose::migrate_all(&mut ws, effective_src, profile.pack_format, ct)?;
                if pose_count > 0 {
                    report.warnings.push(format!(
                        "手持与展示姿态：已双向迁移 {pose_count} 个 1.8.9/1.9+ 物品 display 姿态。"
                    ));
                }
            }

            if needs_downgrade_pipeline || crosses_18_or_26 {
                pixel_rebuild::migrate_all(
                    &mut ws,
                    effective_src,
                    profile.pack_format,
                    &mut report.warnings,
                    ct,
                );
            }

            if profile.pack_format <= 1 && effective_src >= 2 {
                model_integrity::flatten_standalone_models_for_legacy(&mut ws);
            }

            if options.fix_model_integrity {
                model_integrity::prune_unmodified_stock_defaults(
                    &mut ws,
                    src_fmt,
                    profile,
                    &mut report.warnings,
                );
                model_integrity::repair_integrity(&mut ws, profile, &mut report.warnings, ct);
            }

            if options.sky_runtime != SkyTargetRuntime::Preserve {
                let _ = sky::migrate(
                    &mut ws,
                    profile,
                    options.sky_runtime,
                    &mut report.warnings,
                    ct,
                )?;
            }

            if options.auto_netherite {
                let _ = netherite::synthesize_missing(
                    &mut ws,
                    profile,
                    options.auto_netherite_sword,
                    &mut report.warnings,
                    ct,
                )?;
            }

            if options.builtin_hud.as_ref().is_some_and(|h| h.any()) {
                builtin_hud::apply(
                    &mut ws,
                    profile,
                    options.builtin_hud.as_ref(),
                    options.lines.as_ref(),
                    &mut report.warnings,
                    ct,
                );
            }

            if options.glint.is_some() {
                glint_and_line::apply_glint(
                    &mut ws,
                    effective_src,
                    profile.pack_format,
                    options.glint.as_ref(),
                    &mut report.warnings,
                );
            }

            let builtin_rainbow = options
                .builtin_hud
                .as_ref()
                .is_some_and(|h| h.rainbow_outline);
            if options.lines.is_some() && !builtin_rainbow {
                glint_and_line::apply_lines(
                    &mut ws,
                    profile,
                    options.lines.as_ref(),
                    false,
                    &mut report.warnings,
                );
            }

            if let Some(ref custom) = options.custom_items
                && !custom.is_empty()
            {
                custom_item::apply(&mut ws, profile, Some(custom), &mut report.warnings);
            }

            if options.crosshair.is_some() {
                let _ = crosshair::apply(
                    &mut ws,
                    profile,
                    options.crosshair.as_ref(),
                    &mut report.warnings,
                )?;
            }

            if options.enable_via_items {
                via_compat::migrate_items(&mut ws, profile, &mut report.warnings, ct);
            }

            if options.enable_via_sounds {
                via_compat::migrate_sounds(&mut ws, profile, &mut report.warnings);
            }

            if let Some(ref desc) = options.description
                && !desc.trim().is_empty()
                && let Some(Value::Object(mut mc_root)) = ws.try_parse_json("pack.mcmeta")
                && let Some(Value::Object(pack_section)) = mc_root.get_mut("pack")
            {
                pack_section.insert(
                    "description".to_string(),
                    overlay_builder::build_description_node(desc, profile),
                );
                ws.write_json("pack.mcmeta", &Value::Object(mc_root), true, false);
            }

            if let Some(ref icon_path) = options.icon_path
                && !icon_path.trim().is_empty()
                && Path::new(icon_path).is_file()
            {
                let raw = fs::read(icon_path)?;
                let png = overlay_builder::prepare_icon_png(&raw)?;
                ws.write_bytes("pack.png", png, false);
            }

            let mut ws_copies = HashMap::new();
            ws.export_to(&mut replacements, &mut additions, &mut deletions, &mut ws_copies);
            rename_map.clear();
        }

        // ---- 6. 组装输出计划 ----
        let mut planned_bytes = replacements.clone();
        let mut planned_copies = HashMap::new();
        for add in &additions {
            match add {
                OutputEntry::Bytes { path, data } => {
                    planned_bytes.insert(path.clone(), data.clone());
                }
                OutputEntry::CopyFromInput { path, source_path } => {
                    planned_copies.insert(path.clone(), source_path.clone());
                }
            }
        }
        let planned_source =
            PlannedPackSource::new(source_ref, planned_bytes.clone(), deletions.clone(), planned_copies);

        // ---- 7. 计划级校验 ----
        report_progress(ConversionStage::Verifying, "校验转换计划…", None);
        let verify_opts = VerifyOptions {
            keep_optifine_cit: options.keep_optifine_cit,
        };
        let mut verification = Verifier::verify(&planned_source, profile, &verify_opts, ct)?;
        report.json_valid = verification
            .checks
            .iter()
            .find(|c| c.id == "json_valid")
            .is_none_or(|c| c.status != CheckStatus::Fail);
        report.deleted_file_count = deletions.len();

        // ---- 8. 写出 ----
        let mut output_path = options.output_path.clone().unwrap_or_default();
        if !options.dry_run {
            if output_path.trim().is_empty() {
                return Err(RpcError::InvalidOperation("未指定输出路径（-o）。".to_string()));
            }
            report_progress(
                ConversionStage::Packing,
                &format!("写出 {output_path} …"),
                None,
            );
            let plan = build_plan(source_ref, &replacements, &deletions, &additions, &rename_map);
            let temp_path = format!("{output_path}.tmp");
            PackWriter::write_stage(source_ref, plan, &temp_path, ct)?;
            // 释放输入句柄后再原子提交，确保即使输入与输出路径重合也不会自锁
            drop(source_opt.take());
            if let Err(e) = PackWriter::commit_stage(&temp_path, &output_path) {
                let _ = fs::remove_file(&temp_path);
                return Err(e);
            }

            let out_source = PackSourceFactory::open(&output_path)?;
            verification = Verifier::verify(out_source.as_ref(), profile, &verify_opts, ct)?;
            report.output_file_count = PackWriter::list_entries(&output_path)?.len();

            if options.deploy_client_audio {
                let deploy_res = client_audio::deploy_to_client(
                    options.client_directory.as_deref(),
                    Some(&options.input_path),
                    Some(&output_path),
                    Some(&options.target),
                );
                report.warnings.push(deploy_res.summary);
                report.warnings.extend(deploy_res.warnings);
            }
        } else {
            report.output_file_count = planned_bytes.len();
            output_path = "(dry-run)".to_string();
        }

        report_progress(
            ConversionStage::Done,
            if options.dry_run {
                "分析完成（dry-run，未写出文件）"
            } else {
                "转换完成"
            },
            None,
        );

        // ---- 9. 报告 ----
        if let Some(ref report_path) = options.report_path
            && !report_path.trim().is_empty()
        {
            let json = serde_json::to_string_pretty(&report)?;
            let rp = Path::new(report_path);
            if let Some(parent) = rp.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            fs::write(rp, json.as_bytes())?;
        }

        Ok(ConversionResult {
            output_path: if options.dry_run {
                String::new()
            } else {
                output_path
            },
            dry_run: options.dry_run,
            report,
            verification,
        })
    }

    pub fn derive_prefix(input_path: &str) -> String {
        let trimmed = input_path.trim_end_matches(['/', '\\']);
        let name = Path::new(trimmed)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(trimmed);
        let no_zip = if name.to_ascii_lowercase().ends_with(".zip") {
            &name[..name.len() - 4]
        } else {
            name
        };
        let no_ver = DERIVE_PREFIX_RE.replace(no_zip, "");
        let mut cleaned: String = no_ver
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        if cleaned.is_empty() {
            cleaned = "pack".to_string();
        }
        cleaned.truncate(16);
        cleaned
    }
}

fn build_plan(
    source: &dyn PackSource,
    replacements: &HashMap<String, Vec<u8>>,
    deletions: &HashSet<String>,
    additions: &[OutputEntry],
    rename_map: &HashMap<String, String>,
) -> Vec<OutputEntry> {
    let mut plan = additions.to_vec();
    let mut covered: HashSet<String> = plan.iter().map(|e| e.path().to_string()).collect();

    for entry in source.entries() {
        let p = entry.path;
        if covered.contains(&p) {
            continue;
        }
        if let Some(bytes) = replacements.get(&p) {
            covered.insert(p.clone());
            plan.push(OutputEntry::Bytes {
                path: p,
                data: bytes.clone(),
            });
            continue;
        }
        if deletions.contains(&p) || rename_map.contains_key(&p) {
            continue;
        }
        covered.insert(p.clone());
        plan.push(OutputEntry::CopyFromInput {
            path: p.clone(),
            source_path: p,
        });
    }
    for (path, bytes) in replacements {
        if covered.insert(path.clone()) {
            plan.push(OutputEntry::Bytes {
                path: path.clone(),
                data: bytes.clone(),
            });
        }
    }
    plan
}

fn apply_path_prefix_renames(path: &str, profile: &TargetProfile) -> Option<String> {
    const MC_PREFIX: &str = "assets/minecraft/";
    let rel = path.strip_prefix(MC_PREFIX)?;
    if profile.moves_trim_palettes
        && let Some(rest) = rel.strip_prefix(TRIM_PALETTE_OLD_PREFIX)
    {
        return Some(format!("{MC_PREFIX}{TRIM_PALETTE_NEW_PREFIX}{rest}"));
    }
    if !profile.moves_trim_palettes
        && let Some(rest) = rel.strip_prefix(TRIM_PALETTE_NEW_PREFIX)
    {
        return Some(format!("{MC_PREFIX}{TRIM_PALETTE_OLD_PREFIX}{rest}"));
    }
    None
}

fn collect_model_texture_refs(
    source: &dyn PackSource,
    replacements: &HashMap<String, Vec<u8>>,
    additions: &[OutputEntry],
    ct: &CancellationToken,
) -> RpcResult<HashSet<String>> {
    let mut refs = HashSet::new();
    let mut seen = HashSet::new();

    fn scan_json(bytes: &[u8], refs: &mut HashSet<String>) {
        let slice = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
        let Ok(Value::Object(root)) = serde_json::from_slice::<Value>(slice) else {
            return;
        };
        let Some(Value::Object(textures)) = root.get("textures") else {
            return;
        };
        for tv in textures.values() {
            if let Some(tid) = tv.as_str()
                && !tid.starts_with('#')
            {
                let (ns, tail) = match tid.find(':') {
                    Some(c) => (&tid[..c], &tid[c + 1..]),
                    None => ("minecraft", tid),
                };
                refs.insert(format!("assets/{ns}/textures/{tail}.png"));
            }
        }
    }

    for add in additions {
        ct.check()?;
        if let OutputEntry::Bytes { path, data } = add
            && path.contains("/models/")
            && path.ends_with(".json")
        {
            seen.insert(path.clone());
            scan_json(data, &mut refs);
        }
    }
    for (path, bytes) in replacements {
        ct.check()?;
        if path.contains("/models/")
            && path.ends_with(".json")
            && seen.insert(path.clone())
        {
            scan_json(bytes, &mut refs);
        }
    }
    for entry in source.entries() {
        ct.check()?;
        if entry.path.contains("/models/")
            && entry.path.ends_with(".json")
            && seen.insert(entry.path.clone())
            && let Ok(raw) = source.read_entry(&entry.path)
        {
            scan_json(&raw, &mut refs);
        }
    }
    Ok(refs)
}
