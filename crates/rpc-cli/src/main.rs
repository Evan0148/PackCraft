use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use rpc_core::migrators::{client_audio, overlay_builder, pack_split};
use rpc_core::target_profile::DEFAULT_TARGET_ID;
use rpc_core::{
    BuiltinHudOptions, CancellationToken, CheckStatus, ConversionEngine, ConversionProgress,
    ConversionResult, ConvertOptions, CrosshairCustomOptions, CrosshairGeneratorSpec,
    CrosshairStyle, CustomItemRule, GlintCustomOptions, LineCustomOptions, OverlayPackOptions,
    RpcError, SkyTargetRuntime, SplitGroup, SplitOptions,
};

fn is_value_option(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "-o"
            | "--output"
            | "--target"
            | "--prefix"
            | "--report"
            | "--sky"
            | "--glint-color"
            | "--fishing-line-color"
            | "--block-outline-color"
            | "--fishing-line-width"
            | "--block-outline-width"
            | "--crosshair"
            | "--crosshair-style"
            | "--crosshair-length"
            | "--crosshair-thickness"
            | "--crosshair-gap"
            | "--crosshair-color"
            | "--builtin"
            | "--name-bg-color"
            | "--custom-item"
            | "--custom-items"
            | "--client-dir"
            | "--pack"
            | "--description"
            | "--icon"
            | "--font-size"
            | "--groups"
    )
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        return ExitCode::from(2);
    }

    let command = args[0].to_ascii_lowercase();
    let rest = &args[1..];
    let res = match command.as_str() {
        "analyze" => run_analyze(rest),
        "convert" => run_convert(rest),
        "verify" => run_verify(rest),
        "overlay" => run_overlay(rest),
        "client-audio" => run_client_audio(rest),
        "split" => run_split(rest),
        "help" | "--help" | "-h" => {
            print_usage();
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("未知命令 '{command}'。");
            print_usage();
            return ExitCode::from(2);
        }
    };

    match res {
        Ok(code) => ExitCode::from(code),
        Err(e @ (RpcError::InvalidPack(_) | RpcError::FileNotFound(_) | RpcError::UnsupportedTarget(_))) => {
            eprintln!("[输入非法] {e}");
            ExitCode::from(2)
        }
        Err(RpcError::Cancelled) => {
            eprintln!("[已取消] 未产出完整输出文件。");
            ExitCode::from(1)
        }
        Err(e) => {
            eprintln!("[失败] {e}");
            if env::var_os("RPCONV_DEBUG").is_some() {
                eprintln!("{e:?}");
            }
            ExitCode::from(1)
        }
    }
}

fn print_usage() {
    println!(
        r#"ResourcePack-Conversion —— Minecraft Java 双向资源包迁移与 PVP 定制工具（支持 1.6.1–26.4，含 ZIP/RAR）

用法:
  ResourcePack-Conversion analyze       <input.zip|rar|dir> [--report report.json]
  ResourcePack-Conversion convert       <input.zip|rar|dir> -o <output.zip> [选项]
  ResourcePack-Conversion verify        <input.zip|rar|dir> [--target <ver>] [--report verify.json] [--keep-optifine-cit]
  ResourcePack-Conversion overlay       -o <overlay.zip> [定制选项]
  ResourcePack-Conversion split         <input.zip|rar|dir> -o <output-dir> [--target <ver>] [--groups <list>] [--combined]
  ResourcePack-Conversion client-audio  [--client-dir <path>] [--pack <converted.zip>] [--target <version>]

常用 convert 选项:
  -o, --output <path>                输出 zip 路径（--dry-run 时可省略）
      --target <version>             目标版本（默认 1.21.10；支持 1.6.1–26.4 全部版本）
      --prefix <name>                新资源命名空间前缀（默认从包名推导）
      --report <path>                导出结构化 JSON 报告
      --dry-run                      仅分析验证，不写输出文件
      --keep-optifine-cit            保留 optifine/cit
      --font-size <px>               覆盖自定义 TTF 字体大小（默认保持原包，8 接近原版 UI）
      --verbose                      显示完整校验详情

split 选项（把多合一包拆成单一覆盖包）:
  -o, --output <dir>                输出目录（每个功能一个 zip；加 --combined 合成一个）
      --target <version>            目标版本（默认 1.21.10）
      --groups <list>               逗号分隔: crosshair,sky,glint,lines,hud,font,cit,sound（默认全部检测到的）
      --combined                    所有选中功能合并成一个覆盖包
      --description <text>          覆盖包简介
      --icon <path>                 覆盖包图标

高级兼容 / PVP / 跨协议选项 (convert 与 overlay 通用):
      --sky <mode>                   天空转换: preserve(默认) | auto | optifine | fsb | nuit
      --fix-integrity                启用模型指纹清理、断链/槽位修复与 blocks 图集补全
      --netherite / --netherite-sword 从钻石装备调色合成缺失下界合金（含剑需加 --netherite-sword）
      --glint-color <#RRGGBB>        附魔光效自定义颜色 | --rainbow-glint | --restore-vanilla-glint
      --fishing-line-color <#RRGGBB> / --rainbow-fishing-line / --fishing-line-width <0.5-8>
      --block-outline-color <#RRGGBB> / --rainbow-block-outline / --block-outline-width <0.5-8>
      --crosshair <id|name|path>     或 --crosshair-style <cross|dot|ring|diamond> [--crosshair-length --crosshair-thickness --crosshair-gap --crosshair-color]
      --rainbow-crosshair            动态彩虹准星 | --hide-attack-indicator | --show-attack-indicator
      --builtin <list>               逗号分隔: sharpness,golden-durability,bow-enchantments,armor-protection,highlight-names,clear-tooltips,rainbow-outline
      --name-bg-color <#RRGGBB>      昵称高亮背景颜色
      --custom-item <spec>           物品定制 (格式 id:gui=1.2:hand=1.3:outline=#FF0000:rainbow:name=新名字，可重复)
      --via-items / --via-sounds     补充 ViaVersion/ViaBackwards 低版兼容物品模型与高版音效
      --description <text>           简介文本（支持 § 码与 &#RRGGBB）
      --icon <path>                  自定义封面图片（自动居中裁剪为 128x128）
      --record-backups               修改的文件备份到 rpc/original-assets/
      --client-audio [--client-dir]  显式部署汉化映射与资源包至本地布吉岛 1.20.1 / 1.21 客户端

退出码: 0 成功 | 1 失败 | 2 参数或输入非法 | 3 校验未通过"#
    );
}

struct ParsedArgs {
    positional: Vec<String>,
    options: HashMap<String, String>,
    multi: Vec<(String, String)>,
    flags: HashSet<String>,
}

fn parse_args(args: &[String]) -> ParsedArgs {
    let mut positional = Vec::new();
    let mut options = HashMap::new();
    let mut multi = Vec::new();
    let mut flags = HashSet::new();
    let mut i = 0usize;
    while i < args.len() {
        let a = &args[i];
        if a.starts_with('-') {
            let mut key = a.as_str();
            let mut value: Option<String> = None;
            if let Some(eq) = a.find('=')
                && eq > 0
            {
                key = &a[..eq];
                value = Some(a[eq + 1..].to_string());
            } else if is_value_option(key) && i + 1 < args.len() {
                i += 1;
                value = Some(args[i].clone());
            }
            let norm_key = key.to_ascii_lowercase();
            if let Some(v) = value {
                options.insert(norm_key.clone(), v.clone());
                multi.push((norm_key, v));
            } else {
                flags.insert(norm_key);
            }
        } else {
            positional.push(a.clone());
        }
        i += 1;
    }
    ParsedArgs {
        positional,
        options,
        multi,
        flags,
    }
}

fn run_analyze(args: &[String]) -> Result<u8, RpcError> {
    let parsed = parse_args(args);
    if parsed.positional.is_empty() {
        eprintln!("缺少输入包路径。");
        return Ok(2);
    }
    let ct = CancellationToken::new();
    let analysis = ConversionEngine::analyze(&parsed.positional[0], &ct)?;
    println!("输入: {}", analysis.input_path);
    println!("文件总数: {}", analysis.total_file_count);
    println!("探测结果: {}", analysis.describe());
    for w in &analysis.warnings {
        println!("警告: {w}");
    }
    if let Some(report_path) = parsed.options.get("--report") {
        let json = serde_json::to_string_pretty(&analysis)?;
        fs::write(report_path, json.as_bytes())?;
        println!("分析报告已写入 {report_path}");
    }
    Ok(0)
}

fn run_convert(args: &[String]) -> Result<u8, RpcError> {
    let parsed = parse_args(args);
    if parsed.positional.is_empty() {
        eprintln!("缺少输入包路径。");
        return Ok(2);
    }
    let dry_run = parsed.flags.contains("--dry-run");
    let output = parsed
        .options
        .get("-o")
        .or_else(|| parsed.options.get("--output"))
        .cloned();
    if !dry_run && output.is_none() {
        eprintln!("缺少输出路径（-o <output.zip>）。");
        return Ok(2);
    }

    let (sky, glint, lines, crosshair, hud, custom_items) =
        build_custom_feature_options(&parsed.options, &parsed.multi, &parsed.flags);
    let verbose = parsed.flags.contains("--verbose");
    let mut progress = |p: ConversionProgress| {
        let pct = p
            .percent
            .map(|v| format!(" ({v:.0}%)"))
            .unwrap_or_default();
        println!("[{:?}]{pct} {}", p.stage, p.message);
    };

    let convert_options = ConvertOptions {
        input_path: parsed.positional[0].clone(),
        output_path: output,
        target: parsed
            .options
            .get("--target")
            .cloned()
            .unwrap_or_else(|| DEFAULT_TARGET_ID.to_string()),
        prefix: parsed.options.get("--prefix").cloned(),
        report_path: parsed.options.get("--report").cloned(),
        dry_run,
        keep_optifine_cit: parsed.flags.contains("--keep-optifine-cit"),
        verbose,
        fix_model_integrity: parsed.flags.contains("--fix-integrity"),
        auto_netherite: parsed.flags.contains("--netherite")
            || parsed.flags.contains("--netherite-sword"),
        auto_netherite_sword: parsed.flags.contains("--netherite-sword"),
        sky_runtime: sky,
        glint,
        lines,
        crosshair,
        builtin_hud: hud,
        custom_items,
        enable_via_items: parsed.flags.contains("--via-items"),
        enable_via_sounds: parsed.flags.contains("--via-sounds"),
        deploy_client_audio: parsed.flags.contains("--client-audio"),
        client_directory: parsed.options.get("--client-dir").cloned(),
        record_backups: parsed.flags.contains("--record-backups"),
        description: parsed.options.get("--description").cloned(),
        icon_path: parsed.options.get("--icon").cloned(),
        font_size: parsed
            .options
            .get("--font-size")
            .and_then(|value| value.parse::<u32>().ok()),
    };

    let ct = CancellationToken::new();
    let result = ConversionEngine::convert(&convert_options, Some(&mut progress), &ct)?;
    print_report(&result, verbose);
    Ok(if result.verification.passed { 0 } else { 3 })
}

fn run_overlay(args: &[String]) -> Result<u8, RpcError> {
    let parsed = parse_args(args);
    let dry_run = parsed.flags.contains("--dry-run");
    let output = parsed
        .options
        .get("-o")
        .or_else(|| parsed.options.get("--output"))
        .cloned();
    if !dry_run && output.as_deref().is_none_or(|s| s.trim().is_empty()) {
        eprintln!("缺少覆盖包输出路径（-o <overlay.zip>）。");
        return Ok(2);
    }

    let (sky, glint, lines, crosshair, hud, custom_items) =
        build_custom_feature_options(&parsed.options, &parsed.multi, &parsed.flags);
    let mut progress = |p: ConversionProgress| {
        let pct = p
            .percent
            .map(|v| format!(" ({v:.0}%)"))
            .unwrap_or_default();
        println!("[{:?}]{pct} {}", p.stage, p.message);
    };

    let opts = OverlayPackOptions {
        output_path: output.unwrap_or_else(|| "overlay.zip".to_string()),
        target: parsed
            .options
            .get("--target")
            .cloned()
            .unwrap_or_else(|| DEFAULT_TARGET_ID.to_string()),
        description: parsed.options.get("--description").cloned(),
        icon_path: parsed.options.get("--icon").cloned(),
        fix_model_integrity: parsed.flags.contains("--fix-integrity"),
        auto_netherite: parsed.flags.contains("--netherite")
            || parsed.flags.contains("--netherite-sword"),
        auto_netherite_sword: parsed.flags.contains("--netherite-sword"),
        sky_runtime: sky,
        glint,
        lines,
        crosshair,
        builtin_hud: hud,
        custom_items,
        lightning: None,
        enable_via_items: parsed.flags.contains("--via-items"),
        enable_via_sounds: parsed.flags.contains("--via-sounds"),
        dry_run,
    };

    let ct = CancellationToken::new();
    let result = overlay_builder::build(&opts, Some(&mut progress), &ct)?;
    print_report(&result, parsed.flags.contains("--verbose"));
    Ok(if result.verification.passed { 0 } else { 3 })
}

fn run_split(args: &[String]) -> Result<u8, RpcError> {
    let parsed = parse_args(args);
    let Some(input) = parsed.positional.first().cloned() else {
        eprintln!("缺少输入包路径。");
        return Ok(2);
    };
    let output_dir = parsed
        .options
        .get("-o")
        .or_else(|| parsed.options.get("--output"))
        .cloned()
        .unwrap_or_default();
    if output_dir.trim().is_empty() {
        eprintln!("缺少输出目录（-o <dir>）。");
        return Ok(2);
    }
    let target = parsed
        .options
        .get("--target")
        .cloned()
        .unwrap_or_else(|| DEFAULT_TARGET_ID.to_string());
    let groups: Vec<SplitGroup> = parsed
        .options
        .get("--groups")
        .map(|value| value.split(',').filter_map(parse_split_group).collect())
        .unwrap_or_default();
    let options = SplitOptions {
        input_path: input,
        output_dir,
        target,
        groups,
        separate: !parsed.flags.contains("--combined"),
        description: parsed.options.get("--description").cloned(),
        icon_path: parsed.options.get("--icon").cloned(),
        selected_blocks: None,
    };
    let ct = CancellationToken::new();
    let mut progress = |progress: ConversionProgress| {
        let percent = progress
            .percent
            .map(|value| format!(" ({value:.0}%)"))
            .unwrap_or_default();
        println!("[{:?}]{percent} {}", progress.stage, progress.message);
    };
    let result = pack_split::run(&options, Some(&mut progress), &ct)?;
    for output in &result.outputs {
        let label = output.group.map(|group| group.label()).unwrap_or("合并");
        println!("[{label}] {} （{} 文件）", output.path, output.files);
    }
    for warning in &result.warnings {
        println!("[警告] {warning}");
    }
    Ok(0)
}

fn parse_split_group(value: &str) -> Option<SplitGroup> {
    match value.trim().to_ascii_lowercase().as_str() {
        "crosshair" | "准星" => Some(SplitGroup::Crosshair),
        "sky" | "天空" => Some(SplitGroup::Sky),
        "glint" | "流光" | "附魔流光" => Some(SplitGroup::Glint),
        "lines" | "line" | "线条" | "鱼竿线" | "选框" => Some(SplitGroup::Lines),
        "hud" => Some(SplitGroup::Hud),
        "font" | "字体" => Some(SplitGroup::Font),
        "cit" | "物品" => Some(SplitGroup::Cit),
        "sound" | "音效" => Some(SplitGroup::Sound),
        "blocks" | "block" | "方块" | "方块类" => Some(SplitGroup::Blocks),
        _ => None,
    }
}

fn run_client_audio(args: &[String]) -> Result<u8, RpcError> {
    let parsed = parse_args(args);
    let client_dir = parsed.options.get("--client-dir").map(String::as_str);
    let pack_path = parsed.options.get("--pack").map(String::as_str);
    let target = parsed.options.get("--target").map(String::as_str);
    let res = client_audio::deploy_to_client(client_dir, None, pack_path, target);
    println!("{}", res.summary);
    for f in &res.updated_files {
        println!("  更新: {f}");
    }
    for w in &res.warnings {
        println!("  警告: {w}");
    }
    Ok(if res.deployed { 0 } else { 1 })
}

fn run_verify(args: &[String]) -> Result<u8, RpcError> {
    let parsed = parse_args(args);
    if parsed.positional.is_empty() {
        eprintln!("缺少输入包路径。");
        return Ok(2);
    }
    let target = parsed
        .options
        .get("--target")
        .map(String::as_str)
        .unwrap_or(DEFAULT_TARGET_ID);
    let ct = CancellationToken::new();
    let report = ConversionEngine::verify(
        &parsed.positional[0],
        target,
        parsed.flags.contains("--keep-optifine-cit"),
        &ct,
    )?;
    for check in &report.checks {
        let mark = match check.status {
            CheckStatus::Pass => "通过",
            CheckStatus::Warning => "警告",
            CheckStatus::Fail => "失败",
        };
        println!("[{mark}] {}", check.name);
        for d in &check.details {
            println!("    - {d}");
        }
    }
    if let Some(report_path) = parsed.options.get("--report") {
        let json = serde_json::to_string_pretty(&report)?;
        fs::write(report_path, json.as_bytes())?;
        println!("校验报告已写入 {report_path}");
    }
    Ok(if report.passed { 0 } else { 3 })
}

fn build_custom_feature_options(
    options: &HashMap<String, String>,
    multi: &[(String, String)],
    flags: &HashSet<String>,
) -> (
    SkyTargetRuntime,
    Option<GlintCustomOptions>,
    Option<LineCustomOptions>,
    Option<CrosshairCustomOptions>,
    Option<BuiltinHudOptions>,
    Option<Vec<CustomItemRule>>,
) {
    let sky = match options
        .get("--sky")
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
        .unwrap_or("preserve")
    {
        "auto" => SkyTargetRuntime::Auto,
        "optifine" => SkyTargetRuntime::Optifine,
        "fsb" | "fabricskyboxes" => SkyTargetRuntime::FabricSkyBoxes,
        "nuit" => SkyTargetRuntime::Nuit,
        "vanilla" => SkyTargetRuntime::Vanilla,
        "interop" => SkyTargetRuntime::Interop,
        _ => SkyTargetRuntime::Preserve,
    };

    let glint = if options.contains_key("--glint-color")
        || flags.contains("--rainbow-glint")
        || flags.contains("--restore-vanilla-glint")
    {
        Some(GlintCustomOptions {
            color_hex: options.get("--glint-color").cloned(),
            rainbow: flags.contains("--rainbow-glint"),
            restore_vanilla: flags.contains("--restore-vanilla-glint"),
        })
    } else {
        None
    };

    let parse_double = |key: &str| -> Option<f64> {
        options.get(key).and_then(|raw| raw.parse::<f64>().ok())
    };
    let lines = if options.contains_key("--fishing-line-color")
        || options.contains_key("--block-outline-color")
        || flags.contains("--rainbow-fishing-line")
        || flags.contains("--rainbow-block-outline")
        || options.contains_key("--fishing-line-width")
        || options.contains_key("--block-outline-width")
    {
        Some(LineCustomOptions {
            fishing_color_hex: options.get("--fishing-line-color").cloned(),
            outline_color_hex: options.get("--block-outline-color").cloned(),
            fishing_rainbow: flags.contains("--rainbow-fishing-line"),
            outline_rainbow: flags.contains("--rainbow-block-outline"),
            fishing_width: parse_double("--fishing-line-width"),
            outline_width: parse_double("--block-outline-width"),
        })
    } else {
        None
    };

    let crosshair = if options.contains_key("--crosshair")
        || options.contains_key("--crosshair-style")
        || flags.contains("--rainbow-crosshair")
        || flags.contains("--hide-attack-indicator")
        || flags.contains("--show-attack-indicator")
    {
        let generator_spec = options.get("--crosshair-style").map(|st_str| {
            let st = match st_str.to_ascii_lowercase().as_str() {
                "dot" => CrosshairStyle::Dot,
                "ring" => CrosshairStyle::Ring,
                "diamond" => CrosshairStyle::Diamond,
                _ => CrosshairStyle::Cross,
            };
            CrosshairGeneratorSpec {
                style: st,
                length: options
                    .get("--crosshair-length")
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(4),
                thickness: options
                    .get("--crosshair-thickness")
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(1),
                gap: options
                    .get("--crosshair-gap")
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(1),
                outline: !flags.contains("--crosshair-no-outline"),
                color_hex: options
                    .get("--crosshair-color")
                    .cloned()
                    .unwrap_or_else(|| "#FFFFFF".to_string()),
            }
        });
        let ch_val = options.get("--crosshair").cloned();
        let is_path = ch_val
            .as_deref()
            .is_some_and(|p| Path::new(p).exists());
        let atk = if flags.contains("--hide-attack-indicator") {
            Some(false)
        } else if flags.contains("--show-attack-indicator") {
            Some(true)
        } else {
            None
        };
        Some(CrosshairCustomOptions {
            builtin_id: if is_path { None } else { ch_val.clone() },
            source_file_path: if is_path { ch_val } else { None },
            generator: generator_spec,
            custom_rgba_pixels: None,
            canvas_size: 15,
            rainbow: flags.contains("--rainbow-crosshair"),
            attack_indicator: atk,
        })
    } else {
        None
    };

    let hud = if options.contains_key("--builtin") || options.contains_key("--name-bg-color") {
        let raw = options.get("--builtin").map(String::as_str).unwrap_or("");
        let tokens: HashSet<String> = raw
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let all = tokens.contains("all");
        Some(BuiltinHudOptions {
            sharpness: all || tokens.contains("sharpness"),
            golden_durability: all || tokens.contains("golden-durability"),
            bow_enchantments: all || tokens.contains("bow-enchantments"),
            armor_protection: all || tokens.contains("armor-protection"),
            highlight_names: all
                || tokens.contains("highlight-names")
                || options.contains_key("--name-bg-color"),
            highlight_bg_color_hex: options.get("--name-bg-color").cloned(),
            clear_tooltips: all || tokens.contains("clear-tooltips"),
            rainbow_outline: all || tokens.contains("rainbow-outline"),
        })
    } else {
        None
    };

    let mut item_rules = Vec::new();
    for (k, v) in multi {
        if (k == "--custom-item" || k == "--custom-items")
            && let Some(rule) = parse_custom_item_rule(v)
        {
            item_rules.push(rule);
        }
    }

    (
        sky,
        glint,
        lines,
        crosshair,
        hud,
        if item_rules.is_empty() {
            None
        } else {
            Some(item_rules)
        },
    )
}

fn parse_custom_item_rule(spec: &str) -> Option<CustomItemRule> {
    let parts: Vec<&str> = spec.split(':').filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return None;
    }
    let mut id = parts[0].to_string();
    let mut idx = 1usize;
    if id == "minecraft" && parts.len() > 1 && !parts[1].contains('=') {
        id = format!("minecraft:{}", parts[1]);
        idx = 2;
    }
    let mut gui = None;
    let mut hand = None;
    let mut outline = None;
    let mut name = None;
    let mut rainbow = false;
    for seg in &parts[idx..] {
        if seg.eq_ignore_ascii_case("rainbow") {
            rainbow = true;
            continue;
        }
        let Some(eq) = seg.find('=') else {
            continue;
        };
        if eq == 0 {
            continue;
        }
        let k = seg[..eq].to_ascii_lowercase();
        let val = &seg[eq + 1..];
        match k.as_str() {
            "gui" => gui = val.parse::<f64>().ok(),
            "hand" => hand = val.parse::<f64>().ok(),
            "outline" => outline = Some(val.to_string()),
            "name" => name = Some(val.to_string()),
            _ => {}
        }
    }
    Some(CustomItemRule {
        item_id: id,
        hand_scale: hand,
        gui_scale: gui,
        outline_color_hex: outline,
        rainbow_outline: rainbow,
        custom_display_name: name,
    })
}

fn print_report(result: &ConversionResult, verbose: bool) {
    let report = &result.report;
    println!();
    if result.dry_run {
        println!("=== 转换报告（dry-run，未写出文件）===");
    } else {
        println!("=== 转换报告（输出: {}）===", result.output_path);
    }
    println!(
        "源 pack_format: {} → 目标: {}",
        report
            .source_pack_format
            .map(|f| f.to_string())
            .unwrap_or_else(|| "未知".to_string()),
        report.target
    );
    println!(
        "迁移物品: {}  贴图/资源迁移: {}  着色器: {} 迁移 / {} 放弃  降级特性: {}",
        report.items_migrated.len(),
        report.textures_migrated,
        report.shaders_migrated.len(),
        report.shaders_dropped.len(),
        report.dropped_features.len()
    );
    for item in &report.items_migrated {
        println!(
            "  物品 {}: {} 条规则 [{}] ← {}",
            item.item, item.rules, item.condition, item.source
        );
    }
    for d in &report.dropped_features {
        println!(
            "  [降级] {} ({}): {}",
            d.feature,
            d.item.as_deref().unwrap_or(""),
            d.reason
        );
    }
    for w in &report.warnings {
        println!("  [警告] {w}");
    }
    println!();
    println!(
        "校验: {}",
        if result.verification.passed {
            "全部通过"
        } else {
            "存在失败项"
        }
    );
    for check in &result.verification.checks {
        if check.status == CheckStatus::Pass && !verbose {
            continue;
        }
        let mark = match check.status {
            CheckStatus::Pass => "通过",
            CheckStatus::Warning => "警告",
            CheckStatus::Fail => "失败",
        };
        println!("  [{mark}] {}", check.name);
        for d in &check.details {
            println!("      - {d}");
        }
    }
}
