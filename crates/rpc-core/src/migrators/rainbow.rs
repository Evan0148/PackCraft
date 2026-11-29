use serde_json::{Map, Value, json};

use crate::imaging::RgbaImage;
use crate::io::PackWorkspace;
use crate::target_profile::TargetProfile;

pub const GLSL_EXPRESSION: &str = "clamp(abs(fract(vec3(GameTime * 200.0) + vec3(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0, 0.0, 1.0)";

pub fn color_at_phase(phase: f64) -> (u8, u8, u8) {
    fn channel(p: f64, offset: f64) -> u8 {
        let mut t = (p + offset) % 1.0;
        if t < 0.0 {
            t += 1.0;
        }
        let v = ((t * 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
        (v * 255.0).round() as u8
    }
    (
        channel(phase, 0.0),
        channel(phase, 2.0 / 3.0),
        channel(phase, 1.0 / 3.0),
    )
}

pub fn recolor_visible_pixels(source: &RgbaImage, color: (u8, u8, u8)) -> RgbaImage {
    let mut copy = source.clone();
    for px in copy.pixels.chunks_exact_mut(4) {
        if px[3] > 0 {
            px[0] = color.0;
            px[1] = color.1;
            px[2] = color.2;
        }
    }
    copy
}

pub fn animate<F>(
    image: &RgbaImage,
    existing_mcmeta_json: Option<&str>,
    paint: F,
) -> Result<(RgbaImage, String), String>
where
    F: Fn(&RgbaImage, (u8, u8, u8)) -> RgbaImage,
{
    let mut metadata: Map<String, Value> = existing_mcmeta_json
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();

    let anim = metadata.get("animation").and_then(|v| v.as_object());
    let explicit_w = anim
        .and_then(|a| a.get("width"))
        .and_then(|v| v.as_i64())
        .map(|v| v as usize);
    let explicit_h = anim
        .and_then(|a| a.get("height"))
        .and_then(|v| v.as_i64())
        .map(|v| v as usize);
    let min_side = image.width.min(image.height);
    let (width, height) = match (explicit_w, explicit_h) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, image.height),
        (None, Some(h)) => (image.width, h),
        (None, None) => (min_side, min_side),
    };

    if width == 0 || height == 0 || image.width % width != 0 || image.height % height != 0 {
        return Err("动态彩色的原贴图帧尺寸无效。".to_string());
    }

    let cols = image.width / width;
    let rows = image.height / height;
    let count = cols * rows;
    let interpolate = count == 1
        || anim
            .and_then(|a| a.get("interpolate"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
    let frametime = anim
        .and_then(|a| a.get("frametime"))
        .and_then(|v| v.as_i64())
        .unwrap_or(1);
    if frametime <= 0 || frametime > 120_000 {
        return Err("原贴图帧时间超出范围。".to_string());
    }

    let mut frames: Vec<(usize, i64)> = Vec::new();
    if let Some(arr) = anim.and_then(|a| a.get("frames")).and_then(|v| v.as_array()) {
        for entry in arr {
            let mut idx_val: i64 = -1;
            let mut time = frametime;
            if let Some(simple) = entry.as_i64() {
                idx_val = simple;
            } else if let Some(obj) = entry.as_object() {
                idx_val = obj.get("index").and_then(|v| v.as_i64()).unwrap_or(-1);
                if let Some(ot) = obj.get("time").and_then(|v| v.as_i64()) {
                    time = ot;
                }
            }
            if idx_val < 0 || (idx_val as usize) >= count || time <= 0 || time > 120_000 {
                return Err("原贴图帧编号或时间无效。".to_string());
            }
            frames.push((idx_val as usize, time));
        }
    } else {
        for i in 0..count {
            frames.push((i, frametime));
        }
    }

    if frames.is_empty() || frames.len() > 4096 {
        return Err("原动画帧列表无效或过长。".to_string());
    }

    let cycle: i64 = frames.iter().map(|(_, t)| *t).sum();
    if cycle <= 0 || cycle > 120_000 {
        return Err("原动画周期过长，无法安全添加动态彩色。".to_string());
    }

    let duration = (cycle / gcd(cycle, 120)) * 120;
    if duration <= 0 || duration > 240_000 {
        return Err("原动画与彩色动画的公共周期过长。".to_string());
    }

    let mut sprites: Vec<RgbaImage> = Vec::new();
    let mut indexes: std::collections::HashMap<(usize, i64), usize> =
        std::collections::HashMap::new();
    let mut timeline: Vec<Value> = Vec::new();
    let mut tick = 0i64;
    let mut frame_cursor = 0usize;
    let mut remaining = frames[0].1;

    while tick < duration {
        let src_idx = frames[frame_cursor].0;
        let hue = (tick / 5) % 24;
        let key = (src_idx, hue);
        let out_index = match indexes.get(&key) {
            Some(&idx) => idx,
            None => {
                let idx = sprites.len();
                let sx = (src_idx % cols) * width;
                let sy = (src_idx / cols) * height;
                let tile = image.crop(sx, sy, width, height);
                sprites.push(paint(&tile, color_at_phase(hue as f64 / 24.0)));
                indexes.insert(key, idx);
                idx
            }
        };

        let step = remaining.min((5 - tick % 5).min(duration - tick));
        let merged = if let Some(Value::Object(last)) = timeline.last_mut()
            && last.get("index").and_then(|v| v.as_u64()) == Some(out_index as u64)
            && let Some(prev_time) = last.get("time").and_then(|v| v.as_i64())
        {
            last.insert("time".to_string(), json!(prev_time + step));
            true
        } else {
            false
        };
        if !merged {
            timeline.push(json!({ "index": out_index, "time": step }));
        }

        tick += step;
        remaining -= step;
        if remaining == 0 {
            frame_cursor = (frame_cursor + 1) % frames.len();
            remaining = frames[frame_cursor].1;
        }
    }

    let mut strip = RgbaImage::new(width, height * sprites.len()).map_err(|e| e.to_string())?;
    for (i, sp) in sprites.iter().enumerate() {
        strip.paste(sp, 0, i * height, false);
    }

    let mut anim_out = Map::new();
    anim_out.insert("width".to_string(), json!(width));
    anim_out.insert("height".to_string(), json!(height));
    anim_out.insert("frametime".to_string(), json!(5));
    anim_out.insert("interpolate".to_string(), json!(interpolate));
    anim_out.insert("frames".to_string(), Value::Array(timeline));
    metadata.insert("animation".to_string(), Value::Object(anim_out));

    let json = serde_json::to_string(&Value::Object(metadata)).unwrap_or_else(|_| "{}".to_string());
    Ok((strip, json))
}

pub fn apply_crosshair(ws: &mut PackWorkspace<'_>, target: &TargetProfile, warnings: &mut Vec<String>) {
    let path = if target.pack_format >= 18 {
        "assets/minecraft/textures/gui/sprites/hud/crosshair.png"
    } else {
        "assets/minecraft/textures/gui/icons.png"
    };
    let Some(img) = ws.try_open_image(path) else {
        return;
    };

    let tile_size = if target.pack_format >= 18 {
        img.width.min(img.height)
    } else {
        (img.width / 256).max(1) * 15
    };
    let tile = img.crop(0, 0, tile_size.min(img.width), tile_size.min(img.height));

    if target.pack_format >= 18 {
        if let Ok((strip, mcmeta)) = animate(&tile, None, recolor_visible_pixels) {
            ws.write_png(path, &strip, true);
            ws.write_text(&format!("{path}.mcmeta"), format!("{mcmeta}\n"), true);
        }
    } else if let Ok((strip, _)) = animate(&tile, None, recolor_visible_pixels) {
        let anim_png = "assets/minecraft/optifine/anim/rpc_rainbow/crosshair.png";
        let anim_props = "assets/minecraft/optifine/anim/rpc_rainbow/crosshair.properties";
        ws.write_png(anim_png, &strip, true);
        let rel = path.strip_prefix("assets/minecraft/").unwrap_or(path);
        let props = format!(
            "from=./crosshair.png\nto={rel}\nx=0\ny=0\nw={}\nh={}\nduration=5\ninterpolate=true\n",
            tile.width, tile.height
        );
        ws.write_text(anim_props, props, true);
        warnings.push("动态彩色准星：目标早于 1.20.2，需要客户端支持 OptiFine 自定义纹理动画；普通原版客户端仅显示静态准星。".to_string());
    }
}

pub fn clear_crosshair_animation(ws: &mut PackWorkspace<'_>) {
    ws.delete("assets/minecraft/optifine/anim/rpc_rainbow/crosshair.png", true);
    ws.delete("assets/minecraft/optifine/anim/rpc_rainbow/crosshair.properties", true);
}

fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a.max(1)
}
