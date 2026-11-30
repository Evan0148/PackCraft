import { useEffect, useRef, type CSSProperties } from "react";
import clsx from "clsx";
import { BLOCK_TEXTURES, HUD_SPRITES, ITEM_TEXTURES, PVP_HUD_BADGES } from "./mcAssets";
import {
  buildOutlinedPixelGrid,
  hslToRgb,
  parseRgb,
  type ResolvedItemVisual,
} from "./textureCache";
import type { PreviewTab, StudioPreviewState } from "./types";

function SpriteStack({
  bg,
  fg,
  count = 10,
  overlap = -1,
}: {
  bg: string;
  fg: string;
  count?: number;
  overlap?: number;
}) {
  return (
    <div className="flex items-center">
      {Array.from({ length: count }, (_, idx) => (
        <span
          key={idx}
          className="relative inline-block h-[9px] w-[9px] flex-none"
          style={{ marginLeft: idx === 0 ? 0 : overlap }}
        >
          <img src={bg} alt="" className="pixelated absolute inset-0 h-full w-full" />
          <img src={fg} alt="" className="pixelated absolute inset-0 h-full w-full" />
        </span>
      ))}
    </div>
  );
}

function OutlinedSlotSprite({
  visual,
  outlineColor,
  outlineRainbow,
  size = 16,
}: {
  visual: ResolvedItemVisual;
  outlineColor: string;
  outlineRainbow: boolean;
  size?: number;
}) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    const dec = visual.decoded;
    if (!canvas || !dec) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const drawFrame = (rgb: [number, number, number]) => {
      const grid = buildOutlinedPixelGrid(dec.pixels, dec.width, dec.height, rgb);
      canvas.width = grid.width;
      canvas.height = grid.height;
      const imgData = new ImageData(new Uint8ClampedArray(grid.pixels), grid.width, grid.height);
      ctx.putImageData(imgData, 0, 0);
    };

    if (!outlineRainbow) {
      drawFrame(parseRgb(outlineColor));
      return;
    }

    let raf = 0;
    const start = performance.now();
    const loop = (now: number) => {
      const step = Math.floor((((now - start) / 1000) * 8) % 24) * 15;
      drawFrame(hslToRgb(step, 0.95, 0.58));
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(raf);
  }, [visual.decoded, outlineColor, outlineRainbow]);

  if (!visual.decoded) {
    return <img src={visual.textureUrl} alt="" width={size} height={size} className="pixelated" />;
  }

  return (
    <canvas
      ref={canvasRef}
      style={{ width: size + 2, height: size + 2 }}
      className="pixelated block flex-none"
      aria-hidden="true"
    />
  );
}

function HotbarSlotContent({
  url,
  size = 16,
  durabilityRatio,
  stackCount,
  badges,
  glint,
  glintColor,
  glintRainbow,
  dimmed,
}: {
  url: string;
  size?: number;
  durabilityRatio?: number;
  stackCount?: number;
  badges?: Array<{ src: string; offsetX?: number; offsetY?: number }>;
  glint?: boolean;
  glintColor?: string;
  glintRainbow?: boolean;
  dimmed?: boolean;
}) {
  return (
    <span className={clsx("relative flex items-center justify-center", dimmed && "opacity-45")}>
      <span className="relative inline-block" style={{ width: size, height: size }}>
        <img src={url} alt="" className="pixelated block h-full w-full" />
        {glint && (
          <span
            className={clsx("preview-glint absolute inset-0", glintRainbow && "preview-rainbow")}
            style={
              {
                "--glint-color": glintColor ?? "#8040cc",
                maskImage: `url(${url})`,
                WebkitMaskImage: `url(${url})`,
                maskSize: "100% 100%",
                WebkitMaskSize: "100% 100%",
              } as CSSProperties
            }
          />
        )}
        {badges?.map((badge, idx) => (
          <img
            key={idx}
            src={badge.src}
            alt=""
            className="pixelated pointer-events-none absolute inset-0 h-full w-full drop-shadow-[0_1px_0_rgba(0,0,0,0.85)]"
            style={
              badge.offsetY || badge.offsetX
                ? { transform: `translate(${badge.offsetX ?? 0}px, ${badge.offsetY ?? 0}px)` }
                : undefined
            }
          />
        ))}
      </span>
      {durabilityRatio !== undefined && (
        <span className="pointer-events-none absolute -bottom-[1px] left-[1px] right-[1px] h-[2px] bg-black">
          <span
            className="block h-[1px]"
            style={{
              width: `${Math.round(durabilityRatio * 100)}%`,
              background: durabilityRatio > 0.5 ? "#3ee42b" : durabilityRatio > 0.25 ? "#e6d82b" : "#e4362b",
            }}
          />
        </span>
      )}
      {stackCount !== undefined && (
        <span className="pointer-events-none absolute -bottom-[2px] -right-[2px] font-mono text-[8px] font-bold leading-none text-white [text-shadow:1px_1px_0_#3f3f3f]">
          {stackCount}
        </span>
      )}
    </span>
  );
}

export function MinecraftHud({
  state,
  itemVisual,
  tab,
  compact,
  hudScale,
}: {
  state: StudioPreviewState;
  itemVisual: ResolvedItemVisual;
  tab: PreviewTab;
  compact: boolean;
  hudScale: number;
}) {
  const guiScale = Math.min(1.55, Math.max(0.55, state.item.guiScale));
  const itemName = state.item.rename.trim() || state.item.item?.chinese || "铁剑";
  const enchantText = state.hud.sharpness ? "锋利 V" : "锋利 I";
  const focus = tab === "all" ? null : tab;

  const isSword = itemVisual.slug.endsWith("_sword");
  const isGoldenSword = itemVisual.slug === "golden_sword";
  const isBow = itemVisual.slug.includes("bow");
  const isArmor = /helmet|chestplate|leggings|boots/.test(itemVisual.slug);

  const slot1Badges: Array<{ src: string; offsetX?: number; offsetY?: number }> = [];
  if (isSword && state.hud.sharpness) slot1Badges.push({ src: PVP_HUD_BADGES.sharp5 });
  if (isGoldenSword && state.hud.goldenDurability) {
    slot1Badges.push({ src: PVP_HUD_BADGES.dur28, offsetX: 1, offsetY: state.hud.sharpness ? 8 : 0 });
  }
  if (isBow && state.hud.bowEnchantments) {
    slot1Badges.push({ src: PVP_HUD_BADGES.bowPower4 }, { src: PVP_HUD_BADGES.bowFlame });
  }
  if (isArmor && state.hud.armorProtection) slot1Badges.push({ src: PVP_HUD_BADGES.armorProt4 });

  const goldenBadges: Array<{ src: string; offsetX?: number; offsetY?: number }> = [];
  if (state.hud.sharpness) goldenBadges.push({ src: PVP_HUD_BADGES.sharp5 });
  if (state.hud.goldenDurability) {
    goldenBadges.push({ src: PVP_HUD_BADGES.dur28, offsetX: 1, offsetY: state.hud.sharpness ? 8 : 0 });
  }

  const showTooltip = focus === null || focus === "hud" || focus === "item";
  const showAmbientPvp = !compact && (focus === null || focus === "hud");

  return (
    <>
      {showAmbientPvp && (
        <>
          {/* Top-left FPS & armor status badge (matching reference screenshot) */}
          <div className="pointer-events-none absolute left-2.5 top-2.5 hidden items-center gap-1.5 sm:flex">
            <div className="flex h-6 w-6 items-center justify-center bg-black/45 p-0.5">
              <img src={ITEM_TEXTURES.diamond_chestplate} alt="" className="pixelated h-4 w-4" />
            </div>
            <div className="bg-black/45 px-1.5 py-0.5 font-mono text-[10px] font-medium leading-tight text-white [text-shadow:1px_1px_0_#000]">
              1770 FPS
            </div>
          </div>

          {/* Left edge armor/weapon durability HUD (matching reference screenshot) */}
          <div className="pointer-events-none absolute left-2.5 top-[20%] hidden flex-col gap-0.5 md:flex">
            {[
              [ITEM_TEXTURES.diamond_sword, "250"],
              [ITEM_TEXTURES.diamond_helmet, "165"],
              [ITEM_TEXTURES.diamond_chestplate, "240"],
              [ITEM_TEXTURES.diamond_leggings, "225"],
              [ITEM_TEXTURES.diamond_boots, "195"],
            ].map(([icon, val], idx) => (
              <div key={idx} className="flex items-center gap-1">
                <img src={icon} alt="" className="pixelated h-3.5 w-3.5" />
                <span className="font-mono text-[9px] text-white [text-shadow:1px_1px_0_#000]">{val}</span>
              </div>
            ))}
          </div>

          {/* Right edge arena scoreboard (matching reference screenshot) */}
          <div className="pointer-events-none absolute right-2.5 top-[25%] hidden w-[132px] bg-black/42 px-2 py-1.5 text-[9.5px] leading-[1.35] text-white md:block [text-shadow:1px_1px_0_#000]">
            <div className="text-center font-bold text-[#55ffff]">竞技场</div>
            <div className="mt-0.5 text-[#aaaaaa]">26/11/30</div>
            <div className="mt-1">
              回合 <span className="text-[#55ff55]">1</span>
            </div>
            <div className="text-[#ffff55]">(0 - 0)</div>
            <div className="mt-1 truncate">
              模式: <span className="text-[#ffff55]">Single</span>
            </div>
            <div className="truncate">
              对手: <span className="text-[#55ff55]">练习人机</span>
            </div>
            <div className="mt-1 text-right font-semibold text-[#ff55ff]">布吉岛</div>
          </div>

          {/* Bottom-left classic Minecraft chat strip (above offhand/corner area) */}
          <div className="pointer-events-none absolute bottom-[18%] left-2.5 hidden max-w-[220px] bg-black/40 px-2 py-1 text-[9.5px] leading-[1.4] text-white lg:block [text-shadow:1px_1px_0_#000]">
            <div className="truncate">
              <span className="text-[#55ff55]">✓</span>{" "}
              <span className="text-[#aaaaaa]">正在为您匹配可用的竞技场...</span>
            </div>
            <div className="truncate">
              <span className="text-[#ffaa00]">对战</span>{" "}
              <span className="text-white">与</span>{" "}
              <span className="text-[#55ff55]">练习人机</span>{" "}
              <span className="text-white">决出胜负!</span>
            </div>
          </div>
        </>
      )}

      {/* Bottom-center authentic Minecraft HUD stack */}
      <div className="pointer-events-none absolute bottom-[1.5%] left-1/2 -translate-x-1/2">
        <div
          className="flex flex-col items-center"
          style={{
            width: 182,
            transform: `scale(${hudScale})`,
            transformOrigin: "bottom center",
          }}
        >
          {/* Held item tooltip (previews clearTooltips + item rename + sharpness) */}
          {showTooltip && (
            <div
              className="mb-[4px] border border-black/80 shadow-[0_2px_4px_rgba(0,0,0,0.4)] transition-colors duration-150"
              style={{
                background: state.hud.clearTooltips ? "transparent" : "rgba(16, 0, 16, 0.92)",
              }}
            >
              <div className="border-x border-t border-[#5000ff]/80 border-b border-b-[#28007f]/85 px-2 py-[2px] text-center">
                <div className="whitespace-nowrap text-[8px] font-medium leading-tight text-white [text-shadow:1px_1px_0_#3f3f3f]">
                  {itemName}
                </div>
                <div
                  className={clsx(
                    "whitespace-nowrap text-[7px] leading-tight [text-shadow:1px_1px_0_#2b2b2b]",
                    state.hud.sharpness ? "text-[#55ffff]" : "text-[#aaaaaa]",
                  )}
                >
                  {enchantText}
                </div>
              </div>
            </div>
          )}

          {/* Armor + Hearts (left) & Hunger (right) */}
          <div className="flex w-full items-end justify-between">
            <div className="flex flex-col gap-[1px]">
              <SpriteStack bg={HUD_SPRITES.armorBg} fg={HUD_SPRITES.armorFull} />
              <div className="flex items-center">
                {Array.from({ length: 10 }, (_, idx) => (
                  <span
                    key={idx}
                    className="relative inline-block h-[9px] w-[9px] flex-none"
                    style={{ marginLeft: idx === 0 ? 0 : -1 }}
                  >
                    <img src={HUD_SPRITES.heartBg} alt="" className="pixelated absolute inset-0 h-full w-full" />
                    <img
                      src={idx === 9 ? HUD_SPRITES.heartHalf : HUD_SPRITES.heartFull}
                      alt=""
                      className="pixelated absolute inset-0 h-full w-full"
                    />
                  </span>
                ))}
              </div>
            </div>

            <SpriteStack bg={HUD_SPRITES.hungerBg} fg={HUD_SPRITES.hungerFull} />
          </div>

          {/* Segmented XP bar & centered level */}
          <div className="relative mt-[2px] h-[5px] w-[182px]">
            <img src={HUD_SPRITES.xpBg} alt="" className="pixelated absolute inset-0 h-full w-full" />
            <div className="absolute inset-y-0 left-0 w-[64%] overflow-hidden">
              <img
                src={HUD_SPRITES.xpProgress}
                alt=""
                className="pixelated h-[5px] w-[182px] max-w-none"
              />
            </div>
            <span
              className="absolute -top-[5px] left-1/2 -translate-x-1/2 font-mono text-[8px] font-bold leading-none text-[#80ff20]"
              style={{
                textShadow: "-1px 0 #000, 1px 0 #000, 0 -1px #000, 0 1px #000",
              }}
            >
              12
            </span>
          </div>

          {/* 9-slot authentic Minecraft hotbar */}
          <div className="relative mt-[2px] flex h-[22px] w-[182px] border border-[#1a1a1a]/90 bg-[#1e1e1e]/55 p-[1px] shadow-[inset_0_1px_0_rgba(255,255,255,0.18)]">
            {Array.from({ length: 9 }, (_, slotIdx) => {
              const selected = slotIdx === 0;
              return (
                <div
                  key={slotIdx}
                  className="relative flex h-[20px] w-[20px] flex-none items-center justify-center border-r border-black/45 bg-black/35 last:border-r-0"
                  style={{
                    boxShadow: "inset 1px 1px 0 rgba(255,255,255,0.12), inset -1px -1px 0 rgba(0,0,0,0.35)",
                  }}
                >
                  {selected && (
                    <span
                      className="pointer-events-none absolute -inset-[2px] z-20 border-[2px] border-[#e8e8e8] shadow-[0_0_0_1px_rgba(0,0,0,0.75)]"
                      aria-hidden="true"
                    />
                  )}

                  {slotIdx === 0 && (
                    <span
                      className="relative z-10 flex items-center justify-center"
                      style={{ transform: `scale(${guiScale})` }}
                    >
                      {state.item.outline ? (
                        <span className="relative inline-flex items-center justify-center">
                          <OutlinedSlotSprite
                            visual={itemVisual}
                            outlineColor={state.item.outlineColor}
                            outlineRainbow={state.item.outlineRainbow}
                            size={16}
                          />
                          {state.glint.enabled && (
                            <span
                              className={clsx(
                                "preview-glint absolute inset-[1px]",
                                state.glint.rainbow && "preview-rainbow",
                              )}
                              style={
                                {
                                  "--glint-color": state.glint.color,
                                  maskImage: `url(${itemVisual.textureUrl})`,
                                  WebkitMaskImage: `url(${itemVisual.textureUrl})`,
                                  maskSize: "100% 100%",
                                  WebkitMaskSize: "100% 100%",
                                } as CSSProperties
                              }
                            />
                          )}
                          {slot1Badges.map((badge, idx) => (
                            <img
                              key={idx}
                              src={badge.src}
                              alt=""
                              className="pixelated pointer-events-none absolute inset-[1px] h-[16px] w-[16px] drop-shadow-[0_1px_0_rgba(0,0,0,0.85)]"
                              style={
                                badge.offsetY || badge.offsetX
                                  ? { transform: `translate(${badge.offsetX ?? 0}px, ${badge.offsetY ?? 0}px)` }
                                  : undefined
                              }
                            />
                          ))}
                        </span>
                      ) : (
                        <HotbarSlotContent
                          url={itemVisual.textureUrl}
                          durabilityRatio={isSword || isBow || isArmor ? 0.87 : undefined}
                          badges={slot1Badges}
                          glint={state.glint.enabled}
                          glintColor={state.glint.color}
                          glintRainbow={state.glint.rainbow}
                        />
                      )}
                    </span>
                  )}

                  {slotIdx === 1 && (
                    <HotbarSlotContent
                      url={ITEM_TEXTURES.golden_sword}
                      durabilityRatio={0.76}
                      badges={goldenBadges}
                    />
                  )}
                  {slotIdx === 2 && (
                    <HotbarSlotContent
                      url={state.fishing.enabled ? ITEM_TEXTURES.fishing_rod_cast : ITEM_TEXTURES.fishing_rod}
                    />
                  )}
                  {slotIdx === 3 && (
                    <HotbarSlotContent
                      url={ITEM_TEXTURES.bow}
                      badges={
                        state.hud.bowEnchantments
                          ? [{ src: PVP_HUD_BADGES.bowPower4 }, { src: PVP_HUD_BADGES.bowFlame }]
                          : undefined
                      }
                      glint={state.hud.bowEnchantments}
                      glintColor="#8040cc"
                    />
                  )}
                  {slotIdx === 4 && (
                    <HotbarSlotContent
                      url={ITEM_TEXTURES.diamond_chestplate}
                      durabilityRatio={0.92}
                      badges={state.hud.armorProtection ? [{ src: PVP_HUD_BADGES.armorProt4 }] : undefined}
                    />
                  )}
                  {slotIdx === 5 && <HotbarSlotContent url={ITEM_TEXTURES.ender_pearl} stackCount={16} />}
                  {slotIdx === 6 && <HotbarSlotContent url={ITEM_TEXTURES.golden_apple} stackCount={6} />}
                  {slotIdx === 7 && <HotbarSlotContent url={BLOCK_TEXTURES.sandstoneTop} stackCount={64} />}
                  {slotIdx === 8 && <HotbarSlotContent url={ITEM_TEXTURES.arrow} stackCount={64} />}
                </div>
              );
            })}
          </div>
        </div>
      </div>
    </>
  );
}
