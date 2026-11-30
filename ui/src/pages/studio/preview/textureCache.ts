import { useEffect, useState } from "react";
import { invoke, isTauri } from "../../../lib/bridge";
import type { CatalogItem, PreviewItemTexture } from "../../../lib/types";
import { BLOCK_TEXTURES, ITEM_TEXTURES } from "./mcAssets";

export interface DecodedTexture {
  url: string;
  img: HTMLImageElement;
  pixels: Uint8ClampedArray;
  width: number;
  height: number;
}

export interface ResolvedItemVisual {
  slug: string;
  textureUrl: string;
  sideUrl: string | null;
  isBlock: boolean;
  isHandheld: boolean;
  decoded: DecodedTexture | null;
  sideDecoded: DecodedTexture | null;
}

const decodedCache = new Map<string, DecodedTexture>();
const pendingDecode = new Map<string, Promise<DecodedTexture | null>>();
const listeners = new Set<() => void>();

function notifyDecoded() {
  listeners.forEach((fn) => fn());
}

export function subscribeTextureReady(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function getDecodedTexture(url: string | null | undefined): DecodedTexture | null {
  if (!url) return null;
  const hit = decodedCache.get(url);
  if (hit) return hit;

  if (!pendingDecode.has(url)) {
    const promise = new Promise<DecodedTexture | null>((resolve) => {
      const img = new Image();
      img.onload = () => {
        const w = img.naturalWidth || 16;
        const h = img.naturalHeight || 16;
        const canvas = document.createElement("canvas");
        canvas.width = w;
        canvas.height = h;
        const ctx = canvas.getContext("2d");
        if (!ctx) {
          resolve(null);
          return;
        }
        ctx.imageSmoothingEnabled = false;
        ctx.drawImage(img, 0, 0);
        const imageData = ctx.getImageData(0, 0, w, h);
        const entry: DecodedTexture = {
          url,
          img,
          pixels: imageData.data,
          width: w,
          height: h,
        };
        decodedCache.set(url, entry);
        notifyDecoded();
        resolve(entry);
      };
      img.onerror = () => resolve(null);
      img.src = url;
    });
    pendingDecode.set(url, promise);
  }
  return null;
}

export function preloadBaseTextures(): void {
  Object.values(BLOCK_TEXTURES).forEach((url) => void getDecodedTexture(url));
  Object.values(ITEM_TEXTURES).forEach((url) => void getDecodedTexture(url));
}

export function normalizeItemSlug(item: CatalogItem | null): string {
  const raw = item?.id || "diamond_sword";
  return raw.replace(/^minecraft:/, "").trim() || "diamond_sword";
}

export function isHandheldSlug(slug: string): boolean {
  return (
    slug.endsWith("_sword") ||
    slug.endsWith("_axe") ||
    slug.endsWith("_pickaxe") ||
    slug.endsWith("_shovel") ||
    slug.endsWith("_hoe") ||
    slug.includes("fishing_rod") ||
    slug === "trident" ||
    slug === "mace" ||
    slug === "blaze_rod" ||
    slug === "stick"
  );
}

function fallbackItemTexture(slug: string): {
  url: string;
  sideUrl: string | null;
  isBlock: boolean;
  isHandheld: boolean;
} {
  if (ITEM_TEXTURES[slug]) {
    return {
      url: ITEM_TEXTURES[slug],
      sideUrl: null,
      isBlock: false,
      isHandheld: isHandheldSlug(slug),
    };
  }
  if (slug.includes("sandstone")) {
    return {
      url: BLOCK_TEXTURES.sandstoneTop,
      sideUrl: BLOCK_TEXTURES.sandstoneSide,
      isBlock: true,
      isHandheld: false,
    };
  }
  if (slug.includes("birch_plank")) {
    return { url: BLOCK_TEXTURES.birchPlanks, sideUrl: BLOCK_TEXTURES.birchPlanks, isBlock: true, isHandheld: false };
  }
  if (slug.includes("plank") || slug.includes("wood")) {
    return { url: BLOCK_TEXTURES.oakPlanks, sideUrl: BLOCK_TEXTURES.oakPlanks, isBlock: true, isHandheld: false };
  }
  if (slug.includes("obsidian")) {
    return { url: BLOCK_TEXTURES.obsidian, sideUrl: BLOCK_TEXTURES.obsidian, isBlock: true, isHandheld: false };
  }
  if (slug.includes("sword")) {
    return { url: ITEM_TEXTURES.diamond_sword, sideUrl: null, isBlock: false, isHandheld: true };
  }
  if (slug.includes("axe") || slug.includes("pickaxe") || slug.includes("shovel")) {
    return { url: ITEM_TEXTURES.diamond_axe, sideUrl: null, isBlock: false, isHandheld: true };
  }
  if (slug.includes("crossbow")) {
    return { url: ITEM_TEXTURES.crossbow, sideUrl: null, isBlock: false, isHandheld: false };
  }
  if (slug.includes("bow")) {
    return { url: ITEM_TEXTURES.bow, sideUrl: null, isBlock: false, isHandheld: false };
  }
  if (slug.includes("fishing_rod")) {
    return { url: ITEM_TEXTURES.fishing_rod, sideUrl: null, isBlock: false, isHandheld: true };
  }
  if (slug.includes("helmet")) {
    return { url: ITEM_TEXTURES.diamond_helmet, sideUrl: null, isBlock: false, isHandheld: false };
  }
  if (slug.includes("chestplate")) {
    return { url: ITEM_TEXTURES.diamond_chestplate, sideUrl: null, isBlock: false, isHandheld: false };
  }
  if (slug.includes("leggings")) {
    return { url: ITEM_TEXTURES.diamond_leggings, sideUrl: null, isBlock: false, isHandheld: false };
  }
  if (slug.includes("boots")) {
    return { url: ITEM_TEXTURES.diamond_boots, sideUrl: null, isBlock: false, isHandheld: false };
  }
  if (slug.includes("apple")) {
    return { url: ITEM_TEXTURES.golden_apple, sideUrl: null, isBlock: false, isHandheld: false };
  }
  if (slug.includes("pearl") || slug.includes("eye")) {
    return { url: ITEM_TEXTURES.ender_pearl, sideUrl: null, isBlock: false, isHandheld: false };
  }
  if (slug.includes("totem")) {
    return { url: ITEM_TEXTURES.totem_of_undying, sideUrl: null, isBlock: false, isHandheld: false };
  }
  return { url: ITEM_TEXTURES.diamond, sideUrl: null, isBlock: false, isHandheld: false };
}

const tauriItemCache = new Map<string, PreviewItemTexture | null>();
const tauriItemPending = new Map<string, Promise<PreviewItemTexture | null>>();

export function useItemPreviewVisual(target: string, item: CatalogItem | null): ResolvedItemVisual {
  const slug = normalizeItemSlug(item);
  const cacheKey = `${target}::${slug}`;
  const [, setTick] = useState(0);

  useEffect(() => {
    preloadBaseTextures();
    return subscribeTextureReady(() => setTick((t) => t + 1));
  }, []);

  useEffect(() => {
    if (!isTauri || !item || ITEM_TEXTURES[slug] || tauriItemCache.has(cacheKey)) {
      return;
    }
    let alive = true;
    let pending = tauriItemPending.get(cacheKey);
    if (!pending) {
      pending = invoke<PreviewItemTexture | null>("get_preview_item_texture", {
        target,
        itemId: item.id,
        model: item.model,
      })
        .then((res) => {
          tauriItemCache.set(cacheKey, res);
          return res;
        })
        .catch(() => {
          tauriItemCache.set(cacheKey, null);
          return null;
        });
      tauriItemPending.set(cacheKey, pending);
    }
    void pending.then(() => {
      if (alive) setTick((t) => t + 1);
    });
    return () => {
      alive = false;
    };
  }, [cacheKey, item, slug, target]);

  const remote = tauriItemCache.get(cacheKey);
  const local = fallbackItemTexture(slug);
  const textureUrl = remote?.texture ?? local.url;
  const sideUrl = remote ? remote.sideTexture : local.sideUrl;
  const isBlock = remote ? remote.isBlock : local.isBlock;
  const isHandheld = remote ? remote.isHandheld : local.isHandheld;

  return {
    slug,
    textureUrl,
    sideUrl,
    isBlock,
    isHandheld,
    decoded: getDecodedTexture(textureUrl),
    sideDecoded: getDecodedTexture(sideUrl),
  };
}

/**
 * Generates an outlined pixel buffer (padded by 1px on each side) matching custom_item.rs draw_outline.
 */
export function buildOutlinedPixelGrid(
  pixels: Uint8ClampedArray,
  width: number,
  height: number,
  outlineRgb: [number, number, number] | null,
): { width: number; height: number; pixels: Uint8ClampedArray } {
  if (!outlineRgb) {
    return { width, height, pixels };
  }
  const pw = width + 2;
  const ph = height + 2;
  const out = new Uint8ClampedArray(pw * ph * 4);

  const isOpaque = (x: number, y: number): boolean => {
    if (x < 0 || y < 0 || x >= width || y >= height) return false;
    return pixels[(y * width + x) * 4 + 3] > 16;
  };

  for (let y = 0; y < ph; y++) {
    for (let x = 0; x < pw; x++) {
      const sx = x - 1;
      const sy = y - 1;
      const dst = (y * pw + x) * 4;
      if (sx >= 0 && sy >= 0 && sx < width && sy < height) {
        const src = (sy * width + sx) * 4;
        if (pixels[src + 3] > 16) {
          out[dst] = pixels[src];
          out[dst + 1] = pixels[src + 1];
          out[dst + 2] = pixels[src + 2];
          out[dst + 3] = pixels[src + 3];
          continue;
        }
      }
      if (
        isOpaque(sx - 1, sy) ||
        isOpaque(sx + 1, sy) ||
        isOpaque(sx, sy - 1) ||
        isOpaque(sx, sy + 1)
      ) {
        out[dst] = outlineRgb[0];
        out[dst + 1] = outlineRgb[1];
        out[dst + 2] = outlineRgb[2];
        out[dst + 3] = 255;
      }
    }
  }
  return { width: pw, height: ph, pixels: out };
}

export function parseRgb(hex: string): [number, number, number] {
  const rgbMatch = /^rgb\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*\)$/i.exec(hex.trim());
  if (rgbMatch) {
    return [Number(rgbMatch[1]), Number(rgbMatch[2]), Number(rgbMatch[3])];
  }
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return [255, 255, 255];
  const raw = m[1];
  return [
    parseInt(raw.slice(0, 2), 16),
    parseInt(raw.slice(2, 4), 16),
    parseInt(raw.slice(4, 6), 16),
  ];
}

export function hslToHex(hDeg: number, s = 0.92, l = 0.6): string {
  const [r, g, b] = hslToRgb(hDeg, s, l);
  return `#${((1 << 24) + (r << 16) + (g << 8) + b).toString(16).slice(1)}`;
}

export function hslToRgb(hDeg: number, s = 0.92, l = 0.6): [number, number, number] {
  const h = (((hDeg % 360) + 360) % 360) / 60;
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs((h % 2) - 1));
  const m = l - c / 2;
  let r = 0;
  let g = 0;
  let b = 0;
  if (h < 1) [r, g, b] = [c, x, 0];
  else if (h < 2) [r, g, b] = [x, c, 0];
  else if (h < 3) [r, g, b] = [0, c, x];
  else if (h < 4) [r, g, b] = [0, x, c];
  else if (h < 5) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  return [
    Math.round((r + m) * 255),
    Math.round((g + m) * 255),
    Math.round((b + m) * 255),
  ];
}
