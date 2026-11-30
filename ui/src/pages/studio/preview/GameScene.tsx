import { useEffect, useMemo, useRef, useState } from "react";
import { useReducedMotion } from "motion/react";
import clsx from "clsx";
import { pixelsToDataUrl } from "../model";
import { MinecraftHud } from "./MinecraftHud";
import { AttackIndicator, DisabledHint } from "./parts";
import { contrastText } from "./text";
import { parseRgb, subscribeTextureReady, useItemPreviewVisual } from "./textureCache";
import type { PreviewTab, StudioPreviewState } from "./types";
import { renderMinecraftWorld, type WorldFrameAnchors } from "./worldRenderer";

export function GameScene({
  state,
  tab,
  compact = false,
}: {
  state: StudioPreviewState;
  tab: PreviewTab;
  compact?: boolean;
}) {
  const reduce = Boolean(useReducedMotion());
  const focus = tab === "all" ? null : tab;
  const containerRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  const [viewportW, setViewportW] = useState(compact ? 360 : 854);
  const [visible, setVisible] = useState(true);
  const [texVersion, setTexVersion] = useState(0);
  const [anchors, setAnchors] = useState<WorldFrameAnchors>({
    nametagPos: null,
    blockAnchor: null,
    bobberAnchor: null,
  });

  const itemVisual = useItemPreviewVisual(state.cover.target, state.item.item);
  const crosshairUrl = useMemo(() => pixelsToDataUrl(state.crosshair.pixels), [state.crosshair.pixels]);

  useEffect(() => subscribeTextureReady(() => setTexVersion((v) => v + 1)), []);

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;

    const ro = new ResizeObserver((entries) => {
      const rect = entries[0]?.contentRect;
      if (rect && rect.width > 0) setViewportW(rect.width);
    });
    ro.observe(el);

    const io = new IntersectionObserver(
      (entries) => {
        setVisible(entries[0]?.isIntersecting ?? true);
      },
      { threshold: 0.05 },
    );
    io.observe(el);

    return () => {
      ro.disconnect();
      io.disconnect();
    };
  }, []);

  const renderW = compact ? 480 : 854;
  const renderH = compact ? 270 : 480;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    if (canvas.width !== renderW || canvas.height !== renderH) {
      canvas.width = renderW;
      canvas.height = renderH;
    }

    const drawOnce = (timeSec: number) => {
      const nextAnchors = renderMinecraftWorld(
        ctx,
        renderW,
        renderH,
        state,
        tab,
        compact,
        itemVisual,
        timeSec,
      );
      setAnchors((prev) => {
        const same =
          prev.nametagPos?.[0] === nextAnchors.nametagPos?.[0] &&
          prev.nametagPos?.[1] === nextAnchors.nametagPos?.[1] &&
          prev.blockAnchor?.[0] === nextAnchors.blockAnchor?.[0] &&
          prev.blockAnchor?.[1] === nextAnchors.blockAnchor?.[1] &&
          prev.bobberAnchor?.[0] === nextAnchors.bobberAnchor?.[0] &&
          prev.bobberAnchor?.[1] === nextAnchors.bobberAnchor?.[1];
        return same ? prev : nextAnchors;
      });
    };

    if (reduce || !visible) {
      drawOnce(0.8);
      return;
    }

    let raf = 0;
    const start = performance.now();
    const tick = (now: number) => {
      const timeSec = (now - start) / 1000;
      const nextAnchors = renderMinecraftWorld(
        ctx,
        renderW,
        renderH,
        state,
        tab,
        compact,
        itemVisual,
        timeSec,
      );
      setAnchors((prev) => {
        if (!prev.nametagPos && nextAnchors.nametagPos) return nextAnchors;
        if (prev.nametagPos && !nextAnchors.nametagPos) return nextAnchors;
        if (!prev.blockAnchor && nextAnchors.blockAnchor) return nextAnchors;
        if (!prev.bobberAnchor && nextAnchors.bobberAnchor) return nextAnchors;
        return prev;
      });
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [renderW, renderH, state, tab, compact, itemVisual, reduce, visible, texVersion]);

  const showCrosshairLayer = focus === null || focus === "crosshair";
  const showCrosshair = showCrosshairLayer && state.crosshair.enabled;
  const outlineEnabled = state.outline.enabled || state.hud.rainbowOutline;
  const hudScale = Math.max(0.42, Math.min(1.62, viewportW / 540));
  const attackScale = Math.max(0.95, Math.min(1.9, viewportW / 460));

  const showNametag = (focus === null || focus === "hud" || focus === "outline") && anchors.nametagPos !== null;
  const [nameRgbR, nameRgbG, nameRgbB] = parseRgb(state.hudNameBg);

  return (
    <div ref={containerRef} className="relative h-full w-full overflow-hidden select-none">
      <canvas
        ref={canvasRef}
        width={renderW}
        height={renderH}
        className="block h-full w-full object-cover"
        aria-hidden="true"
      />

      {/* World-projected floating Minecraft player nametag */}
      {showNametag && anchors.nametagPos && (
        <div
          className={clsx(
            "pointer-events-none absolute -translate-x-1/2 -translate-y-full whitespace-nowrap px-1.5 py-[1px] font-medium transition-colors [text-shadow:1px_1px_0_rgba(0,0,0,0.45)]",
            compact ? "text-[9px]" : "text-[11px]",
            focus === "hud" && !state.hud.highlightNames && "opacity-75",
          )}
          style={{
            left: `${(anchors.nametagPos[0] / renderW) * 100}%`,
            top: `${(anchors.nametagPos[1] / renderH) * 100}%`,
            background: state.hud.highlightNames
              ? `rgba(${nameRgbR}, ${nameRgbG}, ${nameRgbB}, 0.7)`
              : "rgba(0, 0, 0, 0.28)",
            color: state.hud.highlightNames ? contrastText(state.hudNameBg) : "#ffffff",
          }}
        >
          练习人机
        </div>
      )}

      {/* Disabled hints anchored to exact 3D block / bobber */}
      {focus === "outline" && !outlineEnabled && anchors.blockAnchor && (
        <div
          className="pointer-events-none absolute -translate-x-1/2 translate-y-1.5"
          style={{
            left: `${(anchors.blockAnchor[0] / renderW) * 100}%`,
            top: `${(anchors.blockAnchor[1] / renderH) * 100}%`,
          }}
        >
          <DisabledHint />
        </div>
      )}
      {focus === "fishing" && !state.fishing.enabled && anchors.bobberAnchor && (
        <div
          className="pointer-events-none absolute -translate-x-1/2 translate-y-2.5"
          style={{
            left: `${(anchors.bobberAnchor[0] / renderW) * 100}%`,
            top: `${(anchors.bobberAnchor[1] / renderH) * 100}%`,
          }}
        >
          <DisabledHint />
        </div>
      )}

      {/* Center pixel crosshair & attack indicator */}
      {showCrosshair ? (
        <div
          className={clsx(
            "pointer-events-none absolute left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2",
            focus === "crosshair"
              ? compact
                ? "h-6 w-6"
                : "h-7 w-7"
              : compact
                ? "h-4 w-4"
                : "h-5 w-5",
          )}
        >
          <img
            src={crosshairUrl}
            alt="准星预览"
            className={clsx(
              "pixelated h-full w-full drop-shadow-[0_1px_1px_rgba(0,0,0,0.65)]",
              state.crosshair.rainbow && "preview-rainbow",
            )}
          />
          {!state.crosshair.hideAttackIndicator && <AttackIndicator scale={attackScale} />}
        </div>
      ) : (
        <div
          className={clsx(
            "pointer-events-none absolute left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2",
            compact ? "h-3.5 w-3.5" : "h-4 w-4",
            focus === "crosshair" ? "opacity-55" : "opacity-85",
          )}
        >
          <span className="absolute left-1/2 top-0 h-full w-[2px] -translate-x-1/2 bg-white/90 shadow-[0_0_1px_#000]" />
          <span className="absolute left-0 top-1/2 h-[2px] w-full -translate-y-1/2 bg-white/90 shadow-[0_0_1px_#000]" />
          {!state.crosshair.hideAttackIndicator && focus === "crosshair" && (
            <AttackIndicator scale={attackScale} />
          )}
          {focus === "crosshair" && (
            <DisabledHint className="absolute left-1/2 top-full mt-3 -translate-x-1/2" />
          )}
        </div>
      )}

      {/* Authentic Minecraft bottom HUD & ambient PvP arena overlays */}
      {focus !== "crosshair" && (
        <MinecraftHud
          state={state}
          itemVisual={itemVisual}
          tab={tab}
          compact={compact}
          hudScale={hudScale}
        />
      )}
    </div>
  );
}
