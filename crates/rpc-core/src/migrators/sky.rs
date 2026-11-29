use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use serde_json::{Map, Value, json};

use crate::contracts::SkyTargetRuntime;
use crate::error::{CancellationToken, RpcResult};
use crate::imaging::RgbaImage;
use crate::io::PackWorkspace;
use crate::target_profile::TargetProfile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtlasLayout {
    Optifine,
    FabricSkyboxes,
    Nuit,
}

#[derive(Debug, Clone)]
pub struct SkyLayer {
    pub name: String,
    pub world: String,
    pub texture_path: String,
    pub layout: AtlasLayout,
    pub properties: HashMap<String, String>,
    pub original_config_path: String,
    pub is_decoration: bool,
}

#[derive(Debug, Clone)]
pub struct SkyPreviewResult {
    pub selected_layer_name: String,
    pub daytime: bool,
    pub image: RgbaImage,
}

type Mat3 = [[i32; 3]; 3];

const IDENTITY: Mat3 = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
const ROT_X: Mat3 = [[1, 0, 0], [0, 0, -1], [0, 1, 0]];
const ROT_Y: Mat3 = [[0, 0, 1], [0, 1, 0], [-1, 0, 0]];
const ROT_Z: Mat3 = [[0, -1, 0], [1, 0, 0], [0, 0, 1]];

pub fn migrate(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    runtime: SkyTargetRuntime,
    warnings: &mut Vec<String>,
    ct: &CancellationToken,
) -> RpcResult<usize> {
    if runtime == SkyTargetRuntime::Preserve {
        return Ok(0);
    }

    let mut retire_missing = Vec::new();
    let layers = discover_layers(ws, warnings, Some(&mut retire_missing));
    for p in retire_missing {
        ws.delete(&p, true);
    }
    if layers.is_empty() {
        return Ok(0);
    }

    let resolved_target = if runtime == SkyTargetRuntime::Auto {
        if target.pack_format >= 84 {
            SkyTargetRuntime::Nuit
        } else if target.pack_format >= 15
            && layers.iter().all(|l| l.layout == AtlasLayout::FabricSkyboxes)
        {
            SkyTargetRuntime::FabricSkyBoxes
        } else {
            SkyTargetRuntime::Optifine
        }
    } else {
        resolve_explicit(runtime, target.pack_format)
    };

    let target_layout = match resolved_target {
        SkyTargetRuntime::FabricSkyBoxes => AtlasLayout::FabricSkyboxes,
        SkyTargetRuntime::Nuit => AtlasLayout::Nuit,
        _ => AtlasLayout::Optifine,
    };

    let all_match = layers.iter().all(|l| l.layout == target_layout);
    let op_dir = if target.pack_format < 4 {
        "/mcpatcher/"
    } else {
        "/optifine/"
    };
    if all_match
        && target_layout == AtlasLayout::Optifine
        && layers
            .iter()
            .all(|l| l.original_config_path.contains(op_dir))
    {
        return Ok(0);
    }

    let mut old_config_paths: Vec<String> = layers
        .iter()
        .map(|l| l.original_config_path.clone())
        .collect();
    old_config_paths.sort();
    old_config_paths.dedup();
    let mut converted_count = 0usize;

    if target_layout == AtlasLayout::Optifine {
        for cfg in &old_config_paths {
            ws.delete(cfg, true);
        }
        let base_dir = if target.pack_format < 4 {
            "mcpatcher"
        } else {
            "optifine"
        };
        let mut world_indices: HashMap<String, usize> = HashMap::new();
        for layer in &layers {
            ct.check()?;
            let mut idx = *world_indices.get(&layer.world).unwrap_or(&1);
            let folder = format!("assets/minecraft/{base_dir}/sky/{}", layer.world);
            let mut file_name = if layer.is_decoration {
                layer.name.clone()
            } else {
                format!("sky{idx}")
            };
            while !layer.is_decoration && ws.exists(&format!("{folder}/{file_name}.properties")) {
                idx += 1;
                file_name = format!("sky{idx}");
            }
            if !layer.is_decoration {
                world_indices.insert(layer.world.clone(), idx + 1);
            }

            let preferred = format!("assets/minecraft/{base_dir}/sky/{}/{file_name}.png", layer.world);
            let out_tex_path = remap_layer_texture(ws, layer, AtlasLayout::Optifine, &preferred, warnings);
            let mut props: BTreeMap<String, String> = layer
                .properties
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            let leaf = Path::new(&out_tex_path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("sky.png");
            props.insert("source".to_string(), format!("./{leaf}"));
            let text = props
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            ws.write_text(&format!("{folder}/{file_name}.properties"), text, true);
            converted_count += 1;
        }
    } else {
        let is_nuit = target_layout == AtlasLayout::Nuit;
        if (is_nuit && target.pack_format < 84) || (!is_nuit && target.pack_format < 6) {
            warnings.push(format!(
                "天空转换：目标 {} 不支持所选 {:?} 天空运行时，已保留原天空配置。",
                target.id, resolved_target
            ));
            return Ok(0);
        }

        for cfg in &old_config_paths {
            if let Some(layer) = layers.iter().find(|l| &l.original_config_path == cfg)
                && !layer.is_decoration
            {
                ws.delete(cfg, true);
            }
        }

        let ns_out = if is_nuit { "nuit" } else { "rpc" };
        for (i, layer) in layers.iter().enumerate() {
            ct.check()?;
            if layer.is_decoration {
                continue;
            }
            let out_tex_path = format!("assets/{ns_out}/textures/sky/layer_{i}.png");
            let actual_tex = remap_layer_texture(ws, layer, target_layout, &out_tex_path, warnings);
            let tex_id = to_resource_id(&actual_tex);
            if let Some(json_obj) = build_modern_sky_json(layer, is_nuit, &tex_id, i) {
                ws.write_json(&format!("assets/{ns_out}/sky/layer_{i}.json"), &json_obj, true, true);
                converted_count += 1;
            }
        }
    }

    if converted_count > 0 {
        warnings.push(format!(
            "天空转换：已迁移 {converted_count} 层自定义天空至 {:?}（含 3×2 天空盒六面方向对齐与混合/淡入淡出转换）。",
            resolved_target
        ));
    }
    Ok(converted_count)
}

pub fn build_preview(ws: &PackWorkspace<'_>) -> Option<SkyPreviewResult> {
    let mut warnings = Vec::new();
    let layers: Vec<SkyLayer> = discover_layers(ws, &mut warnings, None)
        .into_iter()
        .filter(|l| !l.is_decoration)
        .collect();
    let layer = layers.first()?;
    let img = ws.try_open_image(&layer.texture_path)?;
    try_get_face_size(img.width, img.height)?;

    let canonical = remap_atlas(&img, layer.layout, AtlasLayout::Nuit, layer.world != "world1");
    let size = canonical.width / 3;
    let mut strip = RgbaImage::new(size * 4, size).ok()?;
    let order = [4usize, 2, 5, 3];
    for (i, &tile) in order.iter().enumerate() {
        let face = canonical.crop((tile % 3) * size, (tile / 3) * size, size, size);
        strip.paste(&face, i * size, 0, false);
    }
    Some(SkyPreviewResult {
        selected_layer_name: layer.name.clone(),
        daytime: true,
        image: strip,
    })
}

pub fn analyze_layers(ws: &PackWorkspace<'_>) -> (usize, Option<String>) {
    let mut warnings = Vec::new();
    let layers: Vec<SkyLayer> = discover_layers(ws, &mut warnings, None)
        .into_iter()
        .filter(|l| !l.is_decoration)
        .collect();
    if layers.is_empty() {
        return (0, None);
    }
    let mut layouts = Vec::new();
    for l in &layers {
        let s = match l.layout {
            AtlasLayout::Optifine => "Optifine",
            AtlasLayout::FabricSkyboxes => "FabricSkyboxes",
            AtlasLayout::Nuit => "Nuit",
        };
        if !layouts.contains(&s) {
            layouts.push(s);
        }
    }
    (
        layers.len(),
        Some(format!("自定义天空 {} 层 ({})", layers.len(), layouts.join("/"))),
    )
}

pub fn try_get_face_size(width: usize, height: usize) -> Option<usize> {
    let h2 = width as i64 * 2;
    let v3 = height as i64 * 3;
    if width < 3 || height < 2 || (h2 - v3).abs() * 10 > v3 {
        return None;
    }
    let face_size = ((width + 2) / 3).max((height + 1) / 2);
    if face_size > 0 { Some(face_size) } else { None }
}

pub fn resize_faces(image: &RgbaImage, face_size: usize) -> RgbaImage {
    if image.width == 3 * face_size && image.height == 2 * face_size {
        return image.clone();
    }
    let mut out_img = RgbaImage::new(3 * face_size, 2 * face_size).unwrap();
    fn boundary(part: usize, extent: usize, count: usize) -> usize {
        (part * extent + count / 2) / count
    }
    for row in 0..2 {
        for col in 0..3 {
            let left = boundary(col, image.width, 3);
            let right = boundary(col + 1, image.width, 3);
            let top = boundary(row, image.height, 2);
            let bottom = boundary(row + 1, image.height, 2);
            let face = image
                .crop(left, top, right - left, bottom - top)
                .resize_bilinear(face_size, face_size);
            out_img.paste(&face, col * face_size, row * face_size, false);
        }
    }
    out_img
}

pub fn remap_atlas(
    src: &RgbaImage,
    source_layout: AtlasLayout,
    target_layout: AtlasLayout,
    overworld: bool,
) -> RgbaImage {
    let Some(size) = try_get_face_size(src.width, src.height) else {
        return src.clone();
    };
    let work = if src.width == 3 * size && src.height == 2 * size {
        src.clone()
    } else {
        resize_faces(src, size)
    };
    if source_layout == target_layout {
        return work;
    }

    let mut out_img = RgbaImage::new(work.width, work.height).unwrap();
    let src_faces = get_faces(source_layout, overworld);
    let dst_faces = get_faces(target_layout, overworld);

    for (dst_tile, dst_mat) in &dst_faces {
        let dst_normal = apply_vec(dst_mat, [0, -1, 0]);
        let (src_tile, src_mat) = src_faces
            .iter()
            .find(|(_, m)| apply_vec(m, [0, -1, 0]) == dst_normal)
            .expect("cube face bijection");

        let du = apply_vec(dst_mat, [1, 0, 0]);
        let dv = apply_vec(dst_mat, [0, 0, 1]);
        let su = apply_vec(src_mat, [1, 0, 0]);
        let sv = apply_vec(src_mat, [0, 0, 1]);

        let s_i = size as i32;
        for y in 0..size {
            for x in 0..size {
                let u = 2 * x as i32 + 1 - s_i;
                let v = 2 * y as i32 + 1 - s_i;
                let sx = ((dot(du, su) * u + dot(dv, su) * v + s_i - 1) / 2) as usize;
                let sy = ((dot(du, sv) * u + dot(dv, sv) * v + s_i - 1) / 2) as usize;
                let px = work.get_pixel((src_tile % 3) * size + sx, (src_tile / 3) * size + sy);
                out_img.set_pixel_rgba((dst_tile % 3) * size + x, (dst_tile / 3) * size + y, px);
            }
        }
    }
    out_img
}

fn remap_layer_texture(
    ws: &mut PackWorkspace<'_>,
    layer: &SkyLayer,
    target_layout: AtlasLayout,
    preferred_out_path: &str,
    warnings: &mut Vec<String>,
) -> String {
    if !ws.exists(&layer.texture_path) {
        return layer.texture_path.clone();
    }
    let Some(img) = ws.try_open_image(&layer.texture_path) else {
        return layer.texture_path.clone();
    };
    let Some(face_size) = try_get_face_size(img.width, img.height) else {
        ws.copy(&layer.texture_path, preferred_out_path, true);
        return preferred_out_path.to_string();
    };
    let needs_resize = img.width != 3 * face_size || img.height != 2 * face_size;
    if layer.layout == target_layout && !needs_resize && layer.texture_path == preferred_out_path {
        return layer.texture_path.clone();
    }

    let remapped = remap_atlas(&img, layer.layout, target_layout, layer.world != "world1");
    if needs_resize {
        warnings.push(format!(
            "{}：天空六面图从 {}×{} 对齐至 {}×{}。",
            layer.original_config_path, img.width, img.height, remapped.width, remapped.height
        ));
    }
    ws.write_png(preferred_out_path, &remapped, true);
    preferred_out_path.to_string()
}

fn discover_layers(
    ws: &PackWorkspace<'_>,
    warnings: &mut Vec<String>,
    mut to_retire: Option<&mut Vec<String>>,
) -> Vec<SkyLayer> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let mut retired_paths = Vec::new();

    let mut candidates: Vec<String> = ws
        .list_files(Some("assets/"), None)
        .into_iter()
        .filter(|p| {
            let lower = p.to_ascii_lowercase();
            !p.starts_with("rpc/")
                && ((lower.ends_with(".properties")
                    && (p.contains("/optifine/sky/") || p.contains("/mcpatcher/sky/")))
                    || (lower.ends_with(".json") && p.contains("/sky/")))
        })
        .collect();
    candidates.sort();

    for path in candidates {
        if path.to_ascii_lowercase().ends_with(".properties") {
            let text = ws.read_text(&path).unwrap_or_default();
            let props = parse_properties(&text);
            let world = Path::new(&path)
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("world0")
                .to_string();
            let name = Path::new(&path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("sky")
                .to_string();
            let base_name = if path.contains("/mcpatcher/") {
                "mcpatcher"
            } else {
                "optifine"
            };
            let tex = resolve_sky_texture(
                ws,
                &path,
                props.get("source").map(String::as_str),
                base_name,
            );
            let Some(tex_path) = tex else {
                if let Some(ref mut list) = to_retire {
                    list.push(path.clone());
                }
                retired_paths.push(
                    Path::new(&path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&path)
                        .to_string(),
                );
                continue;
            };
            if seen.insert(format!("{world}/{name}")) {
                let is_dec = name == "sun" || name == "moon_phases";
                result.push(SkyLayer {
                    name,
                    world,
                    texture_path: tex_path,
                    layout: AtlasLayout::Optifine,
                    properties: props,
                    original_config_path: path,
                    is_decoration: is_dec,
                });
            }
        } else if let Some(Value::Object(obj)) = ws.try_parse_json(&path) {
            let is_nuit = path.starts_with("assets/nuit/");
            let kind = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if (is_nuit && kind != "square-textured")
                || (!is_nuit && kind != "single-sprite-square-textured")
            {
                continue;
            }
            let tex_ref = obj.get("texture").and_then(|v| v.as_str());
            let Some(tex_path) = resolve_sky_texture(ws, &path, tex_ref, "") else {
                if let Some(ref mut list) = to_retire {
                    list.push(path.clone());
                }
                retired_paths.push(
                    Path::new(&path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&path)
                        .to_string(),
                );
                continue;
            };
            let world = determine_world(&obj, is_nuit);
            let name = Path::new(&path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("sky")
                .to_string();
            let props = json_props_to_optifine(&obj, is_nuit);
            if seen.insert(format!("{world}/{name}")) {
                result.push(SkyLayer {
                    name,
                    world,
                    texture_path: tex_path,
                    layout: if is_nuit {
                        AtlasLayout::Nuit
                    } else {
                        AtlasLayout::FabricSkyboxes
                    },
                    properties: props,
                    original_config_path: path,
                    is_decoration: false,
                });
            }
        }
    }

    if !retired_paths.is_empty() {
        let preview = retired_paths.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
        warnings.push(format!(
            "天空扫描：自动清理 {} 条纹理缺失的失效天空规则（{preview}），保留其余有效天空层。",
            retired_paths.len()
        ));
    }
    result
}

fn resolve_sky_texture(
    ws: &PackWorkspace<'_>,
    config_path: &str,
    raw_source: Option<&str>,
    optifine_base: &str,
) -> Option<String> {
    let ns = config_path.split('/').nth(1).unwrap_or("minecraft");
    let candidate = match raw_source.map(str::trim).filter(|s| !s.is_empty()) {
        None => {
            let p = Path::new(config_path).with_extension("png");
            p.to_string_lossy().replace('\\', "/")
        }
        Some(s) => {
            let dir = Path::new(config_path)
                .parent()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            if s.starts_with("assets/") {
                s.to_string()
            } else if let Some(rest) = s.strip_prefix("./") {
                if dir.is_empty() {
                    rest.to_string()
                } else {
                    format!("{dir}/{rest}")
                }
            } else if let Some(rest) = s.strip_prefix("~/") {
                format!("assets/{ns}/{optifine_base}/{rest}")
            } else if let Some(rest) = s.strip_prefix('/') {
                format!("assets/{ns}/{rest}")
            } else if let Some((a, b)) = s.split_once(':') {
                format!("assets/{a}/{b}")
            } else {
                let c1 = format!("assets/{ns}/{s}");
                let c2 = if dir.is_empty() {
                    s.to_string()
                } else {
                    format!("{dir}/{s}")
                };
                if ws.exists(&c1) { c1 } else { c2 }
            }
        }
    };
    ws.try_resolve_case_insensitive(&candidate)
}

fn build_modern_sky_json(
    layer: &SkyLayer,
    is_nuit: bool,
    texture_id: &str,
    priority: usize,
) -> Option<Value> {
    let p = &layer.properties;
    let mut props = Map::new();
    props.insert("sunSkyTint".to_string(), json!(false));
    props.insert(
        if is_nuit { "layer" } else { "priority" }.to_string(),
        json!(priority),
    );

    if let (Some(sfi), Some(efi), Some(efo)) = (
        p.get("startFadeIn"),
        p.get("endFadeIn"),
        p.get("endFadeOut"),
    ) && let (Some(a), Some(b), Some(d)) = (
        try_parse_ticks(sfi),
        try_parse_ticks(efi),
        try_parse_ticks(efo),
    ) {
        let c = p
            .get("startFadeOut")
            .and_then(|s| try_parse_ticks(s))
            .unwrap_or_else(|| (d - ((b - a + 24000) % 24000) + 24000) % 24000);
        if is_nuit {
            let mut kf = Map::new();
            kf.insert(a.to_string(), json!(0.0));
            kf.insert(b.to_string(), json!(1.0));
            kf.insert(c.to_string(), json!(1.0));
            kf.insert(d.to_string(), json!(0.0));
            props.insert(
                "fade".to_string(),
                json!({ "duration": 24000, "keyFrames": Value::Object(kf) }),
            );
        } else {
            props.insert(
                "fade".to_string(),
                json!({
                    "startFadeIn": a,
                    "endFadeIn": b,
                    "startFadeOut": c,
                    "endFadeOut": d,
                    "alwaysOn": false
                }),
            );
        }
    } else if !is_nuit {
        props.insert("fade".to_string(), json!({ "alwaysOn": true }));
    }

    let trans = p
        .get("transition")
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|&d| d >= 0.0)
        .unwrap_or(1.0);
    let trans_ticks = (trans * 20.0).round().max(1.0) as i32;
    props.insert("transitionInDuration".to_string(), json!(trans_ticks));
    props.insert("transitionOutDuration".to_string(), json!(trans_ticks));
    props.insert(
        "rotation".to_string(),
        if is_nuit {
            json!({
                "skyboxRotation": false,
                "speed": 0.0,
                "duration": 24000,
                "axis": { "0": [90.0, 0.0, 0.0] }
            })
        } else {
            json!({
                "skyboxRotation": false,
                "rotationSpeedZ": 0.0,
                "axis": [0.0, 0.0, 0.0]
            })
        },
    );

    let mut blend = p.get("blend").map(String::as_str).unwrap_or("add");
    if is_nuit && blend == "replace" {
        blend = "alpha";
    }
    if is_nuit {
        props.insert("blend".to_string(), json!(blend));
    }

    let dim = if layer.world == "world1" {
        "minecraft:the_end"
    } else {
        "minecraft:overworld"
    };
    let mut weather_list: Vec<String> = match p.get("weather") {
        Some(w_str) => w_str
            .split_whitespace()
            .map(str::to_string)
            .collect(),
        None => vec!["clear".to_string()],
    };
    if weather_list.iter().any(|w| w == "clear") && !weather_list.iter().any(|w| w == "snow") {
        weather_list.push("snow".to_string());
    }

    let wrap = |arr: Value| -> Value {
        if is_nuit {
            json!({ "entries": arr })
        } else {
            arr
        }
    };
    let mut conditions = Map::new();
    conditions.insert("dimensions".to_string(), wrap(json!([dim])));
    conditions.insert("weather".to_string(), wrap(json!(weather_list)));
    if let Some(b_str) = p.get("biomes") {
        let biomes: Vec<String> = b_str
            .split_whitespace()
            .map(|bn| {
                if bn.contains(':') {
                    bn.to_string()
                } else {
                    format!("minecraft:{bn}")
                }
            })
            .collect();
        conditions.insert("biomes".to_string(), wrap(json!(biomes)));
    }

    let mut root = Map::new();
    root.insert("schemaVersion".to_string(), json!(if is_nuit { 1 } else { 2 }));
    root.insert(
        "type".to_string(),
        json!(if is_nuit {
            "square-textured"
        } else {
            "single-sprite-square-textured"
        }),
    );
    root.insert("texture".to_string(), json!(texture_id));
    root.insert("properties".to_string(), Value::Object(props));
    root.insert("conditions".to_string(), Value::Object(conditions));
    if !is_nuit {
        root.insert(
            "blend".to_string(),
            json!({ "type": if blend == "replace" { "disable" } else { blend } }),
        );
        root.insert(
            "decorations".to_string(),
            json!({ "showSun": false, "showMoon": false, "showStars": false }),
        );
    }
    Some(Value::Object(root))
}

fn json_props_to_optifine(obj: &Map<String, Value>, is_nuit: bool) -> HashMap<String, String> {
    let mut props = HashMap::new();
    props.insert("rotate".to_string(), "false".to_string());
    let p = obj.get("properties").and_then(|v| v.as_object());
    let blend = if is_nuit {
        p.and_then(|po| po.get("blend")).and_then(|v| v.as_str())
    } else {
        obj.get("blend")
            .and_then(|b| b.get("type"))
            .and_then(|v| v.as_str())
    };
    props.insert("blend".to_string(), blend.unwrap_or("alpha").to_string());

    if let Some(fade) = p.and_then(|po| po.get("fade")).and_then(|v| v.as_object()) {
        if is_nuit
            && let Some(kf) = fade.get("keyFrames").and_then(|v| v.as_object())
            && kf.len() == 4
        {
            let mut pts: Vec<(i32, f64)> = kf
                .iter()
                .map(|(k, v)| (k.parse::<i32>().unwrap_or(0), v.as_f64().unwrap_or(0.0)))
                .collect();
            pts.sort_by_key(|x| x.0);
            props.insert("startFadeIn".to_string(), clock(pts[0].0));
            props.insert("endFadeIn".to_string(), clock(pts[1].0));
            props.insert("startFadeOut".to_string(), clock(pts[2].0));
            props.insert("endFadeOut".to_string(), clock(pts[3].0));
        } else if !is_nuit && fade.get("alwaysOn").and_then(|v| v.as_bool()) != Some(true) {
            for k in ["startFadeIn", "endFadeIn", "startFadeOut", "endFadeOut"] {
                if let Some(tv) = fade.get(k).and_then(|v| v.as_i64()) {
                    props.insert(k.to_string(), clock(tv as i32));
                }
            }
        }
    }
    props
}

fn determine_world(obj: &Map<String, Value>, is_nuit: bool) -> String {
    let cond = obj.get("conditions");
    let mut dims = cond.and_then(|c| {
        c.get("dimensions")
            .or_else(|| c.get(if is_nuit { "skyboxes" } else { "worlds" }))
    });
    if is_nuit && let Some(d_obj) = dims.and_then(|d| d.as_object()) {
        dims = d_obj.get("entries");
    }
    let first = dims
        .and_then(|d| d.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .unwrap_or("minecraft:overworld");
    if first == "minecraft:the_end" || first == "minecraft:end" {
        "world1".to_string()
    } else {
        "world0".to_string()
    }
}

fn resolve_explicit(r: SkyTargetRuntime, format: i32) -> SkyTargetRuntime {
    match r {
        SkyTargetRuntime::Vanilla | SkyTargetRuntime::Interop => SkyTargetRuntime::Optifine,
        SkyTargetRuntime::Nuit if format >= 84 => SkyTargetRuntime::Nuit,
        SkyTargetRuntime::FabricSkyBoxes if format >= 6 => SkyTargetRuntime::FabricSkyBoxes,
        _ => SkyTargetRuntime::Optifine,
    }
}

fn to_resource_id(asset_path: &str) -> String {
    let rel = asset_path.strip_prefix("assets/").unwrap_or(asset_path);
    match rel.find('/') {
        Some(idx) if idx > 0 => format!("{}:{}", &rel[..idx], &rel[idx + 1..]),
        _ => format!("minecraft:{rel}"),
    }
}

fn try_parse_ticks(hhmm: &str) -> Option<i32> {
    let (hs, ms) = hhmm.split_once(':')?;
    let h = hs.parse::<i32>().ok()?;
    let m = ms.parse::<i32>().ok()?;
    if !(0..24).contains(&h) || !(0..60).contains(&m) {
        return None;
    }
    Some((((h * 1000 + m * 1000 / 60) - 6000) % 24000 + 24000) % 24000)
}

fn clock(tick: i32) -> String {
    let norm = ((tick % 24000) + 24000) % 24000;
    let mins = ((norm + 6000) % 24000) * 60 / 1000;
    format!("{:02}:{:02}", mins / 60, mins % 60)
}

fn parse_properties(text: &str) -> HashMap<String, String> {
    let mut dict = HashMap::new();
    for raw in text.split('\n') {
        let line = raw.trim().trim_end_matches('\r');
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        if let Some(eq) = line.find('=')
            && eq > 0
        {
            dict.insert(
                line[..eq].trim().to_string(),
                line[eq + 1..].trim().to_string(),
            );
        }
    }
    dict
}

fn get_faces(layout: AtlasLayout, overworld: bool) -> [(usize, Mat3); 6] {
    if layout == AtlasLayout::Optifine {
        let bas = mul(
            if overworld { pow(ROT_Y, 3) } else { IDENTITY },
            mul(ROT_X, pow(ROT_Z, 3)),
        );
        return [
            (4, bas),
            (1, mul(bas, ROT_X)),
            (0, mul(bas, pow(ROT_X, 3))),
            (5, mul(bas, ROT_Z)),
            (2, mul(bas, pow(ROT_Z, 2))),
            (3, mul(bas, pow(ROT_Z, 3))),
        ];
    }
    let tiles: [usize; 6] = if layout == AtlasLayout::FabricSkyboxes {
        [4, 2, 5, 3, 1, 0]
    } else {
        [0, 4, 2, 1, 5, 3]
    };
    let mats: [Mat3; 6] = [
        IDENTITY,
        ROT_X,
        mul(pow(ROT_X, 3), pow(ROT_Y, 2)),
        pow(ROT_X, 2),
        mul(ROT_Z, pow(ROT_Y, 3)),
        mul(pow(ROT_Z, 3), ROT_Y),
    ];
    [
        (tiles[0], mats[0]),
        (tiles[1], mats[1]),
        (tiles[2], mats[2]),
        (tiles[3], mats[3]),
        (tiles[4], mats[4]),
        (tiles[5], mats[5]),
    ]
}

fn mul(a: Mat3, b: Mat3) -> Mat3 {
    let mut r = [[0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    r
}

fn pow(a: Mat3, n: usize) -> Mat3 {
    let mut cur = IDENTITY;
    for _ in 0..n {
        cur = mul(cur, a);
    }
    cur
}

fn apply_vec(m: &Mat3, v: [i32; 3]) -> [i32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn dot(a: [i32; 3], b: [i32; 3]) -> i32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
