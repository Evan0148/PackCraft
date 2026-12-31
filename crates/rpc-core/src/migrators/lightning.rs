use serde_json::json;

use crate::contracts::{LightningCustomOptions, LightningScheme};
use crate::io::PackWorkspace;
use crate::migrators::glint_and_line;
use crate::target_profile::TargetProfile;

const VSH_PATH: &str = "assets/minecraft/shaders/core/rendertype_lightning.vsh";
const FSH_PATH: &str = "assets/minecraft/shaders/core/rendertype_lightning.fsh";
const JSON_PATH: &str = "assets/minecraft/shaders/core/rendertype_lightning.json";
const CONFIG_PATH: &str = "rpc/lightning.json";

#[derive(Clone, Copy)]
struct ClampedParams {
    scheme_id: i32,
    brightness: f64,
    base_brightness: f64,
    star_sparsity: f64,
    star_scale: f64,
    base_rgb: (f64, f64, f64),
    star_rgb: (f64, f64, f64),
    brighten_day_stars: bool,
    breathing_enabled: bool,
    breathing_speed: f64,
    breathing_amplitude: f64,
    translucent: bool,
    base_opacity: f64,
    overall_intensity: f64,
    parallax_enabled: bool,
    parallax_strength: f64,
    pitch_damping: f64,
    layers: u32,
    time_scale: f64,
    edge_glow: f64,
    twinkle_strength: f64,
    fog_influence: f64,
}

impl ClampedParams {
    fn from_opts(opts: &LightningCustomOptions, warnings: &mut Vec<String>) -> Self {
        let base_u8 = match glint_and_line::try_parse_hex_color(Some(&opts.base_color_hex)) {
            Some(c) => c,
            None => {
                warnings.push(format!(
                    "星空闪电底色格式无效（{}），已回退为默认色 #1E7E91。",
                    opts.base_color_hex
                ));
                (0x1E, 0x7E, 0x91)
            }
        };
        let star_u8 = match glint_and_line::try_parse_hex_color(Some(&opts.star_color_hex)) {
            Some(c) => c,
            None => {
                warnings.push(format!(
                    "星空闪电星点颜色格式无效（{}），已回退为纯白 #FFFFFF。",
                    opts.star_color_hex
                ));
                (0xFF, 0xFF, 0xFF)
            }
        };
        let scheme_id = match opts.scheme {
            LightningScheme::Starfield => 0,
            LightningScheme::Aurora => 1,
            LightningScheme::Void => 2,
            LightningScheme::PureBeam => 3,
            LightningScheme::GalaxyVortex => 4,
            LightningScheme::CrystalPrism => 5,
            LightningScheme::PixelStorm => 6,
            LightningScheme::PlasmaArc => 7,
        };
        Self {
            scheme_id,
            brightness: opts.brightness.clamp(0.2, 2.5),
            base_brightness: opts.base_brightness.clamp(0.0, 1.5),
            star_sparsity: opts.star_sparsity.clamp(40.0, 500.0),
            star_scale: opts.star_scale.clamp(0.4, 2.5),
            base_rgb: (
                base_u8.0 as f64 / 255.0,
                base_u8.1 as f64 / 255.0,
                base_u8.2 as f64 / 255.0,
            ),
            star_rgb: (
                star_u8.0 as f64 / 255.0,
                star_u8.1 as f64 / 255.0,
                star_u8.2 as f64 / 255.0,
            ),
            brighten_day_stars: opts.brighten_day_stars,
            breathing_enabled: opts.breathing_enabled,
            breathing_speed: opts.breathing_speed.clamp(0.2, 6.0),
            breathing_amplitude: opts.breathing_amplitude.clamp(0.0, 1.0),
            translucent: opts.translucent,
            base_opacity: opts.base_opacity.clamp(0.0, 1.0),
            overall_intensity: opts.overall_intensity.clamp(0.5, 5.0),
            parallax_enabled: opts.parallax_enabled,
            parallax_strength: opts.parallax_strength.clamp(0.0, 1.0),
            pitch_damping: opts.pitch_damping.clamp(0.0, 1.0),
            layers: opts.layers.clamp(1, 4),
            time_scale: opts.time_scale.clamp(0.1, 3.0),
            edge_glow: opts.edge_glow.clamp(0.0, 1.5),
            twinkle_strength: opts.twinkle_strength.clamp(0.0, 1.0),
            fog_influence: opts.fog_influence.clamp(0.0, 1.0),
        }
    }
}

pub fn apply(
    ws: &mut PackWorkspace<'_>,
    target: &TargetProfile,
    opts: Option<&LightningCustomOptions>,
    warnings: &mut Vec<String>,
) -> usize {
    let Some(opts) = opts else {
        return 0;
    };

    let config_json = json!({
        "scheme": opts.scheme,
        "preset_id": opts.preset_id,
        "brightness": opts.brightness,
        "base_brightness": opts.base_brightness,
        "star_sparsity": opts.star_sparsity,
        "star_scale": opts.star_scale,
        "base_color_hex": opts.base_color_hex,
        "star_color_hex": opts.star_color_hex,
        "brighten_day_stars": opts.brighten_day_stars,
        "breathing_enabled": opts.breathing_enabled,
        "breathing_speed": opts.breathing_speed,
        "breathing_amplitude": opts.breathing_amplitude,
        "translucent": opts.translucent,
        "base_opacity": opts.base_opacity,
        "overall_intensity": opts.overall_intensity,
        "parallax_enabled": opts.parallax_enabled,
        "parallax_strength": opts.parallax_strength,
        "pitch_damping": opts.pitch_damping,
        "layers": opts.layers,
        "time_scale": opts.time_scale,
        "edge_glow": opts.edge_glow,
        "twinkle_strength": opts.twinkle_strength,
        "fog_influence": opts.fog_influence,
    });
    ws.write_json(CONFIG_PATH, &config_json, true, true);

    if target.pack_format < 7 {
        warnings.push(
            "目标版本早于 1.17，原版资源包不支持自定义星空闪电核心着色器；已保存配置至 rpc/lightning.json。"
                .to_string(),
        );
        return 0;
    }

    let p = ClampedParams::from_opts(opts, warnings);
    let (vsh, fsh, program_json) = build_shaders(target, p);

    ws.write_text(VSH_PATH, vsh, true);
    ws.write_text(FSH_PATH, fsh, true);
    let mut written = 2usize;

    if let Some(prog) = program_json {
        ws.write_json(JSON_PATH, &prog, true, true);
        written += 1;
    }

    let scheme_name = match opts.scheme {
        LightningScheme::Starfield => "无尽贪婪·星空闪电",
        LightningScheme::Aurora => "极光星云闪电",
        LightningScheme::Void => "虚空裂隙闪电",
        LightningScheme::PureBeam => "纯净光柱闪电",
        LightningScheme::GalaxyVortex => "银河漩涡闪电",
        LightningScheme::CrystalPrism => "棱镜晶簇闪电",
        LightningScheme::PixelStorm => "复古像素雷暴",
        LightningScheme::PlasmaArc => "电弧能量闪电",
    };
    warnings.push(format!(
        "星空闪电：已按 {} 着色器管线生成「{scheme_name}」（{}）。",
        target.id,
        if target.shader_baseline == "26.3" {
            "26.3+ OIT"
        } else if target.pack_format >= 63 {
            "UBO Globals/Fog"
        } else if target.remove_shader_program_json {
            "1.21.5 无 program JSON"
        } else {
            "1.17–1.21.4 核心着色器"
        }
    ));

    written
}

fn build_shaders(target: &TargetProfile, p: ClampedParams) -> (String, String, Option<serde_json::Value>) {
    let constants = build_glsl_constants(p);
    let helpers = starfield_glsl_body();

    if target.shader_baseline == "26.3" {
        let vsh = r#"#version 330
#extension GL_ARB_separate_shader_objects : require

#include <minecraft:fog.glsl>
#include <minecraft:globals.glsl>
#include <minecraft:dynamictransforms.glsl>
#include <minecraft:projection.glsl>

layout(location = 0) in vec3 Position;
layout(location = 1) in vec4 Color;

layout(location = 0) out float sphericalVertexDistance;
layout(location = 1) out float cylindricalVertexDistance;
layout(location = 2) out vec4 vertexColor;
layout(location = 3) out vec3 localPos;
layout(location = 4) out vec3 viewPos;
layout(location = 5) out vec3 camFwd;

void main() {
    vec4 vp = ModelViewMat * vec4(Position, 1.0);
    gl_Position = ProjMat * vp;

    sphericalVertexDistance = fog_spherical_distance(Position);
    cylindricalVertexDistance = fog_cylindrical_distance(Position);
    vertexColor = Color;
    localPos = Position;
    viewPos = vp.xyz;
    camFwd = normalize(vec3(-ModelViewMat[0][2], -ModelViewMat[1][2], -ModelViewMat[2][2]));
}
"#
        .to_string();

        let fsh = format!(
            r#"#version 330
#extension GL_ARB_separate_shader_objects : require

#include <minecraft:fog.glsl>
#include <minecraft:globals.glsl>
#include <minecraft:dynamictransforms.glsl>
#include <minecraft:oit.glsl>

layout(location = 0) in float sphericalVertexDistance;
layout(location = 1) in float cylindricalVertexDistance;
layout(location = 2) in vec4 vertexColor;
layout(location = 3) in vec3 localPos;
layout(location = 4) in vec3 viewPos;
layout(location = 5) in vec3 camFwd;

#ifndef OIT_ALPHA_ONLY
layout(location = 0) out vec4 fragColor;
#endif

{constants}
{helpers}

vec4 calculateFinalColor(vec4 color) {{
    #ifdef OIT_ACCUMULATE
    color = sampleColorForAccumulation(color);
    #endif
    return color;
}}

void main() {{
    float fogFactor = 1.0 - total_fog_value(
        sphericalVertexDistance,
        cylindricalVertexDistance,
        FogEnvironmentalStart,
        FogEnvironmentalEnd,
        FogRenderDistanceStart,
        FogRenderDistanceEnd
    );
    float fade = mix(1.0, fogFactor, RPC_FOG_INFLUENCE);
    vec4 color = rpc_render_lightning(localPos, viewPos, camFwd, vertexColor, GameTime) * ColorModulator;
    color.a *= fade;
    #ifdef OIT_ALPHA_ONLY
    executeAlphaOnlyPhase(gl_FragCoord.z, color.a);
    #else
    fragColor = calculateFinalColor(color);
    #endif
}}
"#
        );
        return (vsh, fsh, None);
    }

    if target.pack_format >= 63 {
        let glsl_ver = if target.new_shader_system { "330" } else { "150" };
        let vsh = format!(
            r#"#version {glsl_ver}

#moj_import <minecraft:fog.glsl>
#moj_import <minecraft:globals.glsl>
#moj_import <minecraft:dynamictransforms.glsl>
#moj_import <minecraft:projection.glsl>

in vec3 Position;
in vec4 Color;

out float sphericalVertexDistance;
out float cylindricalVertexDistance;
out vec4 vertexColor;
out vec3 localPos;
out vec3 viewPos;
out vec3 camFwd;

void main() {{
    vec4 vp = ModelViewMat * vec4(Position, 1.0);
    gl_Position = ProjMat * vp;

    sphericalVertexDistance = fog_spherical_distance(Position);
    cylindricalVertexDistance = fog_cylindrical_distance(Position);
    vertexColor = Color;
    localPos = Position;
    viewPos = vp.xyz;
    camFwd = normalize(vec3(-ModelViewMat[0][2], -ModelViewMat[1][2], -ModelViewMat[2][2]));
}}
"#
        );

        let fsh = format!(
            r#"#version {glsl_ver}

#moj_import <minecraft:fog.glsl>
#moj_import <minecraft:globals.glsl>
#moj_import <minecraft:dynamictransforms.glsl>

in float sphericalVertexDistance;
in float cylindricalVertexDistance;
in vec4 vertexColor;
in vec3 localPos;
in vec3 viewPos;
in vec3 camFwd;

out vec4 fragColor;

{constants}
{helpers}

void main() {{
    float fogFactor = 1.0 - total_fog_value(
        sphericalVertexDistance,
        cylindricalVertexDistance,
        FogEnvironmentalStart,
        FogEnvironmentalEnd,
        FogRenderDistanceStart,
        FogRenderDistanceEnd
    );
    float fade = mix(1.0, fogFactor, RPC_FOG_INFLUENCE);
    vec4 color = rpc_render_lightning(localPos, viewPos, camFwd, vertexColor, GameTime) * ColorModulator;
    color.a *= fade;
    fragColor = color;
}}
"#
        );
        return (vsh, fsh, None);
    }

    // 1.17 – 1.21.5 legacy uniform pipeline
    let fog_ns = if target.pack_format >= 42 { "minecraft:" } else { "" };
    let vsh = r#"#version 150

in vec3 Position;
in vec4 Color;

uniform mat4 ModelViewMat;
uniform mat4 ProjMat;

out float vertexDistance;
out vec4 vertexColor;
out vec3 localPos;
out vec3 viewPos;
out vec3 camFwd;

void main() {
    vec4 vp = ModelViewMat * vec4(Position, 1.0);
    gl_Position = ProjMat * vp;

    vertexDistance = length(vp.xyz);
    vertexColor = Color;
    localPos = Position;
    viewPos = vp.xyz;
    camFwd = normalize(vec3(-ModelViewMat[0][2], -ModelViewMat[1][2], -ModelViewMat[2][2]));
}
"#
    .to_string();

    let fsh = format!(
        r#"#version 150

#moj_import <{fog_ns}fog.glsl>

uniform vec4 ColorModulator;
uniform float FogStart;
uniform float FogEnd;
uniform float GameTime;

in float vertexDistance;
in vec4 vertexColor;
in vec3 localPos;
in vec3 viewPos;
in vec3 camFwd;

out vec4 fragColor;

{constants}
{helpers}

void main() {{
    float fogFactor = linear_fog_fade(vertexDistance, FogStart, FogEnd);
    float fade = mix(1.0, fogFactor, RPC_FOG_INFLUENCE);
    vec4 color = rpc_render_lightning(localPos, viewPos, camFwd, vertexColor, GameTime) * ColorModulator;
    color.a *= fade;
    fragColor = color;
}}
"#
    );

    let program = if target.remove_shader_program_json {
        None
    } else {
        let ref_name = if target.pack_format >= 42 {
            "minecraft:core/rendertype_lightning"
        } else {
            "rendertype_lightning"
        };
        Some(json!({
            "blend": {
                "func": "add",
                "srcrgb": "srcalpha",
                "dstrgb": "1-srcalpha"
            },
            "vertex": ref_name,
            "fragment": ref_name,
            "attributes": ["Position", "Color"],
            "samplers": [],
            "uniforms": [
                { "name": "ModelViewMat", "type": "matrix4x4", "count": 16, "values": [1.0,0.0,0.0,0.0, 0.0,1.0,0.0,0.0, 0.0,0.0,1.0,0.0, 0.0,0.0,0.0,1.0] },
                { "name": "ProjMat", "type": "matrix4x4", "count": 16, "values": [1.0,0.0,0.0,0.0, 0.0,1.0,0.0,0.0, 0.0,0.0,1.0,0.0, 0.0,0.0,0.0,1.0] },
                { "name": "ColorModulator", "type": "float", "count": 4, "values": [1.0, 1.0, 1.0, 1.0] },
                { "name": "FogStart", "type": "float", "count": 1, "values": [0.0] },
                { "name": "FogEnd", "type": "float", "count": 1, "values": [1.0] },
                { "name": "GameTime", "type": "float", "count": 1, "values": [0.0] }
            ]
        }))
    };

    (vsh, fsh, program)
}

fn build_glsl_constants(p: ClampedParams) -> String {
    format!(
        r#"const int RPC_SCHEME = {scheme};
const float RPC_BRIGHTNESS = {brightness:.4};
const float RPC_BASE_BRIGHTNESS = {base_brightness:.4};
const float RPC_STAR_SPARSITY = {star_sparsity:.2};
const float RPC_STAR_SCALE = {star_scale:.4};
const vec3 RPC_BASE_COLOR = vec3({br:.5}, {bg:.5}, {bb:.5});
const vec3 RPC_STAR_COLOR = vec3({sr:.5}, {sg:.5}, {sb:.5});
const int RPC_BRIGHTEN_DAY = {brighten_day};
const int RPC_BREATHING_ENABLED = {breathing_en};
const float RPC_BREATHING_SPEED = {breathing_speed:.4};
const float RPC_BREATHING_AMP = {breathing_amp:.4};
const int RPC_TRANSLUCENT = {translucent};
const float RPC_BASE_OPACITY = {base_opacity:.4};
const float RPC_INTENSITY = {intensity:.4};
const int RPC_PARALLAX_ENABLED = {parallax_en};
const float RPC_PARALLAX_STRENGTH = {parallax_strength:.4};
const float RPC_PITCH_DAMPING = {pitch_damping:.4};
const int RPC_LAYERS = {layers};
const float RPC_TIME_SCALE = {time_scale:.4};
const float RPC_EDGE_GLOW = {edge_glow:.4};
const float RPC_TWINKLE = {twinkle:.4};
const float RPC_FOG_INFLUENCE = {fog_inf:.4};"#,
        scheme = p.scheme_id,
        brightness = p.brightness,
        base_brightness = p.base_brightness,
        star_sparsity = p.star_sparsity,
        star_scale = p.star_scale,
        br = p.base_rgb.0,
        bg = p.base_rgb.1,
        bb = p.base_rgb.2,
        sr = p.star_rgb.0,
        sg = p.star_rgb.1,
        sb = p.star_rgb.2,
        brighten_day = if p.brighten_day_stars { 1 } else { 0 },
        breathing_en = if p.breathing_enabled { 1 } else { 0 },
        breathing_speed = p.breathing_speed,
        breathing_amp = p.breathing_amplitude,
        translucent = if p.translucent { 1 } else { 0 },
        base_opacity = p.base_opacity,
        intensity = p.overall_intensity,
        parallax_en = if p.parallax_enabled { 1 } else { 0 },
        parallax_strength = p.parallax_strength,
        pitch_damping = p.pitch_damping,
        layers = p.layers,
        time_scale = p.time_scale,
        edge_glow = p.edge_glow,
        twinkle = p.twinkle_strength,
        fog_inf = p.fog_influence,
    )
}

fn starfield_glsl_body() -> &'static str {
    r#"float rpc_hash21(vec2 p) {
    p = fract(p * vec2(127.1, 311.7));
    p += dot(p, p + 34.53);
    return fract(p.x * p.y);
}

vec3 rpc_hue_shift(vec3 col, float angle) {
    float c = cos(angle);
    float s = sin(angle);
    vec3 k = vec3(0.57735027);
    return clamp(col * c + cross(k, col) * s + k * dot(k, col) * (1.0 - c), 0.0, 1.0);
}

// Avaritia-style crisp pixel-art cosmic sprites: spiral galaxies, 4-point crosses, X-sparks & dust
vec2 rpc_cosmic_layer(vec2 uv, float density, float t, float layerSeed) {
    vec2 g = uv * density;
    vec2 cell = floor(g);
    vec2 f = fract(g) - 0.5;
    float rnd = rpc_hash21(cell + layerSeed * 19.73);
    if (rnd < 0.61) {
        return vec2(0.0);
    }
    vec2 jitter = (vec2(rpc_hash21(cell + 3.17), rpc_hash21(cell + 7.91)) - 0.5) * 0.44;
    vec2 d = (f - jitter) / max(RPC_STAR_SCALE, 0.25);

    // Pixel-snap inside cell (14x14) for authentic Minecraft Avaritia sprite crispness
    vec2 pd = floor(d * 14.0 + 0.5) / 14.0;
    float r = length(pd);
    float twinklePhase = t * (1.5 + fract(rnd * 23.1) * 3.1) + rnd * 6.28318;
    float twinkle = mix(1.0, 0.46 + 0.54 * sin(twinklePhase), RPC_TWINKLE);

    float coreMask = 0.0;
    float tintMask = 0.0;

    if (rnd > 0.925) {
        // Hero swirling pixel spiral galaxy
        float ang = atan(pd.y, pd.x);
        float spiral = sin(ang * 2.0 + r * 24.0 - t * 1.45 + rnd * 12.0);
        float arms = smoothstep(0.10, 0.78, spiral) * smoothstep(0.42, 0.04, r);
        float center = smoothstep(0.16, 0.02, r);
        coreMask = (center * 1.45 + arms * 0.85) * twinkle;
        tintMask = arms * 0.95 * twinkle;
    } else if (rnd > 0.83) {
        // Crisp pixel 4-point starburst (+)
        float ax = abs(pd.x);
        float ay = abs(pd.y);
        float armH = step(ay, 0.055) * smoothstep(0.32, 0.02, ax);
        float armV = step(ax, 0.055) * smoothstep(0.32, 0.02, ay);
        float center = smoothstep(0.13, 0.02, r);
        coreMask = (center * 1.15 + max(armH, armV) * 0.92) * twinkle;
        tintMask = max(armH, armV) * 0.68 * twinkle;
    } else if (rnd > 0.74) {
        // Diagonal pixel X spark
        vec2 rd = vec2(pd.x + pd.y, pd.x - pd.y) * 0.70710678;
        float diag1 = step(abs(rd.x), 0.05) * smoothstep(0.24, 0.01, abs(rd.y));
        float diag2 = step(abs(rd.y), 0.05) * smoothstep(0.24, 0.01, abs(rd.x));
        coreMask = max(diag1, diag2) * 0.96 * twinkle;
        tintMask = coreMask * 0.85;
    } else {
        // Fine pinpoint pixel cosmic dust
        float px = step(max(abs(pd.x), abs(pd.y)), 0.068);
        float glow = smoothstep(0.15, 0.02, r) * 0.52;
        coreMask = (px * 0.92 + glow) * twinkle;
        tintMask = glow * twinkle;
    }

    return vec2(coreMask, tintMask);
}

vec4 rpc_render_lightning(vec3 pos, vec3 vp, vec3 camFwdDir, vec4 vcol, float gameTime) {
    float t = gameTime * 1200.0 * RPC_TIME_SCALE;
    // Isotropic 1:1 camera-space projection so pixel galaxies & crosses never stretch or seam.
    vec3 viewDir = normalize(vp);
    vec2 screenUv = viewDir.xy / max(-viewDir.z, 0.28);

    // Uniform camera-orientation parallax (constant across bolt, pitch-damped cleanly)
    vec3 cf = normalize(camFwdDir);
    float camYaw = atan(cf.x, cf.z);
    float camPitch = asin(clamp(cf.y, -0.999, 0.999));
    vec2 parallaxVec = vec2(camYaw, -camPitch * mix(1.0, 0.22, RPC_PITCH_DAMPING));

    vec2 baseUv = screenUv * 1.18 + ((RPC_PARALLAX_ENABLED == 1) ? parallaxVec * (0.28 + RPC_PARALLAX_STRENGTH * 0.55) : vec2(0.0));
    vec2 sampleUv = (RPC_SCHEME == 6) ? (floor(baseUv * 24.0) / 24.0) : baseUv;

    vec3 bgBase = RPC_BASE_COLOR * RPC_BASE_BRIGHTNESS;
    if (RPC_BREATHING_ENABLED == 1) {
        float breathWave = sin(t * RPC_BREATHING_SPEED * 0.45);
        float shift = breathWave * 0.65 * RPC_BREATHING_AMP;
        float pulse = 0.85 + 0.15 * cos(t * RPC_BREATHING_SPEED * 0.65) * RPC_BREATHING_AMP;
        bgBase = rpc_hue_shift(bgBase, shift) * pulse;
    }

    float starCore = 0.0;
    float starTint = 0.0;
    if (RPC_SCHEME != 3) {
        float densityBase = clamp(240.0 / max(RPC_STAR_SPARSITY, 24.0), 0.35, 4.5) * 4.8;
        for (int i = 0; i < 4; i++) {
            if (i >= RPC_LAYERS) break;
            float fi = float(i + 1);
            float pScale = (RPC_PARALLAX_ENABLED == 1) ? (RPC_PARALLAX_STRENGTH * (0.45 + fi * 0.55)) : 0.0;
            vec2 luv = sampleUv + parallaxVec * pScale + vec2(t * 0.006 * fi, -t * 0.011 * fi);
            if (RPC_SCHEME == 4) {
                float ang = luv.y * 2.2 + t * 0.14 * fi;
                float ca = cos(ang);
                float sa = sin(ang);
                luv = mat2(ca, -sa, sa, ca) * (luv - 0.5) + 0.5;
            }
            float layerWeight = (RPC_SCHEME == 2 || RPC_SCHEME == 7) ? (1.25 / fi) : (1.0 / (0.62 + fi * 0.34));
            vec2 starHit = rpc_cosmic_layer(luv, densityBase * (0.78 + fi * 0.36), t, fi);
            starCore += starHit.x * layerWeight;
            starTint += starHit.y * layerWeight;
        }
        if (RPC_SCHEME == 7) {
            starCore *= 0.58;
            starTint *= 0.58;
        }
    }

    vec3 nebula = bgBase;
    if (RPC_SCHEME == 0) {
        float swirl = 0.5 + 0.5 * sin(baseUv.x * 11.0 + baseUv.y * 7.5 + t * 0.35);
        float swirl2 = 0.5 + 0.5 * cos(baseUv.x * 6.0 - baseUv.y * 13.0 - t * 0.24);
        nebula = bgBase * (0.58 + 0.55 * swirl) + rpc_hue_shift(RPC_BASE_COLOR, 0.85) * swirl2 * 0.30 * RPC_BASE_BRIGHTNESS;
    } else if (RPC_SCHEME == 1) {
        float ribbon = pow(0.5 + 0.5 * sin(baseUv.x * 10.0 + sin(baseUv.y * 7.0 + t * 0.4) * 2.0), 2.2);
        vec3 auroraAlt = rpc_hue_shift(RPC_BASE_COLOR, 1.35);
        nebula = mix(bgBase * 0.42, mix(RPC_BASE_COLOR, auroraAlt, ribbon) * max(RPC_BASE_BRIGHTNESS, 0.25), 0.72 + 0.28 * ribbon);
    } else if (RPC_SCHEME == 2) {
        float crack = smoothstep(0.65, 1.0, 0.5 + 0.5 * sin(baseUv.x * 22.0 + baseUv.y * 15.0 + t * 0.5));
        nebula = bgBase * 0.22 + RPC_BASE_COLOR * crack * 0.58 * RPC_BASE_BRIGHTNESS;
    } else if (RPC_SCHEME == 4) {
        float angle = atan(baseUv.y - 0.5, baseUv.x - 0.5);
        float dist = length(baseUv - 0.5);
        float spiral = pow(0.5 + 0.5 * sin(angle * 3.0 - dist * 16.0 + t * 0.65), 1.8);
        vec3 armCol = rpc_hue_shift(RPC_BASE_COLOR, 0.75 + spiral * 0.65);
        nebula = mix(bgBase * 0.35, armCol * max(RPC_BASE_BRIGHTNESS, 0.3), spiral * 0.85);
    } else if (RPC_SCHEME == 5) {
        vec2 facet = abs(fract(baseUv * 9.0 + vec2(t * 0.03, -t * 0.02)) - 0.5);
        float shard = smoothstep(0.0, 0.42, facet.x + facet.y);
        float prism = 0.5 + 0.5 * sin((facet.x - facet.y) * 18.0 + t * 0.9);
        nebula = mix(rpc_hue_shift(RPC_BASE_COLOR, 1.15), rpc_hue_shift(RPC_BASE_COLOR, -0.75), prism) * (0.45 + 0.65 * shard) * max(RPC_BASE_BRIGHTNESS, 0.25);
    } else if (RPC_SCHEME == 6) {
        float px = rpc_hash21(floor(sampleUv * 24.0) + floor(t * 3.0) * 0.37);
        float stepVal = floor(px * 4.0) / 3.0;
        nebula = bgBase * (0.55 + 0.65 * stepVal) + rpc_hue_shift(RPC_BASE_COLOR, 0.45) * step(0.84, px) * 0.35;
    } else if (RPC_SCHEME == 7) {
        float arcA = smoothstep(0.85, 1.0, 0.5 + 0.5 * sin(baseUv.y * 30.0 + sin(baseUv.x * 16.0 + t * 2.2) * 3.2 - t * 2.8));
        float arcB = smoothstep(0.87, 1.0, 0.5 + 0.5 * cos(baseUv.x * 24.0 - sin(baseUv.y * 14.0 - t * 1.9) * 2.8 + t * 2.1));
        nebula = bgBase * 0.40 + (RPC_BASE_COLOR + RPC_STAR_COLOR * 0.7) * (arcA + arcB * 0.85) * 0.65;
    } else {
        float core = 0.7 + 0.3 * cos(baseUv.y * 18.0 - t * 1.4);
        nebula = bgBase * (0.95 + 0.35 * core) + RPC_STAR_COLOR * 0.16 * core;
    }

    float dayBoost = (RPC_BRIGHTEN_DAY == 1) ? 1.55 : 1.0;
    vec3 starTintCol = mix(RPC_BASE_COLOR, RPC_STAR_COLOR, 0.65);
    vec3 starCol = (RPC_STAR_COLOR * starCore + starTintCol * starTint * 0.6) * dayBoost * (0.78 + 0.22 * RPC_INTENSITY * 0.3);
    float rim = pow(clamp(1.0 - abs(vcol.a - 0.45) * 0.7, 0.0, 1.0), 1.4) * RPC_EDGE_GLOW;
    vec3 rgb = (nebula + starCol + RPC_BASE_COLOR * rim * 0.20) * RPC_BRIGHTNESS;
    rgb = clamp(rgb, 0.0, 1.0);

    float alpha = 1.0;
    if (RPC_TRANSLUCENT == 1) {
        float bgAlpha = RPC_BASE_OPACITY * (RPC_SCHEME == 2 ? 0.52 : 0.68);
        float rawAlpha = clamp(bgAlpha + starCore * 0.95 + rim * 0.22, 0.0, 1.0);
        alpha = clamp(rawAlpha * max(vcol.a, 0.24) * (RPC_INTENSITY * 0.34), 0.0, 1.0);
    } else {
        alpha = clamp(max(vcol.a, 0.92), 0.0, 1.0);
    }

    return vec4(rgb, alpha);
}"#
}
