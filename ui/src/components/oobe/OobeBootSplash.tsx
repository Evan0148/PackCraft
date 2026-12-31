import { useEffect, useState } from "react";
import { useReducedMotion } from "motion/react";

const BOOT_SPARKS: Array<{ sx: string; sy: string; sd: string; size: number; color: string }> = [
  { sx: "-72px", sy: "-56px", sd: "0.32s", size: 5, color: "var(--accent)" },
  { sx: "76px", sy: "-48px", sd: "0.38s", size: 4, color: "var(--accent-2)" },
  { sx: "-84px", sy: "22px", sd: "0.46s", size: 4, color: "var(--accent-2)" },
  { sx: "82px", sy: "34px", sd: "0.42s", size: 5, color: "var(--accent)" },
  { sx: "-42px", sy: "-82px", sd: "0.52s", size: 3, color: "var(--accent-3)" },
  { sx: "48px", sy: "76px", sd: "0.56s", size: 3, color: "var(--accent)" },
  { sx: "-52px", sy: "70px", sd: "0.60s", size: 4, color: "var(--accent-3)" },
  { sx: "58px", sy: "-78px", sd: "0.50s", size: 3, color: "var(--accent-2)" },
];

const TELEMETRY_STEPS = [
  "初始化 Rust 原生引擎",
  "载入 1.6.1 – 26.4 资源包管线",
  "工作台已就绪",
];

export function OobeBootSplash({
  version,
  onDone,
}: {
  version: string | null;
  onDone: () => void;
}) {
  const reduce = Boolean(useReducedMotion());
  const [phaseIdx, setPhaseIdx] = useState(0);

  useEffect(() => {
    if (reduce) {
      setPhaseIdx(2);
      const t = window.setTimeout(onDone, 520);
      return () => window.clearTimeout(t);
    }
    const t1 = window.setTimeout(() => setPhaseIdx(1), 950);
    const t2 = window.setTimeout(() => setPhaseIdx(2), 1780);
    const t3 = window.setTimeout(onDone, 2550);
    return () => {
      window.clearTimeout(t1);
      window.clearTimeout(t2);
      window.clearTimeout(t3);
    };
  }, [onDone, reduce]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Enter" || event.key === " " || event.key === "Escape") {
        event.preventDefault();
        onDone();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onDone]);

  return (
    <div
      onClick={onDone}
      role="presentation"
      className="relative flex h-full w-full cursor-pointer flex-col items-center justify-center px-6 select-none"
    >
      {/* Center kinetic emblem stage */}
      <div className="relative flex h-[220px] w-[220px] items-center justify-center">
        {/* Soft optical halo */}
        <div
          className="oobe-halo-bloom pointer-events-none absolute inset-4 rounded-full"
          style={{
            background:
              "radial-gradient(circle, color-mix(in srgb, var(--accent) 32%, transparent) 0%, color-mix(in srgb, var(--accent-2) 14%, transparent) 46%, transparent 72%)",
            filter: "blur(12px)",
          }}
        />

        {/* Outer precision HUD reticle ring */}
        <svg
          className="oobe-reticle-outer pointer-events-none absolute inset-0 h-full w-full"
          viewBox="0 0 220 220"
          fill="none"
          aria-hidden
        >
          <circle
            cx="110"
            cy="110"
            r="102"
            stroke="var(--line-strong)"
            strokeWidth="1"
            strokeDasharray="4 6"
          />
          <circle
            cx="110"
            cy="110"
            r="94"
            stroke="var(--accent)"
            strokeOpacity="0.34"
            strokeWidth="1.2"
            strokeDasharray="36 112"
            strokeLinecap="round"
          />
          <line x1="110" y1="3" x2="110" y2="12" stroke="var(--accent)" strokeOpacity="0.7" strokeWidth="1.5" />
          <line x1="110" y1="208" x2="110" y2="217" stroke="var(--accent)" strokeOpacity="0.7" strokeWidth="1.5" />
          <line x1="3" y1="110" x2="12" y2="110" stroke="var(--accent-2)" strokeOpacity="0.65" strokeWidth="1.5" />
          <line x1="208" y1="110" x2="217" y2="110" stroke="var(--accent-2)" strokeOpacity="0.65" strokeWidth="1.5" />
        </svg>

        {/* Inner counter-rotating orbit ring */}
        <svg
          className="oobe-reticle-inner pointer-events-none absolute inset-5 h-[180px] w-[180px]"
          viewBox="0 0 180 180"
          fill="none"
          aria-hidden
        >
          <circle
            cx="90"
            cy="90"
            r="74"
            stroke="var(--accent-2)"
            strokeOpacity="0.4"
            strokeWidth="1"
            strokeDasharray="24 58 6 58"
            strokeLinecap="round"
          />
          <circle
            cx="90"
            cy="16"
            r="2.4"
            fill="var(--accent)"
          />
          <circle
            cx="90"
            cy="164"
            r="2"
            fill="var(--accent-2)"
          />
        </svg>

        {/* Minecraft pixel sparks radiating outward */}
        {BOOT_SPARKS.map((spark, index) => (
          <span
            key={index}
            aria-hidden
            className="oobe-spark pointer-events-none absolute rounded-[1.5px]"
            style={
              {
                width: spark.size,
                height: spark.size,
                background: spark.color,
                boxShadow: `0 0 10px ${spark.color}`,
                "--sx": spark.sx,
                "--sy": spark.sy,
                "--sd": spark.sd,
              } as React.CSSProperties
            }
          />
        ))}

        {/* Glass monolith holding the PackCraft Command Block appicon */}
        <div className="oobe-emblem-enter relative flex h-[108px] w-[108px] items-center justify-center overflow-hidden rounded-[28px] border border-line-strong bg-surface-solid/80 shadow-[0_28px_70px_-18px_rgba(0,0,0,0.65),inset_0_1px_0_rgba(255,255,255,0.16)] backdrop-blur-xl">
          <div
            className="pointer-events-none absolute inset-0"
            style={{
              background:
                "linear-gradient(145deg, color-mix(in srgb, var(--accent) 16%, transparent) 0%, transparent 52%, color-mix(in srgb, var(--accent-2) 14%, transparent) 100%)",
            }}
          />
          <img
            src="/appicon.png"
            alt="PackCraft"
            draggable={false}
            className="relative z-10 h-[72px] w-[72px] object-contain drop-shadow-[0_10px_20px_rgba(0,0,0,0.45)]"
          />
          {/* Specular diagonal sheen */}
          <span
            aria-hidden
            className="oobe-sheen-sweep pointer-events-none absolute inset-y-0 left-0 z-20 w-[44%]"
            style={{
              background:
                "linear-gradient(90deg, transparent 0%, rgba(255,255,255,0.42) 50%, transparent 100%)",
            }}
          />
        </div>
      </div>

      {/* Editorial Brand Reveal */}
      <div className="mt-4 flex flex-col items-center text-center">
        <div className="overflow-hidden py-1">
          <h1 className="oobe-title-clip text-gradient text-[42px] font-bold leading-none tracking-[-0.04em] sm:text-[48px]">
            PackCraft
          </h1>
        </div>

        <div className="oobe-subtitle-enter mt-2.5 flex items-center gap-2.5 text-[11px] font-semibold uppercase tracking-[0.28em] text-muted">
          <span>Migration Workbench</span>
          {version && (
            <>
              <span className="h-1 w-1 rounded-full bg-accent" />
              <span className="mono text-accent">v{version}</span>
            </>
          )}
        </div>

        {/* Hairline laser divider */}
        <div
          className="oobe-rule-enter mt-6 h-px w-[240px]"
          style={{
            background:
              "linear-gradient(90deg, transparent 0%, color-mix(in srgb, var(--accent) 65%, transparent) 50%, transparent 100%)",
          }}
        />

        {/* Telemetry progress bar */}
        <div className="oobe-telemetry-enter mt-5 flex w-[260px] flex-col items-center gap-2.5">
          <div className="relative h-[3px] w-full overflow-hidden rounded-full bg-surface-3">
            <div
              className="oobe-beam-fill h-full w-full rounded-full"
              style={{
                background:
                  "linear-gradient(90deg, var(--accent-deep) 0%, var(--accent) 55%, var(--accent-2) 100%)",
                boxShadow: "0 0 12px var(--accent)",
              }}
            />
          </div>
          <div className="flex items-center gap-2 text-[11.5px] text-faint">
            <span className="h-1.5 w-1.5 rounded-full bg-accent shadow-[0_0_8px_var(--accent)]" />
            <span>{TELEMETRY_STEPS[phaseIdx]}</span>
          </div>
        </div>
      </div>

      {/* Subtle skip hint */}
      <button
        type="button"
        onClick={(event) => {
          event.stopPropagation();
          onDone();
        }}
        className="oobe-chip absolute bottom-7 right-7 rounded-full border border-line bg-surface/75 px-3.5 py-1.5 text-[11.5px] text-muted backdrop-blur-md hover:border-line-strong hover:text-ink"
      >
        跳过开场动画
      </button>
    </div>
  );
}
