use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use serde_json::{Map, Value, json};

use crate::contracts::{
    ConversionProgress, ConversionReport, ConversionResult, ConversionStage, OverlayPackOptions,
    SkyTargetRuntime,
};
use crate::engine::PlannedPackSource;
use crate::error::{CancellationToken, RpcError, RpcResult};
use crate::imaging::RgbaImage;
use crate::io::{EmptyPackSource, OutputEntry, PackSource, PackSourceFactory, PackWorkspace, PackWriter};
use crate::migrators::{
    builtin_hud, crosshair, custom_item, glint_and_line, lightning, model_integrity, netherite, sky,
    via_compat,
};
use crate::target_profile::{TargetProfile, TargetProfiles};
use crate::verification::{Verifier, VerifyOptions};

const LEGACY_PALETTE: [(u8, u8, u8, char); 16] = [
    (0, 0, 0, '0'),
    (0, 0, 170, '1'),
    (0, 170, 0, '2'),
    (0, 170, 170, '3'),
    (170, 0, 0, '4'),
    (170, 0, 170, '5'),
    (255, 170, 0, '6'),
    (170, 170, 170, '7'),
    (85, 85, 85, '8'),
    (85, 85, 255, '9'),
    (85, 255, 85, 'a'),
    (85, 255, 255, 'b'),
    (255, 85, 85, 'c'),
    (255, 85, 255, 'd'),
    (255, 255, 85, 'e'),
    (255, 255, 255, 'f'),
];

pub fn build(
    options: &OverlayPackOptions,
    mut progress: Option<&mut dyn FnMut(ConversionProgress)>,
    ct: &CancellationToken,
) -> RpcResult<ConversionResult> {
    let profile = TargetProfiles::get(&options.target)?;
    let mut ws = PackWorkspace::new(None, None, None, None, None, false);
    let mut warnings = Vec::new();
    let pack_format = profile.pack_format;

    if let Some(ref mut cb) = progress {
        cb(ConversionProgress {
            stage: ConversionStage::Analyzing,
            message: "初始化独立覆盖包工作区".to_string(),
            percent: Some(0.05),
        });
    }

    if let Some(ref hud) = options.builtin_hud
        && hud.any()
    {
        builtin_hud::apply(&mut ws, profile, Some(hud), options.lines.as_ref(), &mut warnings, ct);
    }

    if let Some(ref glint) = options.glint {
        glint_and_line::apply_glint(&mut ws, pack_format, pack_format, Some(glint), &mut warnings);
    }

    if let Some(ref bolt) = options.lightning {
        lightning::apply(&mut ws, profile, Some(bolt), &mut warnings);
    }

    let rainbow_outline = options
        .builtin_hud
        .as_ref()
        .is_some_and(|h| h.rainbow_outline);
    if let Some(ref lines) = options.lines
        && !rainbow_outline
    {
        glint_and_line::apply_lines(&mut ws, profile, Some(lines), false, &mut warnings);
    }

    if let Some(ref items) = options.custom_items
        && !items.is_empty()
    {
        custom_item::apply(&mut ws, profile, Some(items), &mut warnings);
    }

    if let Some(ref cross) = options.crosshair {
        let _ = crosshair::apply(&mut ws, profile, Some(cross), &mut warnings)?;
    }

    if options.auto_netherite {
        let _ = netherite::synthesize_missing(
            &mut ws,
            profile,
            options.auto_netherite_sword,
            &mut warnings,
            ct,
        )?;
    }

    if options.enable_via_items {
        via_compat::migrate_items(&mut ws, profile, &mut warnings, ct);
    }

    if options.enable_via_sounds {
        via_compat::migrate_sounds(&mut ws, profile, &mut warnings);
    }

    if options.sky_runtime != SkyTargetRuntime::Preserve {
        let _ = sky::migrate(&mut ws, profile, options.sky_runtime, &mut warnings, ct)?;
    }

    if options.fix_model_integrity {
        model_integrity::repair_integrity(&mut ws, profile, &mut warnings, ct);
    }

    if let Some(ref icon_path) = options.icon_path
        && !icon_path.trim().is_empty()
        && Path::new(icon_path).is_file()
    {
        let raw = fs::read(icon_path)?;
        let icon_bytes = prepare_icon_png(&raw)?;
        ws.write_bytes("pack.png", icon_bytes, false);
    }

    write_pack_mcmeta(&mut ws, profile, options.description.as_deref());

    let mut replacements = HashMap::new();
    let mut additions = Vec::new();
    let mut deletions = HashSet::new();
    let mut copies = HashMap::new();
    ws.export_to(&mut replacements, &mut additions, &mut deletions, &mut copies);

    let mut output_entries: Vec<OutputEntry> = additions
        .into_iter()
        .filter_map(|e| match e {
            OutputEntry::Bytes { path, data } => Some(OutputEntry::Bytes { path, data }),
            OutputEntry::CopyFromInput { .. } => None,
        })
        .collect();
    output_entries.sort_by(|a, b| a.path().cmp(b.path()));

    let mut planned_bytes = HashMap::new();
    for entry in &output_entries {
        if let OutputEntry::Bytes { path, data } = entry {
            planned_bytes.insert(path.clone(), data.clone());
        }
    }
    let output_count = output_entries.len();

    let empty_source: &dyn PackSource = &EmptyPackSource;
    let plan_source = PlannedPackSource::new(empty_source, planned_bytes, deletions, copies);
    let verify_opts = VerifyOptions {
        keep_optifine_cit: true,
    };

    if let Some(ref mut cb) = progress {
        cb(ConversionProgress {
            stage: ConversionStage::Verifying,
            message: "校验覆盖包结构与引用完整性".to_string(),
            percent: Some(0.85),
        });
    }
    let mut verification = Verifier::verify(&plan_source, profile, &verify_opts, ct)?;

    if !options.dry_run {
        if let Some(ref mut cb) = progress {
            cb(ConversionProgress {
                stage: ConversionStage::Packing,
                message: "写入覆盖包输出".to_string(),
                percent: Some(0.92),
            });
        }
        PackWriter::write(empty_source, output_entries, &options.output_path, ct)?;
        let out_source = PackSourceFactory::open(&options.output_path)?;
        verification = Verifier::verify(out_source.as_ref(), profile, &verify_opts, ct)?;
    }

    let report = ConversionReport {
        target: profile.id.clone(),
        source_pack_format: Some(profile.pack_format),
        json_valid: verification.passed,
        output_file_count: output_count,
        warnings,
        ..Default::default()
    };

    if let Some(ref mut cb) = progress {
        cb(ConversionProgress {
            stage: ConversionStage::Done,
            message: "覆盖包生成完成".to_string(),
            percent: Some(1.0),
        });
    }

    Ok(ConversionResult {
        output_path: if options.dry_run {
            String::new()
        } else {
            options.output_path.clone()
        },
        dry_run: options.dry_run,
        report,
        verification,
    })
}

pub fn prepare_icon_png(raw_bytes: &[u8]) -> RpcResult<Vec<u8>> {
    let Some((src, _, _)) = RgbaImage::try_decode(raw_bytes) else {
        return Err(RpcError::InvalidOperation(
            "无法解码封面图标（仅支持 PNG / JPEG 图片）。".to_string(),
        ));
    };
    let max_side = src.width.max(src.height).max(1);
    let w = (src.width * 128 / max_side).max(1);
    let h = (src.height * 128 / max_side).max(1);
    let resized = src.resize_bilinear(w, h);
    let mut canvas = RgbaImage::new(128, 128)?;
    canvas.paste(&resized, (128 - w) / 2, (128 - h) / 2, false);
    Ok(canvas.to_png_bytes(false))
}

pub fn write_pack_mcmeta(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    raw_description: Option<&str>,
) {
    let desc_text = match raw_description {
        Some(s) if !s.is_empty() => s,
        _ => "ResourcePack-Conversion 定制覆盖包",
    };
    let desc_node = build_description_node(desc_text, target);
    let mut pack = Map::new();
    pack.insert("description".to_string(), desc_node);
    if target.use_min_max_format() {
        pack.insert(
            "min_format".to_string(),
            json!([target.min_format[0], target.min_format[1]]),
        );
        pack.insert("max_format".to_string(), Value::from(target.max_format()));
    } else {
        pack.insert("pack_format".to_string(), Value::from(target.pack_format));
    }
    ws.write_json("pack.mcmeta", &json!({ "pack": Value::Object(pack) }), true, false);
}

pub fn build_description_node(text: &str, target: &TargetProfile) -> Value {
    let supports_hex = supports_hex_text(target);
    let tokens = parse_rich_runs(text);
    if tokens.is_empty() {
        return Value::String(String::new());
    }
    if tokens.len() == 1 && tokens[0].color.is_none() && !tokens[0].has_style() {
        return Value::String(tokens[0].text.clone());
    }
    if !supports_hex {
        return Value::String(to_legacy_section_string(&tokens));
    }

    let mut extra = Vec::with_capacity(tokens.len());
    for r in tokens {
        let mut obj = Map::new();
        obj.insert("text".to_string(), Value::String(r.text));
        if let Some(c) = r.color {
            obj.insert(
                "color".to_string(),
                Value::String(glint_and_line::format_hex(c)),
            );
        }
        if r.bold {
            obj.insert("bold".to_string(), Value::Bool(true));
        }
        if r.italic {
            obj.insert("italic".to_string(), Value::Bool(true));
        }
        if r.underlined {
            obj.insert("underlined".to_string(), Value::Bool(true));
        }
        if r.strikethrough {
            obj.insert("strikethrough".to_string(), Value::Bool(true));
        }
        if r.obfuscated {
            obj.insert("obfuscated".to_string(), Value::Bool(true));
        }
        extra.push(Value::Object(obj));
    }
    json!({ "text": "", "extra": extra })
}

fn supports_hex_text(target: &TargetProfile) -> bool {
    let ver = &target.id;
    let Some(rest) = ver.strip_prefix("1.") else {
        return true;
    };
    let minor_str = rest.split('.').next().unwrap_or("");
    minor_str.parse::<i32>().is_ok_and(|m| m >= 16)
}

struct RichRun {
    text: String,
    color: Option<(u8, u8, u8)>,
    bold: bool,
    italic: bool,
    underlined: bool,
    strikethrough: bool,
    obfuscated: bool,
}

impl RichRun {
    fn has_style(&self) -> bool {
        self.bold || self.italic || self.underlined || self.strikethrough || self.obfuscated
    }
}

fn parse_rich_runs(input: &str) -> Vec<RichRun> {
    let chars: Vec<char> = input.chars().collect();
    let mut runs = Vec::new();
    let mut color: Option<(u8, u8, u8)> = None;
    let (mut bold, mut italic, mut underlined, mut strikethrough, mut obfuscated) =
        (false, false, false, false, false);
    let mut sb = String::new();

    let flush = |sb: &mut String,
                 runs: &mut Vec<RichRun>,
                 color: Option<(u8, u8, u8)>,
                 bold: bool,
                 italic: bool,
                 underlined: bool,
                 strikethrough: bool,
                 obfuscated: bool| {
        if !sb.is_empty() {
            runs.push(RichRun {
                text: std::mem::take(sb),
                color,
                bold,
                italic,
                underlined,
                strikethrough,
                obfuscated,
            });
        }
    };

    let mut i = 0usize;
    while i < chars.len() {
        if (chars[i] == '&' || chars[i] == '<') && i + 7 < chars.len() && chars[i + 1] == '#' {
            let hex_span: String = chars[i + 2..i + 8].iter().collect();
            if let Some(rgb) = glint_and_line::try_parse_hex_color(Some(&hex_span)) {
                flush(
                    &mut sb,
                    &mut runs,
                    color,
                    bold,
                    italic,
                    underlined,
                    strikethrough,
                    obfuscated,
                );
                color = Some(rgb);
                bold = false;
                italic = false;
                underlined = false;
                strikethrough = false;
                obfuscated = false;
                i += if chars[i] == '<' && i + 8 < chars.len() && chars[i + 8] == '>' {
                    9
                } else {
                    8
                };
                continue;
            }
        }

        if (chars[i] == '§' || chars[i] == '&') && i + 1 < chars.len() {
            let code = chars[i + 1].to_ascii_lowercase();
            if let Some(hex_idx) = "0123456789abcdef".find(code) {
                flush(
                    &mut sb,
                    &mut runs,
                    color,
                    bold,
                    italic,
                    underlined,
                    strikethrough,
                    obfuscated,
                );
                let p = LEGACY_PALETTE[hex_idx];
                color = Some((p.0, p.1, p.2));
                bold = false;
                italic = false;
                underlined = false;
                strikethrough = false;
                obfuscated = false;
                i += 2;
                continue;
            }
            if code == 'r' {
                flush(
                    &mut sb,
                    &mut runs,
                    color,
                    bold,
                    italic,
                    underlined,
                    strikethrough,
                    obfuscated,
                );
                color = None;
                bold = false;
                italic = false;
                underlined = false;
                strikethrough = false;
                obfuscated = false;
                i += 2;
                continue;
            }
            if matches!(code, 'k' | 'l' | 'm' | 'n' | 'o') {
                flush(
                    &mut sb,
                    &mut runs,
                    color,
                    bold,
                    italic,
                    underlined,
                    strikethrough,
                    obfuscated,
                );
                match code {
                    'k' => obfuscated = true,
                    'l' => bold = true,
                    'm' => strikethrough = true,
                    'n' => underlined = true,
                    'o' => italic = true,
                    _ => {}
                }
                i += 2;
                continue;
            }
        }

        sb.push(chars[i]);
        i += 1;
    }
    flush(
        &mut sb,
        &mut runs,
        color,
        bold,
        italic,
        underlined,
        strikethrough,
        obfuscated,
    );
    runs
}

fn to_legacy_section_string(runs: &[RichRun]) -> String {
    let mut sb = String::new();
    for r in runs {
        sb.push('§');
        sb.push(match r.color {
            Some(c) => nearest_legacy_code(c),
            None => 'r',
        });
        if r.bold {
            sb.push_str("§l");
        }
        if r.italic {
            sb.push_str("§o");
        }
        if r.underlined {
            sb.push_str("§n");
        }
        if r.strikethrough {
            sb.push_str("§m");
        }
        if r.obfuscated {
            sb.push_str("§k");
        }
        sb.push_str(&r.text);
    }
    if !runs.is_empty() {
        sb.push_str("§r");
    }
    sb
}

fn nearest_legacy_code(c: (u8, u8, u8)) -> char {
    let mut best = LEGACY_PALETTE[0];
    let mut best_dist = i32::MAX;
    for p in LEGACY_PALETTE {
        let dr = p.0 as i32 - c.0 as i32;
        let dg = p.1 as i32 - c.1 as i32;
        let db = p.2 as i32 - c.2 as i32;
        let dist = dr * dr + dg * dg + db * db;
        if dist < best_dist {
            best_dist = dist;
            best = p;
        }
    }
    best.3
}
