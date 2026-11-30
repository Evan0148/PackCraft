import clsx from "clsx";
import { BLOCK_TEXTURES, HUD_SPRITES } from "./mcAssets";
import { MinecraftText } from "./text";
import type { StudioPreviewState } from "./types";

export function DisabledHint({ className }: { className?: string }) {
  return (
    <span
      className={clsx(
        "whitespace-nowrap border border-[#555555] bg-black/75 px-1.5 py-0.5 text-[9px] font-medium text-[#cccccc] [text-shadow:1px_1px_0_#000]",
        className,
      )}
    >
      未启用
    </span>
  );
}

export function AttackIndicator({ scale = 1.5 }: { scale?: number }) {
  const w = Math.round(16 * scale);
  const h = Math.round(4 * scale);
  return (
    <div
      className="pointer-events-none absolute left-1/2 top-full mt-1.5 -translate-x-1/2"
      style={{ width: w, height: h }}
      aria-hidden="true"
    >
      <img src={HUD_SPRITES.attackBg} alt="" className="pixelated absolute inset-0 h-full w-full" />
      <div className="absolute inset-y-0 left-0 w-[78%] overflow-hidden">
        <img
          src={HUD_SPRITES.attackProgress}
          alt=""
          className="pixelated h-full max-w-none"
          style={{ width: w, height: h }}
        />
      </div>
    </div>
  );
}

export function CoverView({ state, compact = false }: { state: StudioPreviewState; compact?: boolean }) {
  return (
    <div className="relative flex h-full w-full flex-col justify-between overflow-hidden bg-[#140e0a]">
      {/* Classic Minecraft darkened dirt options background */}
      <div
        className="pixelated absolute inset-0 opacity-45"
        style={{
          backgroundImage: `url(${BLOCK_TEXTURES.dirt})`,
          backgroundSize: compact ? "28px 28px" : "48px 48px",
          filter: "brightness(0.45)",
        }}
      />
      <div className="absolute inset-0 bg-gradient-to-b from-black/55 via-black/25 to-black/65" />

      {!compact && (
        <div className="relative z-10 flex items-center justify-center border-b border-black/80 bg-black/45 px-4 py-2">
          <span className="text-[13px] font-medium text-white [text-shadow:1px_1px_0_#000]">
            选择资源包
          </span>
        </div>
      )}

      {/* Selected Resource Pack entry row */}
      <div className={clsx("relative z-10 flex flex-1 items-center justify-center", compact ? "p-2" : "px-4 py-3")}>
        <div
          className={clsx(
            "flex w-full max-w-[490px] items-center border border-[#a0a0a0]/85 bg-black/65 shadow-[inset_0_0_0_1px_rgba(0,0,0,0.9)]",
            compact ? "gap-2 p-1.5" : "gap-3 p-3.5",
          )}
        >
          <div
            className={clsx(
              "relative flex-none overflow-hidden border border-white/20 bg-[#1a1a1a]",
              compact ? "h-9 w-9" : "h-16 w-16",
            )}
          >
            <img
              src={state.cover.icon || BLOCK_TEXTURES.oakPlanks}
              alt="资源包封面"
              className="pixelated h-full w-full object-cover"
            />
            <div className="absolute inset-0 flex items-center justify-center bg-black/25">
              <span className={clsx("text-white/90 [text-shadow:1px_1px_0_#000]", compact ? "text-[10px]" : "text-[14px]")}>
                ▶
              </span>
            </div>
          </div>

          <div className="min-w-0 flex-1">
            <div className="flex items-baseline justify-between gap-1.5">
              <span
                className={clsx(
                  "truncate font-semibold text-white [text-shadow:1px_1px_0_#000]",
                  compact ? "text-[10px]" : "text-[14px]",
                )}
              >
                PackCraft 覆盖包
              </span>
              <span
                className={clsx(
                  "flex-none font-mono text-[#55ffff] [text-shadow:1px_1px_0_#000]",
                  compact ? "text-[8.5px]" : "text-[10px]",
                )}
              >
                {state.cover.target}
              </span>
            </div>
            <div
              className={clsx(
                "mt-0.5 break-words leading-snug text-[#aaaaaa] [text-shadow:1px_1px_0_#000]",
                compact ? "truncate text-[9px]" : "text-[12px]",
              )}
            >
              <MinecraftText value={state.cover.description || "§7尚未填写包简介"} />
            </div>
          </div>
        </div>
      </div>

      {!compact && (
        <div className="relative z-10 flex items-center justify-center gap-3 border-t border-black/80 bg-black/50 px-4 py-2">
          <span className="border border-black bg-[#6f6f6f] px-5 py-1 text-[11px] text-white shadow-[inset_1px_1px_0_#a8a8a8,inset_-1px_-2px_0_#4a4a4a] [text-shadow:1px_1px_0_#3f3f3f]">
            完成
          </span>
        </div>
      )}
    </div>
  );
}
