import { buildOutlinedPixelGrid, hslToRgb, parseRgb, type DecodedTexture } from "./textureCache";

export type HeldPose = "handheld" | "rod" | "offhand_rod" | "flat";

export interface RenderedHeldItem {
  canvas: HTMLCanvasElement;
  tipX: number;
  tipY: number;
}

interface VoxelQuad {
  pts: [number, number, number][];
  zMid: number;
  color: string;
}

const staticItemCache = new Map<string, RenderedHeldItem>();

function shadeRgb(r: number, g: number, b: number, factor: number): string {
  const cr = Math.min(255, Math.round(r * factor));
  const cg = Math.min(255, Math.round(g * factor));
  const cb = Math.min(255, Math.round(b * factor));
  return `rgb(${cr},${cg},${cb})`;
}

function rotatePoint(
  x: number,
  y: number,
  z: number,
  rx: number,
  ry: number,
  rz: number,
): [number, number, number] {
  // Rz
  const cz = Math.cos(rz);
  const sz = Math.sin(rz);
  const x1 = x * cz - y * sz;
  const y1 = x * sz + y * cz;
  const z1 = z;

  // Ry
  const cy = Math.cos(ry);
  const sy = Math.sin(ry);
  const x2 = x1 * cy + z1 * sy;
  const y2 = y1;
  const z2 = -x1 * sy + z1 * cy;

  // Rx
  const cx = Math.cos(rx);
  const sx = Math.sin(rx);
  const x3 = x2;
  const y3 = y2 * cx - z2 * sx;
  const z3 = y2 * sx + z2 * cx;
  return [x3, y3, z3];
}

function projectVoxel(
  pt: [number, number, number],
  halfOut: number,
  unitScale: number,
  perspectiveDist = 52,
): [number, number, number] {
  const [x, y, z] = pt;
  const p = perspectiveDist / Math.max(10, perspectiveDist - z);
  return [halfOut + x * unitScale * p, halfOut - y * unitScale * p, z];
}

function buildExtrudedItemCanvas(
  pixels: Uint8ClampedArray,
  texW: number,
  texH: number,
  pose: HeldPose,
  outSize: number,
): RenderedHeldItem {
  const canvas = document.createElement("canvas");
  canvas.width = outSize;
  canvas.height = outSize;
  const ctx = canvas.getContext("2d");
  if (!ctx) return { canvas, tipX: outSize * 0.3, tipY: outSize * 0.2 };

  const mirrorX = pose === "offhand_rod";
  const [rx, ry, rz] =
    pose === "handheld"
      ? [-0.24, 0.59, 1.08]
      : pose === "rod"
        ? [-0.22, 0.48, 0.96]
        : pose === "offhand_rod"
          ? [-0.22, -0.48, -0.96]
          : [-0.14, 0.45, 0.22];

  const halfTexW = texW / 2;
  const halfTexH = texH / 2;
  const depth = 1.05;
  const halfDepth = depth / 2;
  const maxSpan = Math.max(texW, texH);
  const unitScale = (outSize * 0.62) / maxSpan;
  const halfOut = outSize / 2;

  const isOpaque = (x: number, y: number): boolean => {
    if (x < 0 || y < 0 || x >= texW || y >= texH) return false;
    return pixels[(y * texW + x) * 4 + 3] > 20;
  };

  const quads: VoxelQuad[] = [];

  const pushFace = (
    corners: [number, number, number][],
    r: number,
    g: number,
    b: number,
    shade: number,
  ) => {
    const projected = corners.map((c) => {
      const rp = rotatePoint(mirrorX ? -c[0] : c[0], c[1], c[2], rx, ry, rz);
      return projectVoxel(rp, halfOut, unitScale);
    });
    // Backface cull in 2D screen space (positive cross = facing camera)
    const [p0, p1, p2] = projected;
    const cross = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p1[1] - p0[1]) * (p2[0] - p0[0]);
    if (cross <= 0) return;

    const zMid = (projected[0][2] + projected[1][2] + projected[2][2] + projected[3][2]) * 0.25;
    quads.push({
      pts: projected,
      zMid,
      color: shadeRgb(r, g, b, shade),
    });
  };

  for (let py = 0; py < texH; py++) {
    for (let px = 0; px < texW; px++) {
      const idx = (py * texW + px) * 4;
      const a = pixels[idx + 3];
      if (a <= 20) continue;
      const r = pixels[idx];
      const g = pixels[idx + 1];
      const b = pixels[idx + 2];

      const x0 = px - halfTexW;
      const x1 = x0 + 1;
      const y1 = halfTexH - py;
      const y0 = y1 - 1;
      const z0 = -halfDepth;
      const z1 = halfDepth;

      // Front (+z)
      pushFace(
        [
          [x0, y1, z1],
          [x0, y0, z1],
          [x1, y0, z1],
          [x1, y1, z1],
        ],
        r,
        g,
        b,
        1.0,
      );
      // Back (-z)
      pushFace(
        [
          [x1, y1, z0],
          [x1, y0, z0],
          [x0, y0, z0],
          [x0, y1, z0],
        ],
        r,
        g,
        b,
        0.64,
      );
      // Left (-x)
      if (!isOpaque(px - 1, py)) {
        pushFace(
          [
            [x0, y1, z0],
            [x0, y0, z0],
            [x0, y0, z1],
            [x0, y1, z1],
          ],
          r,
          g,
          b,
          0.76,
        );
      }
      // Right (+x)
      if (!isOpaque(px + 1, py)) {
        pushFace(
          [
            [x1, y1, z1],
            [x1, y0, z1],
            [x1, y0, z0],
            [x1, y1, z0],
          ],
          r,
          g,
          b,
          0.72,
        );
      }
      // Top (+y)
      if (!isOpaque(px, py - 1)) {
        pushFace(
          [
            [x0, y1, z0],
            [x0, y1, z1],
            [x1, y1, z1],
            [x1, y1, z0],
          ],
          r,
          g,
          b,
          0.92,
        );
      }
      // Bottom (-y)
      if (!isOpaque(px, py + 1)) {
        pushFace(
          [
            [x0, y0, z1],
            [x0, y0, z0],
            [x1, y0, z0],
            [x1, y0, z1],
          ],
          r,
          g,
          b,
          0.56,
        );
      }
    }
  }

  quads.sort((a, b) => a.zMid - b.zMid);
  for (const q of quads) {
    ctx.beginPath();
    ctx.moveTo(q.pts[0][0], q.pts[0][1]);
    ctx.lineTo(q.pts[1][0], q.pts[1][1]);
    ctx.lineTo(q.pts[2][0], q.pts[2][1]);
    ctx.lineTo(q.pts[3][0], q.pts[3][1]);
    ctx.closePath();
    ctx.fillStyle = q.color;
    ctx.fill();
    ctx.strokeStyle = q.color;
    ctx.lineWidth = 0.7;
    ctx.stroke();
  }

  // Compute rod/sword tip position in output canvas coords
  const tipSrcX = texW - 1.5 - halfTexW;
  const tipSrcY = halfTexH - 1.5;
  const tipRot = rotatePoint(mirrorX ? -tipSrcX : tipSrcX, tipSrcY, 0, rx, ry, rz);
  const [tipX, tipY] = projectVoxel(tipRot, halfOut, unitScale);

  return { canvas, tipX, tipY };
}

function buildBlockItemCanvas(
  topImg: HTMLImageElement,
  sideImg: HTMLImageElement,
  outlineHex: string | null,
  outSize: number,
): RenderedHeldItem {
  const canvas = document.createElement("canvas");
  canvas.width = outSize;
  canvas.height = outSize;
  const ctx = canvas.getContext("2d");
  if (!ctx) return { canvas, tipX: outSize * 0.5, tipY: outSize * 0.25 };

  const rx = -0.34;
  const ry = 0.78;
  const rz = 0;
  const s = 5.6;
  const halfOut = outSize / 2;
  const unitScale = outSize / 20;

  const proj = (x: number, y: number, z: number): [number, number] => {
    const rp = rotatePoint(x, y, z, rx, ry, rz);
    const [sx, sy] = projectVoxel(rp, halfOut, unitScale, 44);
    return [sx, sy];
  };

  const drawTexturedFace = (
    img: HTMLImageElement,
    c00: [number, number, number],
    c10: [number, number, number],
    c11: [number, number, number],
    c01: [number, number, number],
    shade: number,
  ) => {
    const p00 = proj(...c00);
    const p10 = proj(...c10);
    const p11 = proj(...c11);
    const p01 = proj(...c01);

    const w = img.naturalWidth || 16;
    const h = img.naturalHeight || 16;

    // 4x4 perspective subdivision
    const divs = 4;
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
  };

  // Top face (+y), Left-front face (-x), Right-front face (+z)
  drawTexturedFace(topImg, [-s, s, -s], [s, s, -s], [s, s, s], [-s, s, s], 1.0);
  drawTexturedFace(sideImg, [-s, s, -s], [-s, s, s], [-s, -s, s], [-s, -s, -s], 0.82);
  drawTexturedFace(sideImg, [-s, s, s], [s, s, s], [s, -s, s], [-s, -s, s], 0.68);

  if (outlineHex) {
    const pTop = [proj(-s, s, -s), proj(s, s, -s), proj(s, s, s), proj(-s, s, s)];
    const pBot = [proj(-s, -s, -s), proj(-s, -s, s), proj(s, -s, s)];
    ctx.save();
    ctx.strokeStyle = outlineHex;
    ctx.lineWidth = 2.5;
    ctx.lineJoin = "round";
    ctx.beginPath();
    ctx.moveTo(pTop[0][0], pTop[0][1]);
    ctx.lineTo(pTop[1][0], pTop[1][1]);
    ctx.lineTo(pTop[2][0], pTop[2][1]);
    ctx.lineTo(pTop[3][0], pTop[3][1]);
    ctx.closePath();
    ctx.moveTo(pTop[0][0], pTop[0][1]);
    ctx.lineTo(pBot[0][0], pBot[0][1]);
    ctx.lineTo(pBot[1][0], pBot[1][1]);
    ctx.lineTo(pBot[2][0], pBot[2][1]);
    ctx.lineTo(pTop[2][0], pTop[2][1]);
    ctx.stroke();
    ctx.restore();
  }

  return { canvas, tipX: outSize * 0.5, tipY: outSize * 0.22 };
}

export function getOrRenderHeldItem(
  tex: DecodedTexture,
  sideTex: DecodedTexture | null,
  isBlock: boolean,
  pose: HeldPose,
  outlineHex: string | null,
  outSize = 240,
): RenderedHeldItem {
  if (isBlock) {
    const key = `block|${tex.url}|${sideTex?.url ?? ""}|${outlineHex ?? ""}|${outSize}`;
    const hit = staticItemCache.get(key);
    if (hit) return hit;
    const rendered = buildBlockItemCanvas(tex.img, sideTex?.img ?? tex.img, outlineHex, outSize);
    staticItemCache.set(key, rendered);
    return rendered;
  }

  const key = `voxel|${tex.url}|${pose}|${outlineHex ?? ""}|${outSize}`;
  const hit = staticItemCache.get(key);
  if (hit) return hit;

  const outlineRgb = outlineHex ? parseRgb(outlineHex) : null;
  const grid = buildOutlinedPixelGrid(tex.pixels, tex.width, tex.height, outlineRgb);
  const rendered = buildExtrudedItemCanvas(grid.pixels, grid.width, grid.height, pose, outSize);
  if (staticItemCache.size > 64) staticItemCache.clear();
  staticItemCache.set(key, rendered);
  return rendered;
}

const glintScratchCanvas = typeof document !== "undefined" ? document.createElement("canvas") : null;

/**
 * Composites Minecraft's diagonal enchantment glint strictly onto the rendered 3D item silhouette.
 */
export function drawGlintedHeldItem(
  targetCtx: CanvasRenderingContext2D,
  rendered: RenderedHeldItem,
  dx: number,
  dy: number,
  drawSize: number,
  showGlint: boolean,
  glintColorHex: string,
  glintRainbow: boolean,
  timeSec: number,
): void {
  if (!showGlint || !glintScratchCanvas) {
    targetCtx.drawImage(rendered.canvas, dx, dy, drawSize, drawSize);
    return;
  }

  const s = rendered.canvas.width;
  if (glintScratchCanvas.width !== s || glintScratchCanvas.height !== s) {
    glintScratchCanvas.width = s;
    glintScratchCanvas.height = s;
  }
  const gctx = glintScratchCanvas.getContext("2d");
  if (!gctx) {
    targetCtx.drawImage(rendered.canvas, dx, dy, drawSize, drawSize);
    return;
  }

  const [gr, gg, gb] = glintRainbow
    ? hslToRgb((timeSec * 125) % 360, 0.95, 0.62)
    : parseRgb(glintColorHex);

  gctx.clearRect(0, 0, s, s);
  gctx.globalCompositeOperation = "source-over";
  gctx.drawImage(rendered.canvas, 0, 0);

  // Subtle base enchanted hue wash inside silhouette
  gctx.globalCompositeOperation = "source-atop";
  gctx.fillStyle = `rgba(${gr},${gg},${gb},0.34)`;
  gctx.fillRect(0, 0, s, s);

  // Dual diagonal flowing glint bands matching MC's double-pass glint texture
  const drawBand = (angleRad: number, phase: number, widthRatio: number, alpha: number) => {
    gctx.save();
    gctx.translate(s / 2, s / 2);
    gctx.rotate(angleRad);
    const span = s * 1.8;
    const offset = ((phase % 1) - 0.5) * span * 1.4;
    const grad = gctx.createLinearGradient(offset - span * widthRatio, 0, offset + span * widthRatio, 0);
    grad.addColorStop(0, `rgba(${gr},${gg},${gb},0)`);
    grad.addColorStop(0.35, `rgba(${gr},${gg},${gb},${(alpha * 0.65).toFixed(2)})`);
    grad.addColorStop(0.5, `rgba(${Math.min(255, gr + 75)},${Math.min(255, gg + 75)},${Math.min(255, gb + 75)},${alpha.toFixed(2)})`);
    grad.addColorStop(0.65, `rgba(${gr},${gg},${gb},${(alpha * 0.65).toFixed(2)})`);
    grad.addColorStop(1, `rgba(${gr},${gg},${gb},0)`);
    gctx.fillStyle = grad;
    gctx.fillRect(-span, -span, span * 2, span * 2);
    gctx.restore();
  };

  drawBand(-0.55, timeSec * 0.42, 0.24, 0.72);
  drawBand(-0.22, timeSec * 0.64 + 0.45, 0.16, 0.48);

  gctx.globalCompositeOperation = "source-over";
  targetCtx.drawImage(glintScratchCanvas, dx, dy, drawSize, drawSize);
}
