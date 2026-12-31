import type { LightningCustomOptions, LightningScheme } from "../../../lib/types";
import { BLOCK_TEXTURES } from "../preview/mcAssets";
import { parseRgbNorm } from "./model";

export type CameraPresetKey = "angled" | "heroic" | "front";

export interface CameraPreset {
  key: CameraPresetKey;
  label: string;
  yaw: number;
  pitch: number;
  distance: number;
  targetY: number;
  fov: number;
}

export const CAMERA_PRESETS: CameraPreset[] = [
  { key: "angled", label: "斜角视角", yaw: 0.48, pitch: -0.22, distance: 11.4, targetY: 0.68, fov: 45 },
  { key: "heroic", label: "仰视视角", yaw: -0.34, pitch: 0.04, distance: 9.8, targetY: 1.75, fov: 48 },
  { key: "front", label: "正面视角", yaw: 0.0, pitch: -0.24, distance: 10.8, targetY: 0.65, fov: 44 },
];

function schemeToInt(scheme: LightningScheme): number {
  switch (scheme) {
    case "Starfield":
      return 0;
    case "Aurora":
      return 1;
    case "Void":
      return 2;
    case "PureBeam":
      return 3;
    case "GalaxyVortex":
      return 4;
    case "CrystalPrism":
      return 5;
    case "PixelStorm":
      return 6;
    case "PlasmaArc":
      return 7;
  }
}

function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function mat4Perspective(fovRad: number, aspect: number, near: number, far: number): Float32Array {
  const f = 1.0 / Math.tan(fovRad * 0.5);
  const nf = 1.0 / (near - far);
  return new Float32Array([
    f / aspect, 0, 0, 0,
    0, f, 0, 0,
    0, 0, (far + near) * nf, -1,
    0, 0, 2 * far * near * nf, 0,
  ]);
}

function vec3Sub(a: [number, number, number], b: [number, number, number]): [number, number, number] {
  return [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
}

function vec3Cross(a: [number, number, number], b: [number, number, number]): [number, number, number] {
  return [
    a[1] * b[2] - a[2] * b[1],
    a[2] * b[0] - a[0] * b[2],
    a[0] * b[1] - a[1] * b[0],
  ];
}

function vec3Norm(v: [number, number, number]): [number, number, number] {
  const len = Math.hypot(v[0], v[1], v[2]) || 1;
  return [v[0] / len, v[1] / len, v[2] / len];
}

function vec3Dot(a: [number, number, number], b: [number, number, number]): number {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

function mat4LookAt(
  eye: [number, number, number],
  target: [number, number, number],
): {
  view: Float32Array;
  right: [number, number, number];
  up: [number, number, number];
  fwd: [number, number, number];
} {
  const fwd = vec3Norm(vec3Sub(target, eye));
  const zAxis: [number, number, number] = [-fwd[0], -fwd[1], -fwd[2]];
  const right = vec3Norm(vec3Cross([0, 1, 0], zAxis));
  const up = vec3Cross(zAxis, right);
  const view = new Float32Array([
    right[0], up[0], zAxis[0], 0,
    right[1], up[1], zAxis[1], 0,
    right[2], up[2], zAxis[2], 0,
    -vec3Dot(right, eye), -vec3Dot(up, eye), -vec3Dot(zAxis, eye), 1,
  ]);
  return { view, right, up, fwd };
}

/* -------------------------------------------------------------------------- */
/*  GLSL Shaders (WebGL 1.0 / GLSL ES 1.00 — universally compatible)          */
/* -------------------------------------------------------------------------- */

const SKY_VSH = `
attribute vec2 aPos;
varying vec2 vNdc;
void main() {
    vNdc = aPos;
    gl_Position = vec4(aPos, 0.999, 1.0);
}
`;

const SKY_FSH = `
precision highp float;
varying vec2 vNdc;

uniform vec3 uCamRight;
uniform vec3 uCamUp;
uniform vec3 uCamFwd;
uniform float uTanHalfFov;
uniform float uAspect;
uniform float uTime;
uniform float uDay;
uniform float uFlash;
uniform vec3 uBoltColor;

float hash21(vec2 p) {
    p = fract(p * vec2(127.1, 311.7));
    p += dot(p, p + 34.53);
    return fract(p.x * p.y);
}

void main() {
    vec3 ray = normalize(
        uCamFwd +
        uCamRight * (vNdc.x * uAspect * uTanHalfFov) +
        uCamUp * (vNdc.y * uTanHalfFov)
    );
    float elev = clamp(ray.y * 0.5 + 0.5, 0.0, 1.0);

    // Night sky gradient matching Minecraft midnight sky
    vec3 nightTop = vec3(0.016, 0.028, 0.062);
    vec3 nightMid = vec3(0.045, 0.072, 0.135);
    vec3 nightLow = vec3(0.072, 0.105, 0.175);
    vec3 nightCol = mix(nightLow, nightMid, smoothstep(0.28, 0.56, elev));
    nightCol = mix(nightCol, nightTop, smoothstep(0.52, 0.92, elev));

    // Spherical 3D crisp Minecraft night stars
    float yaw = atan(ray.x, ray.z);
    float pitch = asin(clamp(ray.y, -0.999, 0.999));
    vec2 sphereUv = vec2(yaw / 6.2831853 + 0.5, pitch / 3.1415926 + 0.5);
    float starVis = 0.0;
    for (int layer = 0; layer < 2; layer++) {
        float scale = (layer == 0) ? 88.0 : 148.0;
        vec2 g = sphereUv * vec2(scale * 2.0, scale);
        vec2 cell = floor(g);
        vec2 f = fract(g) - 0.5;
        float rnd = hash21(cell + float(layer) * 41.7);
        if (rnd > 0.968) {
            vec2 jitter = (vec2(hash21(cell + 13.1), hash21(cell + 29.3)) - 0.5) * 0.55;
            vec2 d = f - jitter;
            float sz = (layer == 0) ? 0.14 : 0.10;
            float dotStar = smoothstep(sz, 0.01, max(abs(d.x), abs(d.y)));
            float tw = 0.62 + 0.38 * sin(uTime * (1.2 + fract(rnd * 17.0) * 2.2) + rnd * 6.2831);
            starVis += dotStar * tw * (0.45 + 0.55 * fract(rnd * 73.1));
        }
    }
    nightCol += vec3(0.84, 0.91, 1.0) * starVis * smoothstep(0.18, 0.48, elev);

    // Subtle lightning sky glow & strike flash
    float centerGlow = pow(max(0.0, 1.0 - length(vNdc * vec2(0.85, 0.65))), 2.2);
    nightCol += uBoltColor * (0.045 + uFlash * 0.14) * centerGlow;

    // Day sky gradient + crisp Minecraft blocky clouds overhead
    vec3 dayTop = vec3(0.42, 0.63, 0.95);
    vec3 dayMid = vec3(0.64, 0.80, 0.99);
    vec3 dayHor = vec3(0.83, 0.91, 1.0);
    vec3 dayCol = mix(dayHor, dayMid, smoothstep(0.35, 0.62, elev));
    dayCol = mix(dayCol, dayTop, smoothstep(0.60, 0.95, elev));
    if (ray.y > 0.06) {
        vec2 cloudPos = ray.xz / (ray.y + 0.06) * 1.15 + vec2(uTime * 0.035, 0.0);
        vec2 cg = floor(cloudPos * 2.2);
        float cRnd = hash21(cg);
        float cMask = step(0.76, cRnd) * smoothstep(0.06, 0.24, ray.y) * smoothstep(0.85, 0.25, ray.y);
        dayCol = mix(dayCol, vec3(0.97, 0.98, 1.0), cMask * 0.52);
    }
    dayCol += uBoltColor * uFlash * 0.08 * centerGlow;

    vec3 col = mix(nightCol, dayCol, uDay);
    gl_FragColor = vec4(col, 1.0);
}
`;

const BLOCK_VSH = `
attribute vec3 aPos;
attribute vec3 aNormal;
attribute vec2 aUv;

uniform mat4 uProj;
uniform mat4 uView;

varying vec3 vWorldPos;
varying vec3 vNormal;
varying vec2 vUv;

void main() {
    vWorldPos = aPos;
    vNormal = aNormal;
    vUv = aUv;
    gl_Position = uProj * uView * vec4(aPos, 1.0);
}
`;

const BLOCK_FSH = `
precision highp float;

varying vec3 vWorldPos;
varying vec3 vNormal;
varying vec2 vUv;

uniform sampler2D uTex;
uniform float uDay;
uniform float uFlash;
uniform vec3 uBoltColor;

void main() {
    vec4 tex = texture2D(uTex, vUv);
    // Authentic Minecraft directional face shading (top=1.0, Z=0.80, X=0.62)
    float faceShade = 0.80;
    if (vNormal.y > 0.5) faceShade = 1.0;
    else if (vNormal.y < -0.5) faceShade = 0.45;
    else if (abs(vNormal.x) > 0.5) faceShade = 0.62;

    // Gentle vertical ambient gradient on chunk side walls
    float depthAo = mix(0.78, 1.0, smoothstep(-4.1, -0.3, vWorldPos.y));

    // Ambient night vs day lighting
    float ambient = mix(0.46, 0.98, uDay);

    // Dynamic bolt impact point light right above (0, 0.45, 0)
    vec3 toLight = vec3(0.0, 0.65, 0.0) - vWorldPos;
    float dist = length(toLight);
    float ndl = max(0.0, dot(normalize(vNormal), normalize(toLight)));
    float atten = 1.0 / (1.0 + dist * dist * 0.16);
    float strikeGlow = atten * (0.35 + 0.65 * ndl) * (0.48 + uFlash * 0.62);

    vec3 lit = tex.rgb * faceShade * depthAo * ambient;
    lit += tex.rgb * mix(vec3(0.85, 0.97, 1.0), uBoltColor, 0.55) * strikeGlow * mix(1.0, 0.32, uDay);

    // Subtle crisp cyan-white splash right under the shaft center on the grass top
    if (vNormal.y > 0.5) {
        float r2 = length(vWorldPos.xz);
        float foot = exp(-r2 * r2 * 1.45) * (0.28 + uFlash * 0.35);
        lit += mix(uBoltColor, vec3(0.9, 1.0, 1.0), 0.38) * foot;
    }

    gl_FragColor = vec4(clamp(lit, 0.0, 1.0), 1.0);
}
`;

const LIGHTNING_VSH = `
attribute vec3 aPos;
attribute float aShellAlpha;
attribute float aShellId;

uniform mat4 uProj;
uniform mat4 uView;

varying vec3 vLocalPos;
varying vec3 vViewPos;
varying float vShellAlpha;
varying float vShellId;

void main() {
    vec4 vp = uView * vec4(aPos, 1.0);
    vLocalPos = aPos;
    vViewPos = vp.xyz;
    vShellAlpha = aShellAlpha;
    vShellId = aShellId;
    gl_Position = uProj * vp;
}
`;

const LIGHTNING_FSH = `
precision highp float;

varying vec3 vLocalPos;
varying vec3 vViewPos;
varying float vShellAlpha;
varying float vShellId;

uniform int uScheme;
uniform float uTime;
uniform float uBrightness;
uniform float uBaseBrightness;
uniform float uStarSparsity;
uniform float uStarScale;
uniform vec3 uBaseColor;
uniform vec3 uStarColor;
uniform int uBrightenDay;
uniform float uDay;
uniform int uBreathingEnabled;
uniform float uBreathingSpeed;
uniform float uBreathingAmp;
uniform int uTranslucent;
uniform float uBaseOpacity;
uniform float uIntensity;
uniform int uParallaxEnabled;
uniform float uParallaxStrength;
uniform float uPitchDamping;
uniform int uLayers;
uniform float uEdgeGlow;
uniform float uTwinkle;
uniform float uFlash;
uniform vec2 uResolution;
uniform vec3 uCamPos;
uniform float uCamYaw;
uniform float uCamPitch;

float rpc_hash21(vec2 p) {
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

// Authentic Avaritia pixel-art cosmic sprites: spiral galaxies, 4-point crosses, X-sparks & dust
vec2 rpc_cosmic_layer(vec2 uv, float density, float t, float layerSeed) {
    vec2 g = uv * density;
    vec2 cell = floor(g);
    vec2 f = fract(g) - 0.5;
    float rnd = rpc_hash21(cell + layerSeed * 19.73);
    if (rnd < 0.61) {
        return vec2(0.0);
    }
    vec2 jitter = (vec2(rpc_hash21(cell + 3.17), rpc_hash21(cell + 7.91)) - 0.5) * 0.42;
    vec2 d = (f - jitter) / max(uStarScale, 0.25);

    // Chunky 14x14 Minecraft pixel-art quantization (1:1 square, never stretched)
    vec2 pd = floor(d * 14.0 + 0.5) / 14.0;
    float r = length(pd);
    float twinklePhase = t * (1.5 + fract(rnd * 23.1) * 3.1) + rnd * 6.28318;
    float twinkle = mix(1.0, 0.46 + 0.54 * sin(twinklePhase), uTwinkle);

    float coreMask = 0.0;
    float tintMask = 0.0;

    if (rnd > 0.925) {
        // Hero swirling pixel spiral galaxy (like the glowing white-cyan swirl in Avaritia cosmic)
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

void main() {
    float t = uTime;
    // Isotropic 1:1 screen-space base UV so pixel galaxies & crosses never stretch
    vec2 screenUv = (gl_FragCoord.xy - 0.5 * uResolution) / max(min(uResolution.x, uResolution.y), 1.0);
    // Uniform camera-angle parallax vector with pitch damping (End Portal / Avaritia feel)
    vec2 camParallax = vec2(uCamYaw, -uCamPitch * mix(1.0, 0.22, uPitchDamping));
    vec2 baseUv = screenUv * 1.05 + ((uParallaxEnabled == 1) ? camParallax * (0.28 + uParallaxStrength * 0.55) : vec2(0.0));
    vec2 sampleUv = (uScheme == 6) ? (floor(baseUv * 24.0) / 24.0) : baseUv;

    vec3 bgBase = uBaseColor * max(uBaseBrightness, 0.0) * 1.18;
    if (uBreathingEnabled == 1) {
        float breathWave = sin(t * uBreathingSpeed * 0.45);
        float shift = breathWave * 0.52 * uBreathingAmp;
        float pulse = 0.88 + 0.14 * cos(t * uBreathingSpeed * 0.65) * uBreathingAmp;
        bgBase = rpc_hue_shift(bgBase, shift) * pulse;
    }

    float starCore = 0.0;
    float starTint = 0.0;
    if (uScheme != 3) {
        float densityBase = clamp(240.0 / max(uStarSparsity, 24.0), 0.35, 4.5) * 5.6;
        for (int i = 0; i < 4; i++) {
            if (i >= uLayers) break;
            float fi = float(i + 1);
            float pScale = (uParallaxEnabled == 1) ? (uParallaxStrength * (0.45 + fi * 0.55)) : 0.0;
            vec2 luv = sampleUv + camParallax * pScale + vec2(t * 0.011 * fi, -t * 0.016 * fi);
            if (uScheme == 4) {
                float ang = luv.y * 2.2 + t * 0.16 * fi;
                float ca = cos(ang);
                float sa = sin(ang);
                luv = mat2(ca, -sa, sa, ca) * luv;
            }
            float layerWeight = (uScheme == 2 || uScheme == 7) ? (1.28 / fi) : (1.0 / (0.58 + fi * 0.32));
            vec2 starHit = rpc_cosmic_layer(luv, densityBase * (0.76 + fi * 0.32), t, fi);
            starCore += starHit.x * layerWeight;
            starTint += starHit.y * layerWeight;
        }
        if (uScheme == 7) {
            starCore *= 0.58;
            starTint *= 0.58;
        }
    }

    vec3 nebula = bgBase;
    if (uScheme == 0) {
        float swirl = 0.5 + 0.5 * sin(baseUv.x * 10.0 + baseUv.y * 7.5 + t * 0.45);
        float swirl2 = 0.5 + 0.5 * cos(baseUv.x * 6.0 - baseUv.y * 12.0 - t * 0.32);
        nebula = bgBase * (0.55 + 0.58 * swirl) + rpc_hue_shift(uBaseColor, 0.82) * swirl2 * 0.32 * uBaseBrightness;
    } else if (uScheme == 1) {
        float ribbon = pow(0.5 + 0.5 * sin(baseUv.x * 9.0 + sin(baseUv.y * 6.5 + t * 0.55) * 2.0), 2.1);
        vec3 auroraAlt = rpc_hue_shift(uBaseColor, 1.35);
        nebula = mix(bgBase * 0.40, mix(uBaseColor, auroraAlt, ribbon) * max(uBaseBrightness, 0.25), 0.72 + 0.28 * ribbon);
    } else if (uScheme == 2) {
        float crack = smoothstep(0.65, 1.0, 0.5 + 0.5 * sin(baseUv.x * 20.0 + baseUv.y * 14.0 + t * 0.55));
        nebula = bgBase * 0.20 + uBaseColor * crack * 0.62 * uBaseBrightness;
    } else if (uScheme == 4) {
        float angle = atan(baseUv.y, baseUv.x);
        float dist = length(baseUv);
        float spiral = pow(0.5 + 0.5 * sin(angle * 3.0 - dist * 14.0 + t * 0.75), 1.8);
        vec3 armCol = rpc_hue_shift(uBaseColor, 0.75 + spiral * 0.65);
        nebula = mix(bgBase * 0.32, armCol * max(uBaseBrightness, 0.30), spiral * 0.88);
    } else if (uScheme == 5) {
        vec2 facet = abs(fract(baseUv * 7.5 + vec2(t * 0.04, -t * 0.03)) - 0.5);
        float shard = smoothstep(0.0, 0.42, facet.x + facet.y);
        float prism = 0.5 + 0.5 * sin((facet.x - facet.y) * 16.0 + t * 0.9);
        nebula = mix(rpc_hue_shift(uBaseColor, 1.15), rpc_hue_shift(uBaseColor, -0.75), prism) * (0.45 + 0.65 * shard) * max(uBaseBrightness, 0.25);
    } else if (uScheme == 6) {
        float px = rpc_hash21(floor(sampleUv * 24.0) + floor(t * 3.0) * 0.37);
        float stepVal = floor(px * 4.0) / 3.0;
        nebula = bgBase * (0.55 + 0.65 * stepVal) + rpc_hue_shift(uBaseColor, 0.45) * step(0.84, px) * 0.35;
    } else if (uScheme == 7) {
        float arcA = smoothstep(0.84, 1.0, 0.5 + 0.5 * sin(baseUv.y * 26.0 + sin(baseUv.x * 14.0 + t * 2.4) * 3.2 - t * 3.0));
        float arcB = smoothstep(0.86, 1.0, 0.5 + 0.5 * cos(baseUv.x * 20.0 - sin(baseUv.y * 13.0 - t * 2.0) * 2.8 + t * 2.2));
        nebula = bgBase * 0.38 + (uBaseColor + uStarColor * 0.72) * (arcA + arcB * 0.85) * 0.68;
    } else {
        float core = 0.72 + 0.28 * cos(baseUv.y * 16.0 - t * 1.5);
        nebula = bgBase * (0.95 + 0.35 * core) + uStarColor * 0.18 * core;
    }

    // Inner shells get crisper stars & slightly brighter cosmic energy; outer shell is soft glassy veil
    float shellFocus = mix(0.65, 1.28, vShellId / 3.0);
    float dayFactor = (uDay > 0.5) ? ((uBrightenDay == 1) ? 1.55 : 0.70) : 1.0;
    vec3 starTintCol = mix(uBaseColor, uStarColor, 0.62);
    vec3 starCol = (uStarColor * starCore + starTintCol * starTint * 0.65) * dayFactor * shellFocus * (0.78 + 0.22 * uIntensity * 0.3);

    float flashBoost = 1.0 + uFlash * 0.42;
    float edgeBoost = (1.0 - vShellId / 3.0) * uEdgeGlow * 0.28;
    vec3 rgb = (nebula + starCol + uBaseColor * edgeBoost) * uBrightness * flashBoost;
    rgb = clamp(rgb, 0.0, 1.0);

    float alpha = 1.0;
    if (uTranslucent == 1) {
        float bgAlpha = uBaseOpacity * (uScheme == 2 ? 0.42 : 0.56);
        float rawAlpha = clamp(bgAlpha + starCore * 0.92 * shellFocus + edgeBoost * 0.4, 0.0, 1.0);
        alpha = clamp(rawAlpha * vShellAlpha * (uIntensity * 0.35) * (1.0 + uFlash * 0.22), 0.0, 0.96);
    } else {
        alpha = 1.0;
    }

    gl_FragColor = vec4(rgb, alpha);
}
`;

const SPARK_VSH = `
attribute vec3 aPos;
attribute float aSize;
attribute float aPhase;

uniform mat4 uProj;
uniform mat4 uView;
uniform float uTime;
uniform float uDpr;

varying float vAlpha;

void main() {
    float cycle = fract(uTime * 0.26 + aPhase);
    vec3 pos = aPos + vec3(
        sin(uTime * 1.4 + aPhase * 6.283) * 0.14,
        cycle * 1.45,
        cos(uTime * 1.2 + aPhase * 6.283) * 0.14
    );
    vec4 vp = uView * vec4(pos, 1.0);
    gl_Position = uProj * vp;
    float fade = sin(cycle * 3.1415926);
    vAlpha = fade * (0.55 + 0.45 * sin(uTime * 4.5 + aPhase * 19.0));
    gl_PointSize = clamp((aSize * 28.0 * uDpr) / max(-vp.z, 1.0), 2.0, 10.0);
}
`;

const SPARK_FSH = `
precision mediump float;
varying float vAlpha;
uniform vec3 uStarColor;
uniform vec3 uBaseColor;
uniform float uFlash;

void main() {
    vec2 d = gl_PointCoord - 0.5;
    float crossMask = max(
        step(abs(d.x), 0.14) * step(abs(d.y), 0.46),
        step(abs(d.y), 0.14) * step(abs(d.x), 0.46)
    );
    float sqMask = step(max(abs(d.x), abs(d.y)), 0.34);
    float mask = max(crossMask * 0.9, sqMask);
    if (mask < 0.05) discard;
    vec3 col = mix(uBaseColor, uStarColor, 0.72);
    gl_FragColor = vec4(col, vAlpha * (0.72 + uFlash * 0.28) * mask);
}
`;

/* -------------------------------------------------------------------------- */
/*  WebGL Helpers & Minecraft 16x16 Texture Builders                          */
/* -------------------------------------------------------------------------- */

function compileShader(gl: WebGLRenderingContext, type: number, src: string): WebGLShader {
  const sh = gl.createShader(type);
  if (!sh) throw new Error("WebGL shader creation failed");
  gl.shaderSource(sh, src);
  gl.compileShader(sh);
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
    const info = gl.getShaderInfoLog(sh) || "Unknown shader error";
    gl.deleteShader(sh);
    throw new Error(info);
  }
  return sh;
}

function createProgram(gl: WebGLRenderingContext, vshSrc: string, fshSrc: string): WebGLProgram {
  const vsh = compileShader(gl, gl.VERTEX_SHADER, vshSrc);
  const fsh = compileShader(gl, gl.FRAGMENT_SHADER, fshSrc);
  const prog = gl.createProgram();
  if (!prog) throw new Error("WebGL program creation failed");
  gl.attachShader(prog, vsh);
  gl.attachShader(prog, fsh);
  gl.linkProgram(prog);
  gl.deleteShader(vsh);
  gl.deleteShader(fsh);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    const info = gl.getProgramInfoLog(prog) || "Unknown link error";
    gl.deleteProgram(prog);
    throw new Error(info);
  }
  return prog;
}

function makeCanvas(w: number, h: number, draw: (ctx: CanvasRenderingContext2D) => void): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  const ctx = c.getContext("2d");
  if (ctx) draw(ctx);
  return c;
}

function buildProceduralDirt(): HTMLCanvasElement {
  const rand = mulberry32(4049);
  return makeCanvas(16, 16, (ctx) => {
    const browns = ["#866043", "#79553a", "#966c4a", "#6c4b32", "#8f6544", "#5c3e28"];
    for (let y = 0; y < 16; y++) {
      for (let x = 0; x < 16; x++) {
        const r = rand();
        if (r < 0.06) ctx.fillStyle = "#918c85";
        else if (r < 0.11) ctx.fillStyle = "#523723";
        else ctx.fillStyle = browns[Math.floor(rand() * browns.length)];
        ctx.fillRect(x, y, 1, 1);
      }
    }
  });
}

function buildGrassTop(): HTMLCanvasElement {
  const rand = mulberry32(8812);
  return makeCanvas(16, 16, (ctx) => {
    const greens = ["#599335", "#65a13d", "#72b046", "#4f862e", "#5d9938", "#7db84e"];
    for (let y = 0; y < 16; y++) {
      for (let x = 0; x < 16; x++) {
        const v = (rand() + ((x * 7 + y * 13) % 5) * 0.05) % 1;
        ctx.fillStyle = greens[Math.floor(v * greens.length)];
        ctx.fillRect(x, y, 1, 1);
      }
    }
  });
}

function buildGrassSide(dirtSource: CanvasImageSource): HTMLCanvasElement {
  const rand = mulberry32(3197);
  // Classic Minecraft irregular jagged grass lip heights across 16 columns
  const overhang = [3, 4, 2, 3, 5, 3, 2, 4, 4, 2, 3, 5, 4, 2, 3, 4];
  const greens = ["#5b9536", "#6aa540", "#76b348", "#4d822d", "#639e3b"];
  return makeCanvas(16, 16, (ctx) => {
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(dirtSource, 0, 0, 16, 16);
    for (let x = 0; x < 16; x++) {
      const h = overhang[x];
      for (let y = 0; y < h; y++) {
        const shadeIdx = y === h - 1 ? 3 : Math.floor(rand() * greens.length);
        ctx.fillStyle = greens[shadeIdx];
        ctx.fillRect(x, y, 1, 1);
      }
      // Subtle shadow pixel directly beneath grass overhang
      ctx.fillStyle = "rgba(38, 25, 14, 0.34)";
      ctx.fillRect(x, h, 1, 1);
    }
  });
}

function buildStone(): HTMLCanvasElement {
  const rand = mulberry32(6617);
  return makeCanvas(16, 16, (ctx) => {
    const grays = ["#7a7a7d", "#848488", "#6f6f73", "#8e8e92", "#67676b", "#78787c"];
    for (let y = 0; y < 16; y++) {
      let rowTone = Math.floor(rand() * grays.length);
      for (let x = 0; x < 16; x++) {
        if (rand() < 0.45) rowTone = Math.floor(rand() * grays.length);
        ctx.fillStyle = grays[rowTone];
        ctx.fillRect(x, y, 1, 1);
      }
    }
  });
}

function uploadPixelTexture(gl: WebGLRenderingContext, source: TexImageSource): WebGLTexture {
  const tex = gl.createTexture()!;
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.REPEAT);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
  return tex;
}

/* -------------------------------------------------------------------------- */
/*  Geometry Builders: Chunk Island + 4-Shell Vanilla LightningBoltRenderer   */
/* -------------------------------------------------------------------------- */

function pushQuad(
  out: number[],
  p0: [number, number, number],
  p1: [number, number, number],
  p2: [number, number, number],
  p3: [number, number, number],
  n: [number, number, number],
  uSpan: number,
  vSpan: number,
) {
  // Counter-clockwise winding viewed from outside along normal n
  // p0=top-left, p1=bottom-left, p2=bottom-right, p3=top-right
  const pushV = (p: [number, number, number], u: number, v: number) => {
    out.push(p[0], p[1], p[2], n[0], n[1], n[2], u, v);
  };
  pushV(p0, 0, 0);
  pushV(p1, 0, vSpan);
  pushV(p2, uSpan, vSpan);
  pushV(p0, 0, 0);
  pushV(p2, uSpan, vSpan);
  pushV(p3, uSpan, 0);
}

function buildIslandMeshes() {
  const W = 7;
  const H = W * 0.5;

  // Grass top face at y = 0
  const grassTop: number[] = [];
  pushQuad(
    grassTop,
    [-H, 0, -H],
    [-H, 0, H],
    [H, 0, H],
    [H, 0, -H],
    [0, 1, 0],
    W,
    W,
  );

  // Helper for the 4 side walls of a horizontal slab [yTop .. yBot]
  const buildSlabSides = (yTop: number, yBot: number, vSpan: number): number[] => {
    const verts: number[] = [];
    // +Z (Front)
    pushQuad(verts, [-H, yTop, H], [-H, yBot, H], [H, yBot, H], [H, yTop, H], [0, 0, 1], W, vSpan);
    // -Z (Back)
    pushQuad(verts, [H, yTop, -H], [H, yBot, -H], [-H, yBot, -H], [-H, yTop, -H], [0, 0, -1], W, vSpan);
    // +X (Right)
    pushQuad(verts, [H, yTop, H], [H, yBot, H], [H, yBot, -H], [H, yTop, -H], [1, 0, 0], W, vSpan);
    // -X (Left)
    pushQuad(verts, [-H, yTop, -H], [-H, yBot, -H], [-H, yBot, H], [-H, yTop, H], [-1, 0, 0], W, vSpan);
    return verts;
  };

  const grassSide = buildSlabSides(0, -1, 1);
  const dirt = buildSlabSides(-1, -3, 2);
  const stone = buildSlabSides(-3, -4, 1);
  // Bottom cap of stone slab
  pushQuad(
    stone,
    [-H, -4, H],
    [-H, -4, -H],
    [H, -4, -H],
    [H, -4, H],
    [0, -1, 0],
    W,
    W,
  );

  return {
    grassTop: new Float32Array(grassTop),
    grassSide: new Float32Array(grassSide),
    dirt: new Float32Array(dirt),
    stone: new Float32Array(stone),
  };
}

interface ShellGeometry {
  shellId: number;
  verts: Float32Array;
  vertexCount: number;
}

function pushPrismSegment(
  out: number[],
  x0: number,
  y0: number,
  z0: number,
  r0: number,
  x1: number,
  y1: number,
  z1: number,
  r1: number,
  shellAlpha: number,
  shellId: number,
) {
  // 4 corners at bottom (y0) and top (y1), CCW looking from outside
  const b0: [number, number, number] = [x0 - r0, y0, z0 + r0]; // front-left
  const b1: [number, number, number] = [x0 + r0, y0, z0 + r0]; // front-right
  const b2: [number, number, number] = [x0 + r0, y0, z0 - r0]; // back-right
  const b3: [number, number, number] = [x0 - r0, y0, z0 - r0]; // back-left

  const t0: [number, number, number] = [x1 - r1, y1, z1 + r1];
  const t1: [number, number, number] = [x1 + r1, y1, z1 + r1];
  const t2: [number, number, number] = [x1 + r1, y1, z1 - r1];
  const t3: [number, number, number] = [x1 - r1, y1, z1 - r1];

  const emitQuad = (
    p0: [number, number, number],
    p1: [number, number, number],
    p2: [number, number, number],
    p3: [number, number, number],
  ) => {
    const pv = (p: [number, number, number]) => out.push(p[0], p[1], p[2], shellAlpha, shellId);
    pv(p0);
    pv(p1);
    pv(p2);
    pv(p0);
    pv(p2);
    pv(p3);
  };

  // Front (+Z), Right (+X), Back (-Z), Left (-X)
  emitQuad(t0, b0, b1, t1);
  emitQuad(t1, b1, b2, t2);
  emitQuad(t2, b2, b3, t3);
  emitQuad(t3, b3, b0, t0);
}

/**
 * Generates vanilla Minecraft LightningBoltRenderer 4-shell concentric square prism columns
 * with authentic vertical segment offsets and forked side branches.
 */
function buildMinecraftBoltShells(seed: number): ShellGeometry[] {
  const rand = mulberry32(seed);
  const segYs = [0.0, 1.35, 2.75, 4.2, 5.75, 7.45, 9.3, 11.4, 14.2];
  const spine: Array<[number, number, number]> = [[0, 0, 0]];
  let cx = 0;
  let cz = 0;
  for (let i = 1; i < segYs.length; i++) {
    const spread = i === 1 ? 0.14 : 0.42;
    cx = Math.max(-1.15, Math.min(1.15, cx + (rand() - 0.5) * 2 * spread));
    cz = Math.max(-1.15, Math.min(1.15, cz + (rand() - 0.5) * 2 * spread));
    spine.push([cx, segYs[i], cz]);
  }

  // Optional 1-2 forked branches matching Minecraft LightningBoltRenderer
  const branches: Array<Array<[number, number, number]>> = [];
  const branchCount = rand() > 0.35 ? 2 : 1;
  for (let b = 0; b < branchCount; b++) {
    const startIdx = b === 0 ? 3 + Math.floor(rand() * 2) : 5 + Math.floor(rand() * 2);
    const origin = spine[Math.min(startIdx, spine.length - 2)];
    const dirX = (rand() > 0.5 ? 1 : -1) * (0.45 + rand() * 0.45);
    const dirZ = (rand() - 0.5) * 0.7;
    const pts: Array<[number, number, number]> = [origin];
    let bx = origin[0];
    let by = origin[1];
    let bz = origin[2];
    const bSteps = 2 + Math.floor(rand() * 2);
    for (let s = 0; s < bSteps; s++) {
      bx += dirX + (rand() - 0.5) * 0.35;
      by -= 0.95 + rand() * 0.45;
      bz += dirZ + (rand() - 0.5) * 0.35;
      if (by < 0.25) break;
      pts.push([bx, by, bz]);
    }
    if (pts.length >= 2) branches.push(pts);
  }

  // 4 concentric shells: outer wide crystal veil -> dense bright inner core
  const shellDefs = [
    { shellId: 0, baseRadius: 0.64, shellAlpha: 0.24 },
    { shellId: 1, baseRadius: 0.45, shellAlpha: 0.38 },
    { shellId: 2, baseRadius: 0.29, shellAlpha: 0.56 },
    { shellId: 3, baseRadius: 0.15, shellAlpha: 0.84 },
  ];

  return shellDefs.map(({ shellId, baseRadius, shellAlpha }) => {
    const verts: number[] = [];
    for (let i = 0; i < spine.length - 1; i++) {
      const p0 = spine[i];
      const p1 = spine[i + 1];
      const taper0 = 1.0 + (i / spine.length) * 0.16;
      const taper1 = 1.0 + ((i + 1) / spine.length) * 0.16;
      pushPrismSegment(
        verts,
        p0[0], p0[1], p0[2], baseRadius * taper0,
        p1[0], p1[1], p1[2], baseRadius * taper1,
        shellAlpha,
        shellId,
      );
    }
    for (const branch of branches) {
      for (let i = 0; i < branch.length - 1; i++) {
        const p0 = branch[i];
        const p1 = branch[i + 1];
        const r0 = baseRadius * (0.48 - i * 0.1);
        const r1 = baseRadius * Math.max(0.14, 0.38 - i * 0.1);
        pushPrismSegment(
          verts,
          p0[0], p0[1], p0[2], r0,
          p1[0], p1[1], p1[2], r1,
          shellAlpha * 0.82,
          shellId,
        );
      }
    }
    const arr = new Float32Array(verts);
    return { shellId, verts: arr, vertexCount: arr.length / 5 };
  });
}

function buildSparkParticles(): Float32Array {
  const rand = mulberry32(99173);
  const count = 28;
  const out = new Float32Array(count * 5);
  for (let i = 0; i < count; i++) {
    const ang = rand() * Math.PI * 2;
    const rad = 0.55 + rand() * 0.95;
    out[i * 5 + 0] = Math.cos(ang) * rad;
    out[i * 5 + 1] = 0.08 + rand() * 0.55;
    out[i * 5 + 2] = Math.sin(ang) * rad;
    out[i * 5 + 3] = 0.8 + rand() * 1.6;
    out[i * 5 + 4] = rand();
  }
  return out;
}

/* -------------------------------------------------------------------------- */
/*  WebGL Renderer Controller                                                 */
/* -------------------------------------------------------------------------- */

export class LightningWebGLRenderer {
  private gl: WebGLRenderingContext;
  private skyProg: WebGLProgram;
  private blockProg: WebGLProgram;
  private boltProg: WebGLProgram;
  private sparkProg: WebGLProgram;

  private skyBuf: WebGLBuffer;
  private grassTopBuf: WebGLBuffer;
  private grassTopCount: number;
  private grassSideBuf: WebGLBuffer;
  private grassSideCount: number;
  private dirtBuf: WebGLBuffer;
  private dirtCount: number;
  private stoneBuf: WebGLBuffer;
  private stoneCount: number;
  private sparkBuf: WebGLBuffer;
  private sparkCount: number;

  private boltBuffers: Array<{ buf: WebGLBuffer; count: number; shellId: number }> = [];

  private grassTopTex: WebGLTexture;
  private grassSideTex: WebGLTexture;
  private dirtTex: WebGLTexture;
  private stoneTex: WebGLTexture;

  private disposed = false;

  constructor(canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl", {
      alpha: false,
      antialias: true,
      depth: true,
      powerPreference: "high-performance",
      preserveDrawingBuffer: false,
    });
    if (!gl) throw new Error("WebGL unavailable");
    this.gl = gl;

    this.skyProg = createProgram(gl, SKY_VSH, SKY_FSH);
    this.blockProg = createProgram(gl, BLOCK_VSH, BLOCK_FSH);
    this.boltProg = createProgram(gl, LIGHTNING_VSH, LIGHTNING_FSH);
    this.sparkProg = createProgram(gl, SPARK_VSH, SPARK_FSH);

    // Fullscreen sky quad
    this.skyBuf = gl.createBuffer()!;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.skyBuf);
    gl.bufferData(
      gl.ARRAY_BUFFER,
      new Float32Array([-1, -1, 1, -1, -1, 1, -1, 1, 1, -1, 1, 1]),
      gl.STATIC_DRAW,
    );

    // Island chunk geometry
    const meshes = buildIslandMeshes();
    const makeBuf = (data: Float32Array) => {
      const b = gl.createBuffer()!;
      gl.bindBuffer(gl.ARRAY_BUFFER, b);
      gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
      return b;
    };
    this.grassTopBuf = makeBuf(meshes.grassTop);
    this.grassTopCount = meshes.grassTop.length / 8;
    this.grassSideBuf = makeBuf(meshes.grassSide);
    this.grassSideCount = meshes.grassSide.length / 8;
    this.dirtBuf = makeBuf(meshes.dirt);
    this.dirtCount = meshes.dirt.length / 8;
    this.stoneBuf = makeBuf(meshes.stone);
    this.stoneCount = meshes.stone.length / 8;

    // Spark particles
    const sparks = buildSparkParticles();
    this.sparkBuf = makeBuf(sparks);
    this.sparkCount = sparks.length / 5;

    // Initial synchronous 16x16 Minecraft textures
    const procDirt = buildProceduralDirt();
    this.grassTopTex = uploadPixelTexture(gl, buildGrassTop());
    this.grassSideTex = uploadPixelTexture(gl, buildGrassSide(procDirt));
    this.dirtTex = uploadPixelTexture(gl, procDirt);
    this.stoneTex = uploadPixelTexture(gl, buildStone());

    // Upgrade dirt & grass_block_side using real vanilla Minecraft dirt.png from mcAssets
    if (typeof Image !== "undefined" && BLOCK_TEXTURES.dirt) {
      const img = new Image();
      img.onload = () => {
        if (this.disposed) return;
        const g = this.gl;
        g.bindTexture(g.TEXTURE_2D, this.dirtTex);
        g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, g.RGBA, g.UNSIGNED_BYTE, img);
        const realGrassSide = buildGrassSide(img);
        g.bindTexture(g.TEXTURE_2D, this.grassSideTex);
        g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, g.RGBA, g.UNSIGNED_BYTE, realGrassSide);
      };
      img.src = BLOCK_TEXTURES.dirt;
    }

    this.rebuildBolt(20261231);
  }

  rebuildBolt(seed: number) {
    const gl = this.gl;
    for (const item of this.boltBuffers) gl.deleteBuffer(item.buf);
    const shells = buildMinecraftBoltShells(seed);
    this.boltBuffers = shells.map((s) => {
      const buf = gl.createBuffer()!;
      gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      gl.bufferData(gl.ARRAY_BUFFER, s.verts, gl.STATIC_DRAW);
      return { buf, count: s.vertexCount, shellId: s.shellId };
    });
  }

  render(params: {
    width: number;
    height: number;
    dpr: number;
    time: number;
    yaw: number;
    pitch: number;
    distance: number;
    targetY: number;
    fov: number;
    dayMode: boolean;
    flash: number;
    options: LightningCustomOptions;
  }) {
    const gl = this.gl;
    const { width, height, dpr, time, yaw, pitch, distance, targetY, fov, dayMode, flash, options } = params;
    gl.viewport(0, 0, width, height);

    const aspect = width / Math.max(1, height);
    const fovRad = (fov * Math.PI) / 180;
    const proj = mat4Perspective(fovRad, aspect, 0.1, 100.0);

    const cosP = Math.cos(pitch);
    const eye: [number, number, number] = [
      Math.sin(yaw) * cosP * distance,
      targetY - Math.sin(pitch) * distance,
      Math.cos(yaw) * cosP * distance,
    ];
    const target: [number, number, number] = [0, targetY, 0];
    const { view, right, up, fwd } = mat4LookAt(eye, target);

    const baseRgb = parseRgbNorm(options.base_color_hex, [0.12, 0.49, 0.57]);
    const starRgb = parseRgbNorm(options.star_color_hex, [0.93, 1.0, 1.0]);
    const dayVal = dayMode ? 1.0 : 0.0;

    // 1. Sky dome
    gl.disable(gl.DEPTH_TEST);
    gl.depthMask(false);
    gl.disable(gl.BLEND);
    gl.disable(gl.CULL_FACE);

    gl.useProgram(this.skyProg);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.skyBuf);
    const skyPosLoc = gl.getAttribLocation(this.skyProg, "aPos");
    gl.enableVertexAttribArray(skyPosLoc);
    gl.vertexAttribPointer(skyPosLoc, 2, gl.FLOAT, false, 0, 0);
    gl.uniform3f(gl.getUniformLocation(this.skyProg, "uCamRight"), right[0], right[1], right[2]);
    gl.uniform3f(gl.getUniformLocation(this.skyProg, "uCamUp"), up[0], up[1], up[2]);
    gl.uniform3f(gl.getUniformLocation(this.skyProg, "uCamFwd"), fwd[0], fwd[1], fwd[2]);
    gl.uniform1f(gl.getUniformLocation(this.skyProg, "uTanHalfFov"), Math.tan(fovRad * 0.5));
    gl.uniform1f(gl.getUniformLocation(this.skyProg, "uAspect"), aspect);
    gl.uniform1f(gl.getUniformLocation(this.skyProg, "uTime"), time);
    gl.uniform1f(gl.getUniformLocation(this.skyProg, "uDay"), dayVal);
    gl.uniform1f(gl.getUniformLocation(this.skyProg, "uFlash"), flash);
    gl.uniform3f(gl.getUniformLocation(this.skyProg, "uBoltColor"), baseRgb[0], baseRgb[1], baseRgb[2]);
    gl.drawArrays(gl.TRIANGLES, 0, 6);
    gl.disableVertexAttribArray(skyPosLoc);

    // 2. Solid 3D Minecraft grass/dirt/stone floating chunk
    gl.enable(gl.DEPTH_TEST);
    gl.depthMask(true);
    gl.clear(gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.CULL_FACE);
    gl.cullFace(gl.BACK);

    gl.useProgram(this.blockProg);
    gl.uniformMatrix4fv(gl.getUniformLocation(this.blockProg, "uProj"), false, proj);
    gl.uniformMatrix4fv(gl.getUniformLocation(this.blockProg, "uView"), false, view);
    gl.uniform1f(gl.getUniformLocation(this.blockProg, "uDay"), dayVal);
    gl.uniform1f(gl.getUniformLocation(this.blockProg, "uFlash"), flash);
    gl.uniform3f(gl.getUniformLocation(this.blockProg, "uBoltColor"), baseRgb[0], baseRgb[1], baseRgb[2]);
    gl.uniform1i(gl.getUniformLocation(this.blockProg, "uTex"), 0);

    const bPos = gl.getAttribLocation(this.blockProg, "aPos");
    const bNorm = gl.getAttribLocation(this.blockProg, "aNormal");
    const bUv = gl.getAttribLocation(this.blockProg, "aUv");
    gl.enableVertexAttribArray(bPos);
    gl.enableVertexAttribArray(bNorm);
    gl.enableVertexAttribArray(bUv);

    const drawBlockPart = (buf: WebGLBuffer, count: number, tex: WebGLTexture) => {
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      gl.vertexAttribPointer(bPos, 3, gl.FLOAT, false, 32, 0);
      gl.vertexAttribPointer(bNorm, 3, gl.FLOAT, false, 32, 12);
      gl.vertexAttribPointer(bUv, 2, gl.FLOAT, false, 32, 24);
      gl.drawArrays(gl.TRIANGLES, 0, count);
    };
    drawBlockPart(this.grassTopBuf, this.grassTopCount, this.grassTopTex);
    drawBlockPart(this.grassSideBuf, this.grassSideCount, this.grassSideTex);
    drawBlockPart(this.dirtBuf, this.dirtCount, this.dirtTex);
    drawBlockPart(this.stoneBuf, this.stoneCount, this.stoneTex);

    gl.disableVertexAttribArray(bPos);
    gl.disableVertexAttribArray(bNorm);
    gl.disableVertexAttribArray(bUv);

    // 3. 4-Shell Nested 3D Cosmic Lightning Bolt (exact back-to-front concentric shell sorting!)
    gl.useProgram(this.boltProg);
    gl.uniformMatrix4fv(gl.getUniformLocation(this.boltProg, "uProj"), false, proj);
    gl.uniformMatrix4fv(gl.getUniformLocation(this.boltProg, "uView"), false, view);
    gl.uniform1i(gl.getUniformLocation(this.boltProg, "uScheme"), schemeToInt(options.scheme));
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uTime"), time * options.time_scale);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uBrightness"), options.brightness);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uBaseBrightness"), options.base_brightness);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uStarSparsity"), options.star_sparsity);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uStarScale"), options.star_scale);
    gl.uniform3f(gl.getUniformLocation(this.boltProg, "uBaseColor"), baseRgb[0], baseRgb[1], baseRgb[2]);
    gl.uniform3f(gl.getUniformLocation(this.boltProg, "uStarColor"), starRgb[0], starRgb[1], starRgb[2]);
    gl.uniform1i(gl.getUniformLocation(this.boltProg, "uBrightenDay"), options.brighten_day_stars ? 1 : 0);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uDay"), dayVal);
    gl.uniform1i(gl.getUniformLocation(this.boltProg, "uBreathingEnabled"), options.breathing_enabled ? 1 : 0);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uBreathingSpeed"), options.breathing_speed);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uBreathingAmp"), options.breathing_amplitude);
    gl.uniform1i(gl.getUniformLocation(this.boltProg, "uTranslucent"), options.translucent ? 1 : 0);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uBaseOpacity"), options.base_opacity);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uIntensity"), options.overall_intensity);
    gl.uniform1i(gl.getUniformLocation(this.boltProg, "uParallaxEnabled"), options.parallax_enabled ? 1 : 0);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uParallaxStrength"), options.parallax_strength);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uPitchDamping"), options.pitch_damping);
    gl.uniform1i(gl.getUniformLocation(this.boltProg, "uLayers"), options.layers);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uEdgeGlow"), options.edge_glow);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uTwinkle"), options.twinkle_strength);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uFlash"), flash);
    gl.uniform2f(gl.getUniformLocation(this.boltProg, "uResolution"), width, height);
    gl.uniform3f(gl.getUniformLocation(this.boltProg, "uCamPos"), eye[0], eye[1], eye[2]);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uCamYaw"), yaw);
    gl.uniform1f(gl.getUniformLocation(this.boltProg, "uCamPitch"), pitch);

    const lPos = gl.getAttribLocation(this.boltProg, "aPos");
    const lAlpha = gl.getAttribLocation(this.boltProg, "aShellAlpha");
    const lId = gl.getAttribLocation(this.boltProg, "aShellId");
    gl.enableVertexAttribArray(lPos);
    gl.enableVertexAttribArray(lAlpha);
    gl.enableVertexAttribArray(lId);

    const drawShell = (item: { buf: WebGLBuffer; count: number }) => {
      gl.bindBuffer(gl.ARRAY_BUFFER, item.buf);
      gl.vertexAttribPointer(lPos, 3, gl.FLOAT, false, 20, 0);
      gl.vertexAttribPointer(lAlpha, 1, gl.FLOAT, false, 20, 12);
      gl.vertexAttribPointer(lId, 1, gl.FLOAT, false, 20, 16);
      gl.drawArrays(gl.TRIANGLES, 0, item.count);
    };

    if (options.translucent) {
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.depthMask(false);
      gl.enable(gl.CULL_FACE);

      // Pass A: Back walls from outermost shell (0) inward to core (3)
      gl.cullFace(gl.FRONT);
      for (let i = 0; i < this.boltBuffers.length; i++) {
        drawShell(this.boltBuffers[i]);
      }
      // Pass B: Front walls from core (3) outward to outermost shell (0)
      gl.cullFace(gl.BACK);
      for (let i = this.boltBuffers.length - 1; i >= 0; i--) {
        drawShell(this.boltBuffers[i]);
      }
    } else {
      // Solid opaque cosmic pillar mode (renders middle shell opaque)
      gl.disable(gl.BLEND);
      gl.depthMask(true);
      gl.enable(gl.CULL_FACE);
      gl.cullFace(gl.BACK);
      if (this.boltBuffers[1]) drawShell(this.boltBuffers[1]);
    }

    gl.disableVertexAttribArray(lPos);
    gl.disableVertexAttribArray(lAlpha);
    gl.disableVertexAttribArray(lId);

    // 4. Floating 3D cosmic sparks around the lightning impact base
    if (options.scheme !== "PureBeam") {
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE);
      gl.depthMask(false);
      gl.disable(gl.CULL_FACE);

      gl.useProgram(this.sparkProg);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.sparkBuf);
      const sPos = gl.getAttribLocation(this.sparkProg, "aPos");
      const sSize = gl.getAttribLocation(this.sparkProg, "aSize");
      const sPhase = gl.getAttribLocation(this.sparkProg, "aPhase");
      gl.enableVertexAttribArray(sPos);
      gl.enableVertexAttribArray(sSize);
      gl.enableVertexAttribArray(sPhase);
      gl.vertexAttribPointer(sPos, 3, gl.FLOAT, false, 20, 0);
      gl.vertexAttribPointer(sSize, 1, gl.FLOAT, false, 20, 12);
      gl.vertexAttribPointer(sPhase, 1, gl.FLOAT, false, 20, 16);
      gl.uniformMatrix4fv(gl.getUniformLocation(this.sparkProg, "uProj"), false, proj);
      gl.uniformMatrix4fv(gl.getUniformLocation(this.sparkProg, "uView"), false, view);
      gl.uniform1f(gl.getUniformLocation(this.sparkProg, "uTime"), time * options.time_scale);
      gl.uniform1f(gl.getUniformLocation(this.sparkProg, "uDpr"), dpr);
      gl.uniform3f(gl.getUniformLocation(this.sparkProg, "uStarColor"), starRgb[0], starRgb[1], starRgb[2]);
      gl.uniform3f(gl.getUniformLocation(this.sparkProg, "uBaseColor"), baseRgb[0], baseRgb[1], baseRgb[2]);
      gl.uniform1f(gl.getUniformLocation(this.sparkProg, "uFlash"), flash);
      gl.drawArrays(gl.POINTS, 0, this.sparkCount);
      gl.disableVertexAttribArray(sPos);
      gl.disableVertexAttribArray(sSize);
      gl.disableVertexAttribArray(sPhase);
    }

    gl.depthMask(true);
    gl.disable(gl.BLEND);
  }

  dispose() {
    if (this.disposed) return;
    this.disposed = true;
    const gl = this.gl;
    gl.deleteProgram(this.skyProg);
    gl.deleteProgram(this.blockProg);
    gl.deleteProgram(this.boltProg);
    gl.deleteProgram(this.sparkProg);
    gl.deleteBuffer(this.skyBuf);
    gl.deleteBuffer(this.grassTopBuf);
    gl.deleteBuffer(this.grassSideBuf);
    gl.deleteBuffer(this.dirtBuf);
    gl.deleteBuffer(this.stoneBuf);
    gl.deleteBuffer(this.sparkBuf);
    for (const b of this.boltBuffers) gl.deleteBuffer(b.buf);
    gl.deleteTexture(this.grassTopTex);
    gl.deleteTexture(this.grassSideTex);
    gl.deleteTexture(this.dirtTex);
    gl.deleteTexture(this.stoneTex);
  }
}
