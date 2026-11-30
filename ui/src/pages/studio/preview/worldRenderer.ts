import { drawGlintedHeldItem, getOrRenderHeldItem, type HeldPose } from "./item3dRenderer";
import { BLOCK_TEXTURES, ITEM_TEXTURES } from "./mcAssets";
import {
  getDecodedTexture,
  hslToHex,
  hslToRgb,
  parseRgb,
  type DecodedTexture,
  type ResolvedItemVisual,
} from "./textureCache";
import type { PreviewTab, StudioPreviewState } from "./types";

const EYE_HEIGHT = 1.62;
const CAMERA_X = -0.72;
const CAMERA_YAW = 0.158;
const COS_Y = Math.cos(CAMERA_YAW);
const SIN_Y = Math.sin(CAMERA_YAW);
const CAMERA_PITCH = -0.135; // Slight downward look (~7.7°) framing sky, horizon, and arena floor
const COS_P = Math.cos(CAMERA_PITCH);
const SIN_P = Math.sin(CAMERA_PITCH);
const TAN_HALF_FOV = Math.tan((74 * Math.PI) / 360);

const HORIZON_R = 215;
const HORIZON_G = 235;
const HORIZON_B = 251;

function focalLength(height: number): number {
  return (height * 0.5) / TAN_HALF_FOV;
}

export function project3D(
  wx: number,
  wy: number,
  wz: number,
  width: number,
  height: number,
): [number, number, number] | null {
  const dx = wx - CAMERA_X;
  const dy = wy - EYE_HEIGHT;
  const dz = wz;
  const xc = dx * COS_Y - dz * SIN_Y;
  const zRot = dx * SIN_Y + dz * COS_Y;
  const yc = dy * COS_P - zRot * SIN_P;
  const zc = dy * SIN_P + zRot * COS_P;
  if (zc <= 0.08) return null;
  const f = focalLength(height);
  return [width * 0.5 + f * (xc / zc), height * 0.5 - f * (yc / zc), zc];
}

// Smooth value noise for skybox clouds
function hash2(ix: number, iz: number): number {
  let n = Math.imul(ix, 374761393) + Math.imul(iz, 668265263);
  n = (n ^ (n >>> 13)) >>> 0;
  n = Math.imul(n, 1274126177) >>> 0;
  return ((n ^ (n >>> 16)) >>> 0) / 4294967295;
}

function valueNoise(x: number, z: number): number {
  const ix = Math.floor(x);
  const iz = Math.floor(z);
  const fx = x - ix;
  const fz = z - iz;
  const ux = fx * fx * (3 - 2 * fx);
  const uz = fz * fz * (3 - 2 * fz);
  const a = hash2(ix, iz);
  const b = hash2(ix + 1, iz);
  const c = hash2(ix, iz + 1);
  const d = hash2(ix + 1, iz + 1);
  return a + (b - a) * ux + (c - a) * uz + (a - b - c + d) * ux * uz;
}

function fbmCloud(x: number, z: number): number {
  let sum = 0;
  let amp = 0.52;
  let freq = 1;
  for (let i = 0; i < 4; i++) {
    sum += valueNoise(x * freq, z * freq) * amp;
    freq *= 2.08;
    amp *= 0.48;
  }
  return sum;
}

function packAbgr(r: number, g: number, b: number, a = 255): number {
  return ((a & 255) << 24) | ((b & 255) << 16) | ((g & 255) << 8) | (r & 255);
}

function tileAvgRgb(tex: DecodedTexture | null, fallback: [number, number, number]): [number, number, number] {
  if (!tex) return fallback;
  let sr = 0;
  let sg = 0;
  let sb = 0;
  const count = tex.width * tex.height;
  for (let i = 0; i < count; i++) {
    sr += tex.pixels[i * 4];
    sg += tex.pixels[i * 4 + 1];
    sb += tex.pixels[i * 4 + 2];
  }
  return [sr / count, sg / count, sb / count];
}

const backdropCache = new Map<string, HTMLCanvasElement>();

function getOrBuildBackdrop(width: number, height: number): HTMLCanvasElement {
  const sandA = getDecodedTexture(BLOCK_TEXTURES.sandstoneTop);
  const sandB = getDecodedTexture(BLOCK_TEXTURES.cutSandstone);
  const readyTag = sandA && sandB ? "tex" : "raw";
  const key = `${width}x${height}|${readyTag}`;
  const hit = backdropCache.get(key);
  if (hit) return hit;

  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) return canvas;

  const img = ctx.createImageData(width, height);
  const buf = new Uint32Array(img.data.buffer);
  const f = focalLength(height);
  const halfW = width * 0.5;
  const halfH = height * 0.5;

  const avgA = tileAvgRgb(sandA, [223, 207, 152]);
  const avgB = tileAvgRgb(sandB, [211, 191, 132]);

  // Sun direction: slightly left-of-center above horizon matching reference screenshot
  const sunLen = Math.hypot(-0.14, 0.25, 0.96);
  const sunX = -0.14 / sunLen;
  const sunY = 0.25 / sunLen;
  const sunZ = 0.96 / sunLen;

  for (let sy = 0; sy < height; sy++) {
    const rayCamY = (halfH - sy) / f;
    const ry1 = rayCamY * COS_P + SIN_P;
    const rz1 = -rayCamY * SIN_P + COS_P;
    const rowOff = sy * width;

    if (ry1 >= -0.0005) {
      // Sky pixel
      for (let sx = 0; sx < width; sx++) {
        const rx1 = (sx - halfW) / f;
        const rayWorldX = rx1 * COS_Y + rz1 * SIN_Y;
        const rayWorldY = ry1;
        const rayWorldZ = -rx1 * SIN_Y + rz1 * COS_Y;
        const rLen = Math.hypot(rayWorldX, rayWorldY, rayWorldZ);
        const nx = rayWorldX / rLen;
        const ny = Math.max(0, rayWorldY / rLen);
        const nz = rayWorldZ / rLen;

        // Sky dome vertical blue gradient
        const elev = Math.min(1, ny * 1.45);
        const zenithBlend = Math.pow(elev, 0.62);
        let r = HORIZON_R + (46 - HORIZON_R) * zenithBlend;
        let g = HORIZON_G + (116 - HORIZON_G) * zenithBlend;
        let b = HORIZON_B + (206 - HORIZON_B) * zenithBlend;

        // Sun glow & atmospheric halo
        const sunDot = Math.max(0, nx * sunX + ny * sunY + nz * sunZ);
        const sunHalo = Math.pow(sunDot, 5) * 0.42 + Math.pow(sunDot, 36) * 0.65;
        r = r + (255 - r) * Math.min(1, sunHalo);
        g = g + (252 - g) * Math.min(1, sunHalo);
        b = b + (242 - b) * Math.min(1, sunHalo * 0.92);

        // Sweeping skybox clouds projected onto high sky plane
        const planeDenom = ny + 0.085;
        const cu = (nx / planeDenom) * 1.45 + 3.2;
        const cv = (nz / planeDenom) * 1.05 + 1.8;
        const n1 = fbmCloud(cu * 1.2 + cv * 0.28, cv * 0.95 - cu * 0.14);
        const n2 = fbmCloud(cu * 2.4 - 1.1, cv * 2.1 + 0.7);
        const rawDensity = n1 * 0.72 + n2 * 0.28;
        const cloudFade = Math.min(1, ny * 8.5);
        const cloudAlpha = Math.max(0, Math.min(0.92, (rawDensity - 0.44) * 3.1)) * cloudFade;

        if (cloudAlpha > 0.01) {
          const sunLift = Math.pow(sunDot, 2.5) * 0.35;
          const lit = Math.min(1, 0.74 + sunLift - Math.max(0, rawDensity - 0.58) * 0.38);
          const cr = 186 + (255 - 186) * lit;
          const cg = 204 + (254 - 204) * lit;
          const cb = 226 + (252 - 226) * lit;
          r = r + (cr - r) * cloudAlpha;
          g = g + (cg - g) * cloudAlpha;
          b = b + (cb - b) * cloudAlpha;
        }

        buf[rowOff + sx] = packAbgr(r, g, b);
      }
    } else {
      // Floor plane (y = 0)
      const t = -EYE_HEIGHT / ry1;
      const rx0 = -halfW / f;
      let wx = CAMERA_X + t * (rx0 * COS_Y + rz1 * SIN_Y);
      let wz = t * (-rx0 * SIN_Y + rz1 * COS_Y);
      const wxStep = (t / f) * COS_Y;
      const wzStep = -(t / f) * SIN_Y;

      for (let sx = 0; sx < width; sx++) {
        const dist = Math.hypot(wx - CAMERA_X, wz);
        const fogT = Math.max(0, Math.min(1, (dist - 14) / 30));
        const smoothFog = fogT * fogT * (3 - 2 * fogT);
        const texFade = Math.max(0, Math.min(1, (dist - 8) / 14));

        const bx = Math.floor(wx);
        const bz = Math.floor(wz);
        const isTileB = ((bx + bz) & 1) !== 0;
        const u = Math.floor((wx - bx) * 16) & 15;
        const v = Math.floor((wz - bz) * 16) & 15;
        const tex = isTileB ? sandB : sandA;
        const avg = isTileB ? avgB : avgA;

        let tr: number;
        let tg: number;
        let tb: number;
        if (tex) {
          const tx = Math.min(tex.width - 1, u);
          const ty = Math.min(tex.height - 1, v);
          const pidx = (ty * tex.width + tx) * 4;
          tr = tex.pixels[pidx];
          tg = tex.pixels[pidx + 1];
          tb = tex.pixels[pidx + 2];
          if (texFade > 0) {
            tr = tr + (avg[0] - tr) * texFade * 0.62;
            tg = tg + (avg[1] - tg) * texFade * 0.62;
            tb = tb + (avg[2] - tb) * texFade * 0.62;
          }
        } else {
          tr = avg[0];
          tg = avg[1];
          tb = avg[2];
        }

        if (u === 0 || v === 0) {
          const seam = (1 - texFade * 0.55) * 0.1;
          tr *= 1 - seam;
          tg *= 1 - seam;
          tb *= 1 - seam;
        }
        if (isTileB) {
          tr *= 0.94;
          tg *= 0.93;
          tb *= 0.91;
        }

        const fr = tr + (HORIZON_R - tr) * smoothFog;
        const fg = tg + (HORIZON_G - tg) * smoothFog;
        const fb = tb + (HORIZON_B - tb) * smoothFog;

        buf[rowOff + sx] = packAbgr(fr, fg, fb);
        wx += wxStep;
        wz += wzStep;
      }
    }
  }

  ctx.putImageData(img, 0, 0);

  // Distant dark arena perimeter walls along left & right edges (matching reference screenshot)
  const drawWallSpan = (x0: number, z0: number, x1: number, z1: number, topY: number, fill: string) => {
    const bl = project3D(x0, 0, z0, width, height);
    const tl = project3D(x0, topY, z0, width, height);
    const tr = project3D(x1, topY, z1, width, height);
    const br = project3D(x1, 0, z1, width, height);
    if (!bl || !tl || !tr || !br) return;
    ctx.beginPath();
    ctx.moveTo(bl[0], bl[1]);
    ctx.lineTo(tl[0], tl[1]);
    ctx.lineTo(tr[0], tr[1]);
    ctx.lineTo(br[0], br[1]);
    ctx.closePath();
    ctx.fillStyle = fill;
    ctx.fill();
  };

  // Left & right arena obsidian/slate rims along distant horizon
  drawWallSpan(-38, 37, -19.5, 37, 1.5, "rgba(68, 84, 108, 0.48)");
  drawWallSpan(24.5, 37, 44, 37, 1.5, "rgba(68, 84, 108, 0.48)");
  drawWallSpan(-30, 42, -23.5, 42, 2.7, "rgba(156, 184, 214, 0.36)");
  drawWallSpan(28, 42, 34, 42, 2.7, "rgba(156, 184, 214, 0.36)");

  if (backdropCache.size > 8) backdropCache.clear();
  backdropCache.set(key, canvas);
  return canvas;
}

function drawTexturedQuadSubdiv(
  ctx: CanvasRenderingContext2D,
  img: CanvasImageSource & { naturalWidth?: number; naturalHeight?: number; width: number; height: number },
  p00: [number, number],
  p10: [number, number],
  p11: [number, number],
  p01: [number, number],
  shade: number,
  divs = 4,
): void {
  const w = img.naturalWidth || img.width || 16;
  const h = img.naturalHeight || img.height || 16;
  for (let j = 0; j < divs; j++) {
    const v0 = j / divs;
    const v1 = (j + 1) / divs;
    for (let i = 0; i < divs; i++) {
      const u0 = i / divs;
      const u1 = (i + 1) / divs;
      const bilerp = (u: number, v: number): [number, number] => [
        (1 - u) * (1 - v) * p00[0] + u * (1 - v) * p10[0] + u * v * p11[0] + (1 - u) * v * p01[0],
        (1 - u) * (1 - v) * p00[1] + u * (1 - v) * p10[1] + u * v * p11[1] + (1 - u) * v * p01[1],
      ];
      const q00 = bilerp(u0, v0);
      const q10 = bilerp(u1, v0);
      const q11 = bilerp(u1, v1);
      const q01 = bilerp(u0, v1);

      const drawTri = (
        a: [number, number],
        b: [number, number],
        c: [number, number],
        su0: number,
        sv0: number,
        su1: number,
        sv1: number,
        su2: number,
        sv2: number,
      ) => {
        ctx.save();
        ctx.beginPath();
        ctx.moveTo(a[0], a[1]);
        ctx.lineTo(b[0], b[1]);
        ctx.lineTo(c[0], c[1]);
        ctx.closePath();
        ctx.clip();

        const dx1 = b[0] - a[0];
        const dy1 = b[1] - a[1];
        const dx2 = c[0] - a[0];
        const dy2 = c[1] - a[1];
        const du1 = (su1 - su0) * w;
        const dv1 = (sv1 - sv0) * h;
        const du2 = (su2 - su0) * w;
        const dv2 = (sv2 - sv0) * h;
        const det = du1 * dv2 - du2 * dv1;
        if (Math.abs(det) > 1e-4) {
          const ta = (dx1 * dv2 - dx2 * dv1) / det;
          const tb = (dy1 * dv2 - dy2 * dv1) / det;
          const tc = (dx2 * du1 - dx1 * du2) / det;
          const td = (dy2 * du1 - dy1 * du2) / det;
          const te = a[0] - ta * su0 * w - tc * sv0 * h;
          const tf = a[1] - tb * su0 * w - td * sv0 * h;
          ctx.transform(ta, tb, tc, td, te, tf);
          ctx.imageSmoothingEnabled = false;
          ctx.drawImage(img, 0, 0);
        }
        ctx.restore();
      };

      drawTri(q00, q10, q11, u0, v0, u1, v0, u1, v1);
      drawTri(q00, q11, q01, u0, v0, u1, v1, u0, v1);
    }
  }

  if (shade < 1) {
    ctx.save();
    ctx.beginPath();
    ctx.moveTo(p00[0], p00[1]);
    ctx.lineTo(p10[0], p10[1]);
    ctx.lineTo(p11[0], p11[1]);
    ctx.lineTo(p01[0], p01[1]);
    ctx.closePath();
    ctx.fillStyle = `rgba(0,0,0,${(1 - shade).toFixed(2)})`;
    ctx.fill();
    ctx.restore();
  }
}

function drawTargetBlock3D(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  outlineEnabled: boolean,
  outlineColorHex: string,
  outlineRainbow: boolean,
  outlineWidth: number,
  ghostOutline: boolean,
  timeSec: number,
): [number, number] | null {
  const x0 = -0.5;
  const x1 = 0.5;
  const y0 = 0;
  const y1 = 1.0;
  const z0 = 4.0;
  const z1 = 5.0;

  // Ground shadow
  const s00 = project3D(x0 - 0.08, 0.002, z0 - 0.08, width, height);
  const s10 = project3D(x1 + 0.08, 0.002, z0 - 0.08, width, height);
  const s11 = project3D(x1 + 0.08, 0.002, z1 + 0.08, width, height);
  const s01 = project3D(x0 - 0.08, 0.002, z1 + 0.08, width, height);
  if (s00 && s10 && s11 && s01) {
    ctx.save();
    ctx.beginPath();
    ctx.moveTo(s00[0], s00[1]);
    ctx.lineTo(s10[0], s10[1]);
    ctx.lineTo(s11[0], s11[1]);
    ctx.lineTo(s01[0], s01[1]);
    ctx.closePath();
    ctx.fillStyle = "rgba(45, 36, 20, 0.34)";
    ctx.fill();
    ctx.restore();
  }

  const p = (x: number, y: number, z: number): [number, number] | null => {
    const r = project3D(x, y, z, width, height);
    return r ? [r[0], r[1]] : null;
  };

  const b000 = p(x0, y0, z0);
  const b100 = p(x1, y0, z0);
  const b101 = p(x1, y0, z1);
  const b001 = p(x0, y0, z1);
  const t000 = p(x0, y1, z0);
  const t100 = p(x1, y1, z0);
  const t101 = p(x1, y1, z1);
  const t001 = p(x0, y1, z1);
  if (!b000 || !b100 || !b101 || !b001 || !t000 || !t100 || !t101 || !t001) return null;

  const oakTex = getDecodedTexture(BLOCK_TEXTURES.oakPlanks);
  if (oakTex) {
    // Top (+y)
    drawTexturedQuadSubdiv(ctx, oakTex.img, t001, t101, t100, t000, 1.0, 4);
    // Left (-x, clearly visible because CAMERA_X = -0.72 < x0 = -0.5)
    drawTexturedQuadSubdiv(ctx, oakTex.img, t001, t000, b000, b001, 0.72, 4);
    // Front (-z)
    drawTexturedQuadSubdiv(ctx, oakTex.img, t000, t100, b100, b000, 0.86, 4);
  } else {
    ctx.fillStyle = "#b58b52";
    ctx.beginPath();
    ctx.moveTo(t001[0], t001[1]);
    ctx.lineTo(t101[0], t101[1]);
    ctx.lineTo(t100[0], t100[1]);
    ctx.lineTo(t000[0], t000[1]);
    ctx.closePath();
    ctx.fill();
    ctx.fillStyle = "#8a6638";
    ctx.beginPath();
    ctx.moveTo(t001[0], t001[1]);
    ctx.lineTo(t000[0], t000[1]);
    ctx.lineTo(b000[0], b000[1]);
    ctx.lineTo(b001[0], b001[1]);
    ctx.closePath();
    ctx.fill();
    ctx.fillStyle = "#9b7441";
    ctx.beginPath();
    ctx.moveTo(t000[0], t000[1]);
    ctx.lineTo(t100[0], t100[1]);
    ctx.lineTo(b100[0], b100[1]);
    ctx.lineTo(b000[0], b000[1]);
    ctx.closePath();
    ctx.fill();
  }

  // Inflated wireframe selection box (rendertype_lines)
  const pad = 0.008;
  const oB000 = p(x0 - pad, y0 - pad, z0 - pad)!;
  const oB100 = p(x1 + pad, y0 - pad, z0 - pad)!;
  const oB101 = p(x1 + pad, y0 - pad, z1 + pad)!;
  const oB001 = p(x0 - pad, y0 - pad, z1 + pad)!;
  const oT000 = p(x0 - pad, y1 + pad, z0 - pad)!;
  const oT100 = p(x1 + pad, y1 + pad, z0 - pad)!;
  const oT101 = p(x1 + pad, y1 + pad, z1 + pad)!;
  const oT001 = p(x0 - pad, y1 + pad, z1 + pad)!;

  const drawEdges = (stroke: string, lw: number, dashed = false) => {
    ctx.save();
    ctx.strokeStyle = stroke;
    ctx.lineWidth = lw;
    ctx.lineJoin = "round";
    ctx.lineCap = "round";
    if (dashed) ctx.setLineDash([5, 5]);
    ctx.beginPath();
    // Top square
    ctx.moveTo(oT000[0], oT000[1]);
    ctx.lineTo(oT100[0], oT100[1]);
    ctx.lineTo(oT101[0], oT101[1]);
    ctx.lineTo(oT001[0], oT001[1]);
    ctx.closePath();
    // Front square
    ctx.moveTo(oT000[0], oT000[1]);
    ctx.lineTo(oB000[0], oB000[1]);
    ctx.lineTo(oB100[0], oB100[1]);
    ctx.lineTo(oT100[0], oT100[1]);
    // Back depth edges (subtle complete MC wireframe feel)
    ctx.moveTo(oB000[0], oB000[1]);
    ctx.lineTo(oB001[0], oB001[1]);
    ctx.lineTo(oT001[0], oT001[1]);
    ctx.moveTo(oB100[0], oB100[1]);
    ctx.lineTo(oB101[0], oB101[1]);
    ctx.lineTo(oT101[0], oT101[1]);
    ctx.moveTo(oB001[0], oB001[1]);
    ctx.lineTo(oB101[0], oB101[1]);
    ctx.stroke();
    ctx.restore();
  };

  if (outlineEnabled) {
    const [r, g, b] = outlineRainbow ? hslToRgb((timeSec * 120) % 360, 0.95, 0.58) : parseRgb(outlineColorHex);
    const lw = Math.max(1.2, Math.min(8, outlineWidth * (height / 320)));
    drawEdges(`rgb(${r},${g},${b})`, lw, false);
  } else if (ghostOutline) {
    const [r, g, b] = parseRgb(outlineColorHex);
    drawEdges(`rgba(${r},${g},${b},0.48)`, 1.6, true);
  } else {
    drawEdges("rgba(0,0,0,0.45)", 1.3, false);
  }

  return [(b000[0] + b100[0]) * 0.5, b000[1]];
}

interface BoxFace {
  pts: [number, number, number][];
  zAvg: number;
  fill: string;
}

function drawMinecraftPlayer3D(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  timeSec: number,
): [number, number] | null {
  const px = -2.65;
  const pz = 5.65;
  const yaw = 2.68; // Facing toward the player
  const cy = Math.cos(yaw);
  const sy = Math.sin(yaw);

  // Oval shadow on arena floor
  const shadowCtr = project3D(px, 0.004, pz, width, height);
  const shadowEdge = project3D(px + 0.44, 0.004, pz, width, height);
  if (shadowCtr && shadowEdge) {
    const rx = Math.max(10, Math.abs(shadowEdge[0] - shadowCtr[0]));
    ctx.save();
    ctx.beginPath();
    ctx.ellipse(shadowCtr[0], shadowCtr[1], rx, rx * 0.34, 0, 0, Math.PI * 2);
    ctx.fillStyle = "rgba(42, 34, 20, 0.36)";
    ctx.fill();
    ctx.restore();
  }

  const faces: BoxFace[] = [];
  const u = 1.82 / 32; // Minecraft Steve model pixel to world block ratio

  const addBox = (
    lx0: number,
    ly0: number,
    lz0: number,
    lx1: number,
    ly1: number,
    lz1: number,
    colors: { front: string; back: string; side: string; top: string; bottom: string },
    extraRotX = 0,
    pivotY = 0,
  ) => {
    const cx = Math.cos(extraRotX);
    const sx = Math.sin(extraRotX);
    const toWorld = (lx: number, ly: number, lz: number): [number, number, number] | null => {
      const dy = ly - pivotY;
      const ry1 = dy * cx - lz * sx + pivotY;
      const rz1 = dy * sx + lz * cx;
      const wx = px + (lx * cy + rz1 * sy) * u;
      const wy = ry1 * u;
      const wz = pz + (-lx * sy + rz1 * cy) * u;
      return project3D(wx, wy, wz, width, height);
    };

    const p000 = toWorld(lx0, ly0, lz0);
    const p100 = toWorld(lx1, ly0, lz0);
    const p110 = toWorld(lx1, ly1, lz0);
    const p010 = toWorld(lx0, ly1, lz0);
    const p001 = toWorld(lx0, ly0, lz1);
    const p101 = toWorld(lx1, ly0, lz1);
    const p111 = toWorld(lx1, ly1, lz1);
    const p011 = toWorld(lx0, ly1, lz1);
    if (!p000 || !p100 || !p110 || !p010 || !p001 || !p101 || !p111 || !p011) return;

    const push = (pts: [number, number, number][], fill: string) => {
      const [a, b, c] = pts;
      const cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
      if (cross <= 0) return;
      faces.push({
        pts,
        zAvg: (pts[0][2] + pts[1][2] + pts[2][2] + pts[3][2]) * 0.25,
        fill,
      });
    };

    // Front (+z in local Steve space, facing forward with yaw=2.68 -> toward camera!)
    push([p011, p001, p101, p111], colors.front);
    // Back (-z)
    push([p110, p100, p000, p010], colors.back);
    // Left (-x)
    push([p010, p000, p001, p011], colors.side);
    // Right (+x)
    push([p111, p101, p100, p110], colors.side);
    // Top (+y)
    push([p010, p011, p111, p110], colors.top);
    // Bottom (-y)
    push([p001, p000, p100, p101], colors.bottom);
  };

  const bob = Math.sin(timeSec * 2.4) * 0.06;
  // Legs & boots (Diamond armor palette)
  const legColors = { front: "#39c5cc", back: "#2a999f", side: "#31adb4", top: "#48dde3", bottom: "#21747a" };
  const bootColors = { front: "#278e96", back: "#1e6e75", side: "#237e85", top: "#37bcc4", bottom: "#18595f" };
  addBox(-4, 4, -2, 0, 12, 2, legColors);
  addBox(0, 4, -2, 4, 12, 2, legColors);
  addBox(-4.2, 0, -2.2, 0, 4.2, 2.2, bootColors);
  addBox(0, 0, -2.2, 4.2, 4.2, 2.2, bootColors);

  // Chestplate torso
  const chestColors = { front: "#45dbe1", back: "#2f9fa5", side: "#38b9bf", top: "#66ecf0", bottom: "#247d82" };
  addBox(-4.3, 12, -2.3, 4.3, 24, 2.3, chestColors);

  // Arms (Diamond shoulder pauldrons + Steve skin forearms)
  const armSkin = { front: "#c9926b", back: "#a67554", side: "#b5815d", top: "#d8a27b", bottom: "#8c6144" };
  const shoulder = { front: "#45dbe1", back: "#2f9fa5", side: "#38b9bf", top: "#66ecf0", bottom: "#247d82" };
  addBox(-8.2, 12, -2, -4.3, 18.5, 2, armSkin, bob, 22);
  addBox(-8.4, 18.5, -2.2, -4.2, 24.2, 2.2, shoulder, bob, 22);
  addBox(4.3, 12, -2, 8.2, 18.5, 2, armSkin, -0.35 - bob, 22);
  addBox(4.2, 18.5, -2.2, 8.4, 24.2, 2.2, shoulder, -0.35 - bob, 22);

  // Head (Steve face + diamond helmet cap)
  const headColors = { front: "#cf9972", back: "#3c2615", side: "#b7815d", top: "#47d9df", bottom: "#8d6143" };
  addBox(-4, 24, -4, 4, 32, 4, headColors);
  // Helmet crown, noseguard & cheek rims
  addBox(-4.4, 29.2, -4.4, 4.4, 32.5, 4.4, {
    front: "#54e4e9",
    back: "#32a3a9",
    side: "#3ec3c9",
    top: "#7af4f7",
    bottom: "#2a8b90",
  });
  addBox(-1.1, 27.6, 3.8, 1.1, 29.4, 4.5, {
    front: "#48d7de",
    back: "#2d9298",
    side: "#38b3b9",
    top: "#6ef0f4",
    bottom: "#24767b",
  });
  // Chestplate collar trim & waist belt
  addBox(-4.45, 22.4, -2.45, 4.45, 24.1, 2.45, {
    front: "#289298",
    back: "#1e6f74",
    side: "#228086",
    top: "#55e3e8",
    bottom: "#1b5f63",
  });
  addBox(-4.4, 12.0, -2.4, 4.4, 13.6, 2.4, {
    front: "#267c82",
    back: "#1b5b60",
    side: "#206c72",
    top: "#339ea5",
    bottom: "#174b50",
  });
  // Opponent held diamond sword extending forward from right hand
  addBox(5.4, 11.6, 1.5, 6.8, 13.1, 11.5, {
    front: "#5cebf0",
    back: "#46311d",
    side: "#3ac5cc",
    top: "#86f7fa",
    bottom: "#28949a",
  }, -0.35 - bob, 22);

  // Sort painter back-to-front
  faces.sort((a, b) => b.zAvg - a.zAvg);
  for (const f of faces) {
    ctx.beginPath();
    ctx.moveTo(f.pts[0][0], f.pts[0][1]);
    ctx.lineTo(f.pts[1][0], f.pts[1][1]);
    ctx.lineTo(f.pts[2][0], f.pts[2][1]);
    ctx.lineTo(f.pts[3][0], f.pts[3][1]);
    ctx.closePath();
    ctx.fillStyle = f.fill;
    ctx.fill();
    ctx.strokeStyle = "rgba(0,0,0,0.14)";
    ctx.lineWidth = 0.6;
    ctx.stroke();
  }

  // Draw crisp Minecraft hair fringe, eyes, nose & Steve beard on front face of head
  const eyeL0 = project3D(px + (-2.8 * cy + 4.05 * sy) * u, 27.6 * u, pz + (2.8 * sy + 4.05 * cy) * u, width, height);
  const eyeL1 = project3D(px + (-1.0 * cy + 4.05 * sy) * u, 27.6 * u, pz + (1.0 * sy + 4.05 * cy) * u, width, height);
  const eyeR0 = project3D(px + (1.0 * cy + 4.05 * sy) * u, 27.6 * u, pz + (-1.0 * sy + 4.05 * cy) * u, width, height);
  const eyeR1 = project3D(px + (2.8 * cy + 4.05 * sy) * u, 27.6 * u, pz + (-2.8 * sy + 4.05 * cy) * u, width, height);
  const mouth = project3D(px + (0 * cy + 4.05 * sy) * u, 25.4 * u, pz + (0 * sy + 4.05 * cy) * u, width, height);
  if (eyeL0 && eyeL1 && eyeR0 && eyeR1) {
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(Math.min(eyeL0[0], eyeL1[0]), eyeL0[1] - 1.5, Math.abs(eyeL1[0] - eyeL0[0]) + 1, 2.5);
    ctx.fillRect(Math.min(eyeR0[0], eyeR1[0]), eyeR0[1] - 1.5, Math.abs(eyeR1[0] - eyeR0[0]) + 1, 2.5);
    ctx.fillStyle = "#3f4fa8";
    ctx.fillRect((eyeL0[0] + eyeL1[0]) * 0.5 - 1, eyeL0[1] - 1.5, 2.4, 2.5);
    ctx.fillRect((eyeR0[0] + eyeR1[0]) * 0.5 - 1, eyeR0[1] - 1.5, 2.4, 2.5);
  }
  if (mouth) {
    ctx.fillStyle = "#7a4a2e";
    ctx.fillRect(mouth[0] - 4, mouth[1] - 1.5, 8, 2.6);
  }

  const tagAnchor = project3D(px, 2.12, pz, width, height);
  return tagAnchor ? [tagAnchor[0], tagAnchor[1]] : null;
}

let cachedWaterImg: HTMLCanvasElement | null = null;
function getPixelWaterTile(): HTMLCanvasElement | null {
  if (cachedWaterImg || typeof document === "undefined") return cachedWaterImg;
  const c = document.createElement("canvas");
  c.width = 16;
  c.height = 16;
  const g = c.getContext("2d");
  if (!g) return null;
  const tones = ["#2f68d0", "#3876e0", "#295cc2", "#4686ed", "#336ed8"];
  for (let y = 0; y < 16; y++) {
    for (let x = 0; x < 16; x++) {
      const h = ((x * 7 + y * 13 + ((x ^ y) & 3) * 5) % tones.length);
      g.fillStyle = tones[h];
      g.fillRect(x, y, 1, 1);
    }
  }
  // Subtle light pixel ripples
  g.fillStyle = "#6ca8f8";
  g.fillRect(2, 3, 4, 1);
  g.fillRect(9, 7, 5, 1);
  g.fillRect(4, 12, 4, 1);
  cachedWaterImg = c;
  return c;
}

function drawFishingWaterAndBobber(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  bobXWorld: number,
  bobZWorld: number,
  rodTipX: number,
  rodTipY: number,
  colorHex: string,
  rainbow: boolean,
  lineWidth: number,
  ghost: boolean,
  timeSec: number,
): [number, number] | null {
  // Crisp pixelated 16x16 Minecraft water pool under bobber
  const wx0 = bobXWorld - 0.68;
  const wx1 = bobXWorld + 0.68;
  const wz0 = bobZWorld - 0.68;
  const wz1 = bobZWorld + 0.68;
  const p00 = project3D(wx0, 0.004, wz0, width, height);
  const p10 = project3D(wx1, 0.004, wz0, width, height);
  const p11 = project3D(wx1, 0.004, wz1, width, height);
  const p01 = project3D(wx0, 0.004, wz1, width, height);
  if (p00 && p10 && p11 && p01) {
    const waterTile = getPixelWaterTile();
    if (waterTile) {
      drawTexturedQuadSubdiv(
        ctx,
        waterTile,
        [p01[0], p01[1]],
        [p11[0], p11[1]],
        [p10[0], p10[1]],
        [p00[0], p00[1]],
        1.0,
        4,
      );
    }
    ctx.save();
    ctx.beginPath();
    ctx.moveTo(p00[0], p00[1]);
    ctx.lineTo(p10[0], p10[1]);
    ctx.lineTo(p11[0], p11[1]);
    ctx.lineTo(p01[0], p01[1]);
    ctx.closePath();
    if (!waterTile) {
      ctx.fillStyle = "rgba(42, 102, 212, 0.85)";
      ctx.fill();
    }
    ctx.strokeStyle = "rgba(86, 69, 44, 0.85)";
    ctx.lineWidth = 2;
    ctx.stroke();
    ctx.restore();
  }

  const bobY = ghost ? 0.04 : 0.03 + Math.sin(timeSec * 3.1) * 0.025;
  const bobPos = project3D(bobXWorld, bobY, bobZWorld, width, height);
  if (!bobPos) return null;
  const [bx, by] = bobPos;

  // Water ripple ring
  if (!ghost) {
    const rip = (timeSec * 0.75) % 1;
    ctx.save();
    ctx.beginPath();
    ctx.ellipse(bx, by + 3, 6 + rip * 14, 2.2 + rip * 5, 0, 0, Math.PI * 2);
    ctx.strokeStyle = `rgba(215, 240, 255, ${(1 - rip) * 0.55})`;
    ctx.lineWidth = 1.2;
    ctx.stroke();
    ctx.restore();
  }

  // Curved catenary fishing line from exact rod tip to bobber
  const [r, g, b] = rainbow ? hslToRgb((timeSec * 120) % 360, 0.95, 0.58) : parseRgb(colorHex);
  const ctrlX = (rodTipX + bx) * 0.5 - 12;
  const ctrlY = Math.max(rodTipY, by) - Math.abs(rodTipY - by) * 0.1 + 26;

  ctx.save();
  ctx.beginPath();
  ctx.moveTo(rodTipX, rodTipY);
  ctx.quadraticCurveTo(ctrlX, ctrlY, bx, by - 4);
  ctx.strokeStyle = ghost ? "rgba(255,255,255,0.42)" : `rgb(${r},${g},${b})`;
  ctx.lineWidth = ghost ? 1.8 : Math.max(1.2, Math.min(7.5, lineWidth * (height / 320)));
  ctx.lineCap = "round";
  if (ghost) ctx.setLineDash([5, 5]);
  ctx.stroke();
  ctx.restore();

  // Crisp pixel Minecraft fishing_hook bobber
  const bs = Math.max(8, Math.round(height * 0.026));
  const half = Math.round(bs / 2);
  ctx.save();
  if (ghost) ctx.globalAlpha = 0.55;
  ctx.fillStyle = "rgba(0,0,0,0.85)";
  ctx.fillRect(Math.round(bx - half - 1), Math.round(by - bs - 1), bs + 2, bs + 2);
  ctx.fillStyle = "#e8342e";
  ctx.fillRect(Math.round(bx - half), Math.round(by - bs), bs, Math.ceil(bs * 0.55));
  ctx.fillStyle = "#f4f4f4";
  ctx.fillRect(Math.round(bx - half), Math.round(by - bs + Math.ceil(bs * 0.55)), bs, Math.floor(bs * 0.45));
  ctx.fillStyle = "#ffffff";
  ctx.fillRect(Math.round(bx - half + 1), Math.round(by - bs + 1), 2, 2);
  // Hook below bobber
  ctx.fillStyle = "#485260";
  ctx.fillRect(Math.round(bx - 1), Math.round(by), 2, 3);
  ctx.restore();

  return [bx, by];
}

export interface WorldFrameAnchors {
  nametagPos: [number, number] | null;
  blockAnchor: [number, number] | null;
  bobberAnchor: [number, number] | null;
}

export function renderMinecraftWorld(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  state: StudioPreviewState,
  tab: PreviewTab,
  compact: boolean,
  itemVisual: ResolvedItemVisual,
  timeSec: number,
): WorldFrameAnchors {
  const focus = tab === "all" ? null : tab;
  const backdrop = getOrBuildBackdrop(width, height);
  ctx.drawImage(backdrop, 0, 0);

  const showOpponent = focus === null || focus === "hud" || focus === "outline";
  const outlineEnabled = state.outline.enabled || state.hud.rainbowOutline;
  const outlineRainbow = state.outline.rainbow || state.hud.rainbowOutline;
  const showTargetBlock =
    focus === "outline" ||
    ((focus === null || (focus === "hud" && state.hud.rainbowOutline) || (focus === "glint" && compact)) &&
      outlineEnabled);
  const ghostOutline = focus === "outline" && !outlineEnabled;

  const showFishing =
    focus === "fishing" ||
    ((focus === null || (focus === "glint" && compact)) && state.fishing.enabled);
  const fishingGhost = focus === "fishing" && !state.fishing.enabled;

  const showGlint =
    (focus === null || focus === "glint" || focus === "item") && state.glint.enabled;

  // Opponent player on left arena
  const nametagPos = showOpponent ? drawMinecraftPlayer3D(ctx, width, height, timeSec) : null;

  // Targeted block at center-ground under crosshair
  const blockAnchor = showTargetBlock
    ? drawTargetBlock3D(
        ctx,
        width,
        height,
        outlineEnabled,
        state.outline.color,
        outlineRainbow,
        state.outline.width,
        ghostOutline,
        timeSec,
      )
    : null;

  // Prepare first-person mainhand item
  const useRodInMainHand = focus === "fishing" || itemVisual.slug.includes("fishing_rod");
  const rodTex = getDecodedTexture(ITEM_TEXTURES.fishing_rod_cast) ?? getDecodedTexture(ITEM_TEXTURES.fishing_rod);
  const mainTex = useRodInMainHand ? rodTex : itemVisual.decoded;

  const bobOffsetY = Math.sin(timeSec * 2.2) * (height * 0.009);
  const bobOffsetX = Math.cos(timeSec * 1.1) * (height * 0.004);

  const handScale = Math.min(1.65, Math.max(0.45, state.item.handScale));
  const baseHandSize = Math.round(height * 0.68 * (0.68 + handScale * 0.32));

  let mainRendered = null as ReturnType<typeof getOrRenderHeldItem> | null;
  let mainDx = 0;
  let mainDy = 0;
  let mainTipX = width * 0.72;
  let mainTipY = height * 0.52;

  if (mainTex && focus !== "crosshair" && focus !== "outline") {
    const pose: HeldPose = useRodInMainHand
      ? "rod"
      : itemVisual.isHandheld
        ? "handheld"
        : "flat";
    const itemOutlineHex =
      useRodInMainHand || !state.item.outline
        ? null
        : state.item.outlineRainbow
          ? hslToHex(Math.floor((timeSec * 8) % 24) * 15, 0.95, 0.58)
          : state.item.outlineColor;

    mainRendered = getOrRenderHeldItem(
      mainTex,
      useRodInMainHand ? null : itemVisual.sideDecoded,
      useRodInMainHand ? false : itemVisual.isBlock,
      pose,
      itemOutlineHex,
      240,
    );
    mainDx = width - baseHandSize * 0.69 + bobOffsetX;
    mainDy = height - baseHandSize * 0.66 + bobOffsetY;
    mainTipX = mainDx + (mainRendered.tipX / mainRendered.canvas.width) * baseHandSize;
    mainTipY = mainDy + (mainRendered.tipY / mainRendered.canvas.height) * baseHandSize;
  }

  // Fishing line + bobber (uses offhand rod on bottom-left if mainhand is a sword in 'all'/'glint' mode)
  let bobberAnchor: [number, number] | null = null;
  if (showFishing) {
    if (useRodInMainHand || !mainRendered) {
      bobberAnchor = drawFishingWaterAndBobber(
        ctx,
        width,
        height,
        0.45,
        3.55,
        mainTipX,
        mainTipY,
        state.fishing.color,
        state.fishing.rainbow,
        state.fishing.width,
        fishingGhost,
        timeSec,
      );
    } else if (rodTex) {
      const offSize = Math.round(height * 0.38);
      const offRod = getOrRenderHeldItem(rodTex, null, false, "offhand_rod", null, 180);
      const offDx = -offSize * 0.30 - bobOffsetX;
      const offDy = height - offSize * 0.65 + bobOffsetY;
      const offTipX = offDx + (offRod.tipX / offRod.canvas.width) * offSize;
      const offTipY = offDy + (offRod.tipY / offRod.canvas.height) * offSize;
      bobberAnchor = drawFishingWaterAndBobber(
        ctx,
        width,
        height,
        -0.95,
        3.55,
        offTipX,
        offTipY,
        state.fishing.color,
        state.fishing.rainbow,
        state.fishing.width,
        fishingGhost,
        timeSec,
      );
      ctx.drawImage(offRod.canvas, offDx, offDy, offSize, offSize);
    }
  }

  // Draw foreground first-person held item last (overlapping horizon/bobber naturally)
  if (mainRendered) {
    drawGlintedHeldItem(
      ctx,
      mainRendered,
      mainDx,
      mainDy,
      baseHandSize,
      showGlint && !useRodInMainHand,
      state.glint.color,
      state.glint.rainbow,
      timeSec,
    );
  }

  return { nametagPos, blockAnchor, bobberAnchor };
}
