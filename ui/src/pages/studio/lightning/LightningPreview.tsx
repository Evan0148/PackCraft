import { useCallback, useEffect, useRef, useState } from "react";
import { useReducedMotion } from "motion/react";
import clsx from "clsx";
import { Camera, Moon, Sun, Zap } from "lucide-react";
import type { LightningCustomOptions } from "../../../lib/types";
import {
  CAMERA_PRESETS,
  LightningWebGLRenderer,
  type CameraPresetKey,
} from "./webglRenderer";

export function LightningPreview({
  options,
  target,
  compact = false,
  className,
}: {
  options: LightningCustomOptions;
  target: string;
  compact?: boolean;
  className?: string;
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const rendererRef = useRef<LightningWebGLRenderer | null>(null);
  const optsRef = useRef(options);
  optsRef.current = options;

  const [dayMode, setDayMode] = useState(false);
  const dayRef = useRef(dayMode);
  dayRef.current = dayMode;

  const [cameraPreset, setCameraPreset] = useState<CameraPresetKey>("angled");
  const [fps, setFps] = useState(60);
  const [webglError, setWebglError] = useState(false);
  const [dragging, setDragging] = useState(false);
  const reduce = Boolean(useReducedMotion());

  const initialPreset = CAMERA_PRESETS[0];
  const camRef = useRef({
    yaw: initialPreset.yaw,
    pitch: initialPreset.pitch,
    distance: compact ? 10.6 : initialPreset.distance,
    targetY: compact ? 0.55 : initialPreset.targetY,
    fov: initialPreset.fov,
    tYaw: initialPreset.yaw,
    tPitch: initialPreset.pitch,
    tDistance: compact ? 10.6 : initialPreset.distance,
    tTargetY: compact ? 0.55 : initialPreset.targetY,
    tFov: initialPreset.fov,
    hoverX: 0,
    hoverY: 0,
    sHoverX: 0,
    sHoverY: 0,
  });

  const dragRef = useRef<{ active: boolean; pointerId: number; lastX: number; lastY: number }>({
    active: false,
    pointerId: -1,
    lastX: 0,
    lastY: 0,
  });

  const flashRef = useRef({
    strength: 0.72,
    seed: 20261231,
    restrikeAt: 0,
  });

  const applyCameraPreset = useCallback(
    (key: CameraPresetKey) => {
      const preset = CAMERA_PRESETS.find((item) => item.key === key) ?? CAMERA_PRESETS[0];
      setCameraPreset(preset.key);
      camRef.current.tYaw = preset.yaw;
      camRef.current.tPitch = preset.pitch;
      camRef.current.tDistance = compact ? preset.distance * 0.9 : preset.distance;
      camRef.current.tTargetY = compact ? Math.max(1.0, preset.targetY - 0.35) : preset.targetY;
      camRef.current.tFov = preset.fov;
    },
    [compact],
  );

  const cycleCameraPreset = useCallback(() => {
    const idx = CAMERA_PRESETS.findIndex((item) => item.key === cameraPreset);
    const next = CAMERA_PRESETS[(idx + 1) % CAMERA_PRESETS.length];
    applyCameraPreset(next.key);
  }, [applyCameraPreset, cameraPreset]);

  const triggerFlash = useCallback(() => {
    const nextSeed = (flashRef.current.seed * 1664525 + 1013904223) >>> 0;
    flashRef.current.seed = nextSeed;
    flashRef.current.strength = 1.0;
    flashRef.current.restrikeAt = performance.now() + 115;
    rendererRef.current?.rebuildBolt(nextSeed);
  }, []);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return undefined;

    let renderer: LightningWebGLRenderer;
    try {
      renderer = new LightningWebGLRenderer(canvas);
      rendererRef.current = renderer;
      setWebglError(false);
    } catch {
      setWebglError(true);
      return undefined;
    }

    let raf = 0;
    let frameCount = 0;
    let fpsLast = performance.now();
    let lastTime = performance.now();
    let elapsed = 0;

    const tick = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.001, (now - lastTime) / 1000));
      lastTime = now;
      if (!reduce) elapsed += dt;

      // Secondary authentic MC thunderbolt re-flicker right after clicking "闪一下"
      if (flashRef.current.restrikeAt > 0 && now >= flashRef.current.restrikeAt) {
        flashRef.current.restrikeAt = 0;
        const flickSeed = (flashRef.current.seed * 1103515245 + 12345) >>> 0;
        flashRef.current.seed = flickSeed;
        flashRef.current.strength = 0.88;
        renderer.rebuildBolt(flickSeed);
      }
      flashRef.current.strength += (0.14 - flashRef.current.strength) * Math.min(1, dt * 4.2);

      // Smooth damped camera & micro hover sway
      const cam = camRef.current;
      const smooth = 1 - Math.exp(-dt * 9.5);
      cam.yaw += (cam.tYaw - cam.yaw) * smooth;
      cam.pitch += (cam.tPitch - cam.pitch) * smooth;
      cam.distance += (cam.tDistance - cam.distance) * smooth;
      cam.targetY += (cam.tTargetY - cam.targetY) * smooth;
      cam.fov += (cam.tFov - cam.fov) * smooth;

      const hoverSmooth = 1 - Math.exp(-dt * 6.0);
      cam.sHoverX += (cam.hoverX - cam.sHoverX) * hoverSmooth;
      cam.sHoverY += (cam.hoverY - cam.sHoverY) * hoverSmooth;

      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const cw = Math.max(1, canvas.clientWidth);
      const ch = Math.max(1, canvas.clientHeight);
      const pw = Math.round(cw * dpr);
      const ph = Math.round(ch * dpr);
      if (canvas.width !== pw || canvas.height !== ph) {
        canvas.width = pw;
        canvas.height = ph;
      }

      const hoverYawOffset = compact ? cam.sHoverX * 0.1 : cam.sHoverX * 0.14;
      const hoverPitchOffset = compact ? cam.sHoverY * 0.05 : cam.sHoverY * 0.07;

      renderer.render({
        width: pw,
        height: ph,
        dpr,
        time: elapsed,
        yaw: cam.yaw + hoverYawOffset,
        pitch: Math.max(-0.95, Math.min(0.45, cam.pitch + hoverPitchOffset)),
        distance: cam.distance,
        targetY: cam.targetY,
        fov: cam.fov,
        dayMode: dayRef.current,
        flash: flashRef.current.strength,
        options: optsRef.current,
      });

      frameCount += 1;
      if (now - fpsLast >= 450) {
        setFps(Math.round((frameCount * 1000) / (now - fpsLast)));
        frameCount = 0;
        fpsLast = now;
      }

      if (!reduce) {
        raf = window.requestAnimationFrame(tick);
      }
    };

    raf = window.requestAnimationFrame(tick);
    return () => {
      if (raf) window.cancelAnimationFrame(raf);
      renderer.dispose();
      rendererRef.current = null;
    };
  }, [compact, reduce]);

  // Trigger a single redraw when reduced-motion is active and options change
  useEffect(() => {
    if (!reduce || !rendererRef.current || !canvasRef.current) return;
    const canvas = canvasRef.current;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const cam = camRef.current;
    rendererRef.current.render({
      width: canvas.width || Math.max(1, Math.round(canvas.clientWidth * dpr)),
      height: canvas.height || Math.max(1, Math.round(canvas.clientHeight * dpr)),
      dpr,
      time: 1.5,
      yaw: cam.tYaw,
      pitch: cam.tPitch,
      distance: cam.tDistance,
      targetY: cam.tTargetY,
      fov: cam.tFov,
      dayMode,
      flash: 0.2,
      options,
    });
  }, [cameraPreset, dayMode, options, reduce]);

  const handlePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (compact || event.button !== 0) return;
    if ((event.target as HTMLElement).closest("button")) return;
    dragRef.current = {
      active: true,
      pointerId: event.pointerId,
      lastX: event.clientX,
      lastY: event.clientY,
    };
    setDragging(true);
    event.currentTarget.setPointerCapture(event.pointerId);
  };

  const handlePointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    if (dragRef.current.active) {
      const dx = event.clientX - dragRef.current.lastX;
      const dy = event.clientY - dragRef.current.lastY;
      dragRef.current.lastX = event.clientX;
      dragRef.current.lastY = event.clientY;
      camRef.current.tYaw -= dx * 0.0085;
      camRef.current.tPitch = Math.max(-0.88, Math.min(0.42, camRef.current.tPitch - dy * 0.0065));
      return;
    }
    camRef.current.hoverX = ((event.clientX - rect.left) / Math.max(1, rect.width)) * 2 - 1;
    camRef.current.hoverY = ((event.clientY - rect.top) / Math.max(1, rect.height)) * 2 - 1;
  };

  const handlePointerUp = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current.active) return;
    dragRef.current.active = false;
    setDragging(false);
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
  };

  const handlePointerLeave = () => {
    if (!dragRef.current.active) {
      camRef.current.hoverX = 0;
      camRef.current.hoverY = 0;
    }
  };

  const handleWheel = (event: React.WheelEvent<HTMLDivElement>) => {
    if (compact) return;
    const next = camRef.current.tDistance + event.deltaY * 0.006;
    camRef.current.tDistance = Math.max(5.8, Math.min(14.5, next));
  };

  const currentCamLabel =
    CAMERA_PRESETS.find((item) => item.key === cameraPreset)?.label ?? "斜角视角";

  return (
    <div
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={handlePointerUp}
      onPointerLeave={handlePointerLeave}
      onWheel={handleWheel}
      className={clsx(
        "relative overflow-hidden rounded-2xl border border-line bg-[#060a14] select-none",
        compact ? "h-[180px] w-full" : "h-[480px] w-full @min-[1080px]:h-[620px]",
        !compact && (dragging ? "cursor-grabbing" : "cursor-grab"),
        className,
      )}
    >
      <canvas ref={canvasRef} className="block h-full w-full" />

      {webglError && (
        <div className="absolute inset-0 flex items-center justify-center bg-[#080d1a] p-6 text-center text-[12px] text-white/75">
          当前环境不支持 WebGL 3D 预览，但仍可正常调参并导出星空闪电覆盖包。
        </div>
      )}

      {/* Top-right floating pills: camera preset, day/night, target appearance */}
      <div className="pointer-events-auto absolute right-3 top-3 flex flex-wrap items-center justify-end gap-1.5">
        {!compact && (
          <>
            <button
              type="button"
              onClick={cycleCameraPreset}
              title="切换预览视角（也可拖拽自由旋转）"
              style={{ color: "rgba(255, 255, 255, 0.94)" }}
              className="flex h-7 items-center gap-1.5 rounded-full border border-white/15 bg-black/45 px-2.5 text-[11px] font-medium backdrop-blur-md transition-colors hover:bg-black/62"
            >
              <Camera size={12} className="text-cyan-300" />
              <span>{currentCamLabel}</span>
            </button>
            <button
              type="button"
              onClick={() => setDayMode((prev) => !prev)}
              title={dayMode ? "切换夜晚预览" : "切换白天预览"}
              style={{ color: "rgba(255, 255, 255, 0.94)" }}
              className="flex h-7 items-center gap-1.5 rounded-full border border-white/15 bg-black/45 px-2.5 text-[11px] font-medium backdrop-blur-md transition-colors hover:bg-black/62"
            >
              {dayMode ? <Sun size={12} className="text-amber-300" /> : <Moon size={12} className="text-sky-200" />}
              <span>{dayMode ? "白天预览" : "夜晚预览"}</span>
            </button>
          </>
        )}
        <span className="rounded-full border border-white/15 bg-black/45 px-2.5 py-1 text-[11px] font-medium text-white/90 backdrop-blur-md">
          {target}外观
        </span>
      </div>

      {/* Bottom-left live FPS readout */}
      {!compact && (
        <div className="pointer-events-none absolute bottom-3 left-3 rounded-full border border-white/12 bg-black/45 px-2.5 py-1 font-mono text-[11px] text-white/80 backdrop-blur-md">
          {fps} fps
        </div>
      )}

      {/* Bottom-right flash trigger */}
      <button
        type="button"
        onClick={triggerFlash}
        style={{ color: "rgba(255, 255, 255, 0.95)" }}
        className={clsx(
          "absolute bottom-3 right-3 flex items-center gap-1.5 rounded-full border border-white/18 bg-black/50 font-medium backdrop-blur-md transition-all hover:bg-black/68 active:scale-95",
          compact ? "px-2.5 py-1 text-[10.5px]" : "px-3.5 py-1.5 text-[12px]",
        )}
      >
        <Zap size={compact ? 11 : 13} className="text-cyan-300" />
        闪一下
      </button>
    </div>
  );
}
