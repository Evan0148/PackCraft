import { useCallback, useEffect, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import clsx from "clsx";
import {
  ArrowLeft,
  ArrowRight,
  Check,
  Crosshair,
  FolderOpen,
  Maximize2,
  Minus,
  Music2,
  RotateCcw,
  Sparkles,
  Split,
  X,
  Zap,
} from "lucide-react";
import { invoke, toJobFailure, windowControl } from "../../lib/bridge";
import { normalizePath } from "../../lib/format";
import type { PageKey } from "../../lib/nav";
import type { Settings } from "../../lib/types";
import { useApp } from "../../store/app";
import { VersionPicker } from "../VersionPicker";
import { Badge, Button, Field, Input, Switch } from "../ui";
import { OobeBootSplash } from "./OobeBootSplash";
import "./oobe.css";

const EASE_OUT: [number, number, number, number] = [0.23, 1, 0.32, 1];

const STEP_LABELS = ["欢迎", "外观", "默认工作区", "准备就绪"] as const;

const CAPABILITIES = [
  {
    icon: Sparkles,
    title: "双向版本迁移",
    tag: "1.6.1 ↔ 26.4",
    desc: "OptiFine CIT、1.21.4+ items、核心着色器与旧版图集自动重构。",
    accent: "var(--accent)",
  },
  {
    icon: Crosshair,
    title: "覆盖包工坊",
    tag: "HUD · 星空闪电",
    desc: "15×15 准星画布、7 项 PVP HUD、单物品描边与 3D 星空闪电调参。",
    accent: "var(--accent-2)",
  },
  {
    icon: Split,
    title: "分离覆盖包",
    tag: "多合一拆解",
    desc: "一键拆离准星、天空、字体、音效与方块贴图，支持按张筛选。",
    accent: "var(--accent-3)",
  },
  {
    icon: Music2,
    title: "音效包工坊",
    tag: "OGG 自动转码",
    desc: "拖入音频批量转为 Minecraft 标准 OGG 并生成 sounds.json。",
    accent: "var(--warn)",
  },
] as const;

const THEME_CARDS: Array<{
  value: Settings["theme"];
  title: string;
  subtitle: string;
  badge?: string;
}> = [
  {
    value: "Dark",
    title: "深色曜石",
    subtitle: "低眩光暗场面板与祖母绿微光，长时间调参更舒适。",
    badge: "推荐",
  },
  {
    value: "Light",
    title: "浅色云纸",
    subtitle: "清爽通透的日间高对比卡片，清晰利落。",
  },
  {
    value: "",
    title: "跟随系统",
    subtitle: "自动同步 Windows 浅色 / 深色外观模式。",
  },
];

const QUICK_VERSIONS = [
  { id: "1.21.11", note: "推荐" },
  { id: "1.21.10", note: "1.21" },
  { id: "1.20.1", note: "热门" },
  { id: "1.8.9", note: "经典 PVP" },
  { id: "26.1", note: "新版" },
];

const LAUNCH_DESTINATIONS: Array<{
  key: PageKey;
  icon: typeof Sparkles;
  title: string;
  hint: string;
}> = [
  { key: "convert", icon: Sparkles, title: "转换材质包", hint: "跨版本迁移单个包" },
  { key: "studio", icon: Crosshair, title: "覆盖包工坊", hint: "准星、HUD 与星空闪电" },
  { key: "split", icon: Split, title: "分离覆盖包", hint: "拆出单一功能与方块贴图" },
  { key: "sound", icon: Music2, title: "音效包工坊", hint: "制作 OGG 音效覆盖包" },
];

function ThemeMiniPreview({ mode }: { mode: Settings["theme"] }) {
  const renderPane = (dark: boolean) => {
    const bg = dark ? "#080a0f" : "#eef1f6";
    const sidebar = dark ? "#0d1018" : "#f7f9fc";
    const card = dark ? "#131722" : "#ffffff";
    const line = dark ? "rgba(255,255,255,0.09)" : "#e3e6ed";
    const muted = dark ? "rgba(255,255,255,0.18)" : "#cfd5e0";
    const accent = dark ? "#3de8a8" : "#0e9f6e";

    return (
      <div className="flex h-full w-full overflow-hidden" style={{ background: bg }}>
        <div
          className="flex w-[30%] flex-col gap-1.5 border-r p-2"
          style={{ background: sidebar, borderColor: line }}
        >
          <div className="flex items-center gap-1">
            <span className="h-2.5 w-2.5 rounded-[3px]" style={{ background: accent }} />
            <span className="h-1.5 w-8 rounded-full" style={{ background: muted }} />
          </div>
          <div className="mt-1 flex flex-col gap-1">
            <span
              className="h-3 w-full rounded-[4px]"
              style={{ background: dark ? "rgba(61,232,168,0.16)" : "rgba(14,159,110,0.14)" }}
            />
            <span className="h-2.5 w-[85%] rounded-[4px]" style={{ background: line }} />
            <span className="h-2.5 w-[75%] rounded-[4px]" style={{ background: line }} />
          </div>
        </div>
        <div className="flex flex-1 flex-col gap-1.5 p-2">
          <div className="flex items-center justify-between">
            <span className="h-2 w-12 rounded-full" style={{ background: muted }} />
            <span className="h-2.5 w-7 rounded-full" style={{ background: accent }} />
          </div>
          <div
            className="flex-1 rounded-[7px] border p-1.5"
            style={{ background: card, borderColor: line }}
          >
            <div className="h-1.5 w-[55%] rounded-full" style={{ background: muted }} />
            <div className="mt-1.5 grid grid-cols-2 gap-1">
              <span className="h-5 rounded-[4px]" style={{ background: line }} />
              <span className="h-5 rounded-[4px]" style={{ background: line }} />
            </div>
          </div>
        </div>
      </div>
    );
  };

  return (
    <div className="relative h-[88px] w-full overflow-hidden rounded-xl border border-line">
      {mode === "" ? (
        <div className="grid h-full grid-cols-2">
          <div className="overflow-hidden border-r border-line">{renderPane(true)}</div>
          <div className="overflow-hidden">{renderPane(false)}</div>
        </div>
      ) : (
        renderPane(mode === "Dark")
      )}
    </div>
  );
}

export function OobeOverlay({
  open,
  version,
  onComplete,
}: {
  open: boolean;
  version: string | null;
  onComplete: (landingPage: PageKey) => void;
}) {
  const settings = useApp((s) => s.settings);
  const targets = useApp((s) => s.targets);
  const applyTheme = useApp((s) => s.applyTheme);
  const patchSettings = useApp((s) => s.patchSettings);
  const persistSettings = useApp((s) => s.persistSettings);
  const toast = useApp((s) => s.toast);

  const reduce = Boolean(useReducedMotion());
  const [stage, setStage] = useState<"boot" | "wizard">("boot");
  const [bootKey, setBootKey] = useState(0);
  const [step, setStep] = useState(0);
  const [direction, setDirection] = useState(1);
  const [landingPage, setLandingPage] = useState<PageKey>("convert");
  const [finishing, setFinishing] = useState(false);

  // Reset stage whenever OOBE is opened fresh (including replay from Settings)
  useEffect(() => {
    if (!open) return;
    setStage("boot");
    setBootKey((k) => k + 1);
    setStep(0);
    setDirection(1);
    setLandingPage("convert");
    setFinishing(false);
  }, [open]);

  const finishBoot = useCallback(() => {
    setStage("wizard");
  }, []);

  const replayBoot = () => {
    setStage("boot");
    setBootKey((k) => k + 1);
  };

  const goToStep = (next: number) => {
    if (next === step || next < 0 || next >= STEP_LABELS.length) return;
    setDirection(next > step ? 1 : -1);
    setStep(next);
  };

  const browseOutputDir = async () => {
    try {
      const dir = await invoke<string | null>("pick_directory", {
        title: "选择默认输出目录",
      });
      if (dir) patchSettings({ defaultOutputDirectory: dir });
    } catch (err) {
      toast("error", "选择目录失败", toJobFailure(err).message);
    }
  };

  const finishOobe = async (page: PageKey) => {
    if (finishing) return;
    setFinishing(true);
    try {
      patchSettings({
        oobeCompleted: true,
        ...(version ? { lastSeenVersion: version } : {}),
      });
      await persistSettings();
    } finally {
      setFinishing(false);
      onComplete(page);
    }
  };

  const themeLabel =
    settings.theme === "Light"
      ? "浅色云纸"
      : settings.theme === "Dark"
        ? "深色曜石"
        : "跟随系统";

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          key="oobe-root"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{
            opacity: 0,
            transform: reduce ? "none" : "scale(1.02)",
          }}
          transition={{ duration: reduce ? 0.16 : 0.34, ease: EASE_OUT }}
          className="fixed inset-0 z-50 flex flex-col overflow-hidden bg-canvas"
        >
          {/* Ambient GPU aurora & architectural pixel grid */}
          <div className="pointer-events-none absolute inset-0 overflow-hidden" aria-hidden>
            <div
              className="oobe-aurora-a absolute -left-[16%] -top-[24%] h-[68vh] w-[68vw] rounded-full"
              style={{
                background:
                  "radial-gradient(circle, color-mix(in srgb, var(--accent) 20%, transparent) 0%, transparent 66%)",
                filter: "blur(56px)",
              }}
            />
            <div
              className="oobe-aurora-b absolute -bottom-[26%] -right-[14%] h-[64vh] w-[64vw] rounded-full"
              style={{
                background:
                  "radial-gradient(circle, color-mix(in srgb, var(--accent-2) 18%, transparent) 0%, color-mix(in srgb, var(--accent-3) 10%, transparent) 44%, transparent 72%)",
                filter: "blur(64px)",
              }}
            />
            <div className="oobe-grid-enter pixel-grid absolute inset-0 opacity-60 [mask-image:radial-gradient(75%_75%_at_50%_45%,#000_18%,transparent_88%)]" />
          </div>

          {/* Frameless Tauri drag strip + window controls */}
          <div
            data-tauri-drag-region
            className="relative z-30 flex h-11 flex-none items-center justify-end px-3"
          >
            <div className="no-drag flex items-center gap-0.5">
              <button
                type="button"
                aria-label="最小化"
                className="flex h-7 w-9 items-center justify-center rounded-md text-muted transition-colors hover:bg-surface-2 hover:text-ink"
                onClick={() => void windowControl("minimize")}
              >
                <Minus size={14} />
              </button>
              <button
                type="button"
                aria-label="最大化"
                className="flex h-7 w-9 items-center justify-center rounded-md text-muted transition-colors hover:bg-surface-2 hover:text-ink"
                onClick={() => void windowControl("toggle-maximize")}
              >
                <Maximize2 size={12.5} />
              </button>
              <button
                type="button"
                aria-label="关闭"
                className="flex h-7 w-9 items-center justify-center rounded-md text-muted transition-colors hover:bg-danger hover:text-white"
                onClick={() => void windowControl("close")}
              >
                <X size={15} />
              </button>
            </div>
          </div>

          {/* Main stage: Act 1 Boot Splash -> Act 2 Wizard */}
          <div className="relative z-20 flex min-h-0 flex-1 items-center justify-center overflow-y-auto px-5 pb-8 pt-1">
            <AnimatePresence mode="wait">
              {stage === "boot" ? (
                <motion.div
                  key={`boot-${bootKey}`}
                  className="flex h-full w-full items-center justify-center"
                  initial={{ opacity: 1 }}
                  exit={{
                    opacity: 0,
                    transform: reduce ? "none" : "scale(0.95) translateY(-10px)",
                    filter: reduce ? "none" : "blur(6px)",
                  }}
                  transition={{ duration: reduce ? 0.16 : 0.36, ease: EASE_OUT }}
                >
                  <OobeBootSplash version={version} onDone={finishBoot} />
                </motion.div>
              ) : (
                <motion.div
                  key="oobe-wizard"
                  initial={{
                    opacity: 0,
                    transform: reduce ? "none" : "translateY(16px) scale(0.96)",
                    filter: reduce ? "none" : "blur(4px)",
                  }}
                  animate={{
                    opacity: 1,
                    transform: "translateY(0px) scale(1)",
                    filter: "blur(0px)",
                  }}
                  exit={{
                    opacity: 0,
                    transform: reduce ? "none" : "scale(0.97)",
                  }}
                  transition={{ duration: reduce ? 0.18 : 0.42, ease: EASE_OUT }}
                  className="panel-pop hairline-top relative flex w-full max-w-[920px] flex-col overflow-hidden"
                >
                  {/* Wizard header */}
                  <div className="flex flex-wrap items-center justify-between gap-4 border-b border-line px-6 py-4">
                    <div className="flex items-center gap-3">
                      <img
                        src="/appicon.png"
                        alt="PackCraft"
                        draggable={false}
                        className="h-8 w-8 flex-none object-contain drop-shadow-[0_3px_8px_rgba(0,0,0,0.3)]"
                      />
                      <div className="leading-none">
                        <div className="flex items-center gap-2">
                          <span className="text-[14px] font-semibold tracking-[-0.01em] text-ink">
                            PackCraft
                          </span>
                          {version && (
                            <Badge tone="accent" className="h-[19px] px-1.5 text-[10px]">
                              v{version}
                            </Badge>
                          )}
                        </div>
                        <div className="mt-1 text-[10px] font-medium uppercase tracking-[0.18em] text-faint">
                          First-Time Setup
                        </div>
                      </div>
                    </div>

                    {/* Step indicators */}
                    <div className="hidden items-center gap-1.5 md:flex">
                      {STEP_LABELS.map((label, idx) => {
                        const active = idx === step;
                        const done = idx < step;
                        return (
                          <button
                            key={label}
                            type="button"
                            onClick={() => goToStep(idx)}
                            className={clsx(
                              "oobe-chip flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11.5px] font-medium",
                              active
                                ? "border-accent/45 bg-accent/12 text-ink"
                                : done
                                  ? "border-line bg-surface-2/70 text-muted hover:text-ink"
                                  : "border-transparent text-faint hover:text-muted",
                            )}
                          >
                            <span
                              className={clsx(
                                "flex h-4 w-4 items-center justify-center rounded-full text-[10px] font-semibold",
                                active
                                  ? "bg-accent text-accent-ink"
                                  : done
                                    ? "bg-accent/20 text-accent"
                                    : "bg-surface-3 text-faint",
                              )}
                            >
                              {done ? <Check size={10} strokeWidth={3} /> : idx + 1}
                            </span>
                            <span>{label}</span>
                          </button>
                        );
                      })}
                    </div>

                    <div className="flex items-center gap-1.5">
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={replayBoot}
                        title="重播开场启动动画"
                        className="px-2.5 text-[12px]"
                      >
                        <RotateCcw size={13} />
                        重播开场
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={() => void finishOobe("convert")}
                        disabled={finishing}
                        className="px-2.5 text-[12px] text-faint hover:text-ink"
                      >
                        跳过引导
                      </Button>
                    </div>
                  </div>

                  {/* Step content viewport */}
                  <div className="relative min-h-[396px] overflow-hidden px-6 py-6 sm:px-8 sm:py-7">
                    <AnimatePresence mode="wait" initial={false}>
                      {step === 0 && (
                        <motion.div
                          key="oobe-step-0"
                          initial={{
                            opacity: 0,
                            transform: reduce ? "none" : `translateX(${direction * 22}px)`,
                          }}
                          animate={{ opacity: 1, transform: "translateX(0px)" }}
                          exit={{
                            opacity: 0,
                            transform: reduce ? "none" : `translateX(${direction * -18}px)`,
                          }}
                          transition={{ duration: reduce ? 0.14 : 0.26, ease: EASE_OUT }}
                          className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)] lg:items-center"
                        >
                          <div className="flex flex-col gap-4">
                            <div className="eyebrow">WELCOME TO PACKCRAFT</div>
                            <h2 className="text-gradient text-[28px] font-bold leading-[1.16] tracking-[-0.03em] sm:text-[32px]">
                              为 Minecraft 材质包打造的现代工作台
                            </h2>
                            <p className="text-[13px] leading-relaxed text-muted">
                              由原生 Rust 引擎驱动，一次配置即可流畅完成跨版本资源包转换、PVP 覆盖包合成、多合一拆包与 OGG 音效制作。
                            </p>
                            <div className="mt-1 flex flex-wrap gap-2">
                              <Badge tone="accent">1.6.1 – 26.4 全代际</Badge>
                              <Badge tone="info">Rust 本地引擎</Badge>
                              <Badge tone="neutral">零上传纯本地</Badge>
                            </div>
                          </div>

                          <div className="grid gap-2.5 sm:grid-cols-2">
                            {CAPABILITIES.map((cap, idx) => {
                              const Icon = cap.icon;
                              return (
                                <motion.div
                                  key={cap.title}
                                  initial={
                                    reduce
                                      ? false
                                      : { opacity: 0, transform: "translateY(10px) scale(0.97)" }
                                  }
                                  animate={{ opacity: 1, transform: "translateY(0px) scale(1)" }}
                                  transition={{
                                    duration: reduce ? 0.12 : 0.3,
                                    delay: reduce ? 0 : idx * 0.055,
                                    ease: EASE_OUT,
                                  }}
                                  className="oobe-card-interactive rounded-2xl border border-line bg-surface-2/40 p-4 hover:border-line-strong hover:bg-surface-2/70"
                                >
                                  <div className="flex items-center justify-between gap-2">
                                    <span
                                      className="flex h-9 w-9 items-center justify-center rounded-xl border border-line bg-surface-solid/80"
                                      style={{ color: cap.accent }}
                                    >
                                      <Icon size={17} />
                                    </span>
                                    <span className="rounded-full border border-line bg-surface/70 px-2 py-0.5 text-[10px] font-medium text-muted">
                                      {cap.tag}
                                    </span>
                                  </div>
                                  <div className="mt-3 text-[13.5px] font-semibold text-ink">
                                    {cap.title}
                                  </div>
                                  <p className="mt-1 text-[11.5px] leading-relaxed text-faint">
                                    {cap.desc}
                                  </p>
                                </motion.div>
                              );
                            })}
                          </div>
                        </motion.div>
                      )}

                      {step === 1 && (
                        <motion.div
                          key="oobe-step-1"
                          initial={{
                            opacity: 0,
                            transform: reduce ? "none" : `translateX(${direction * 22}px)`,
                          }}
                          animate={{ opacity: 1, transform: "translateX(0px)" }}
                          exit={{
                            opacity: 0,
                            transform: reduce ? "none" : `translateX(${direction * -18}px)`,
                          }}
                          transition={{ duration: reduce ? 0.14 : 0.26, ease: EASE_OUT }}
                          className="flex flex-col gap-5"
                        >
                          <div>
                            <div className="eyebrow">APPEARANCE</div>
                            <h2 className="mt-1.5 text-[24px] font-bold tracking-[-0.02em] text-ink">
                              挑选你喜欢的工作台外观
                            </h2>
                            <p className="mt-1 text-[12.5px] text-muted">
                              点击下方任意主题即可实时预览效果，后续随时可在标题栏右上角或「设置」切换。
                            </p>
                          </div>

                          <div className="grid gap-3.5 sm:grid-cols-3">
                            {THEME_CARDS.map((item) => {
                              const selected = settings.theme === item.value;
                              return (
                                <button
                                  key={item.title}
                                  type="button"
                                  aria-pressed={selected}
                                  onClick={() => applyTheme(item.value)}
                                  className={clsx(
                                    "oobe-card-interactive flex flex-col gap-3 rounded-2xl border p-4 text-left",
                                    selected
                                      ? "border-accent/60 bg-accent/[0.07] shadow-[0_0_0_1px_color-mix(in_srgb,var(--accent)_28%,transparent)]"
                                      : "border-line bg-surface-2/35 hover:border-line-strong hover:bg-surface-2/65",
                                  )}
                                >
                                  <ThemeMiniPreview mode={item.value} />
                                  <div className="flex items-center justify-between gap-2">
                                    <div className="flex items-center gap-1.5">
                                      <span className="text-[13.5px] font-semibold text-ink">
                                        {item.title}
                                      </span>
                                      {item.badge && (
                                        <Badge tone="accent" className="h-[18px] px-1.5 text-[9.5px]">
                                          {item.badge}
                                        </Badge>
                                      )}
                                    </div>
                                    <span
                                      className={clsx(
                                        "flex h-5 w-5 items-center justify-center rounded-full border transition-colors",
                                        selected
                                          ? "border-accent bg-accent text-accent-ink"
                                          : "border-line-strong",
                                      )}
                                    >
                                      {selected && <Check size={11} strokeWidth={3} />}
                                    </span>
                                  </div>
                                  <p className="text-[11.5px] leading-relaxed text-faint">
                                    {item.subtitle}
                                  </p>
                                </button>
                              );
                            })}
                          </div>
                        </motion.div>
                      )}

                      {step === 2 && (
                        <motion.div
                          key="oobe-step-2"
                          initial={{
                            opacity: 0,
                            transform: reduce ? "none" : `translateX(${direction * 22}px)`,
                          }}
                          animate={{ opacity: 1, transform: "translateX(0px)" }}
                          exit={{
                            opacity: 0,
                            transform: reduce ? "none" : `translateX(${direction * -18}px)`,
                          }}
                          transition={{ duration: reduce ? 0.14 : 0.26, ease: EASE_OUT }}
                          className="flex flex-col gap-5"
                        >
                          <div>
                            <div className="eyebrow">WORKSPACE DEFAULTS</div>
                            <h2 className="mt-1.5 text-[24px] font-bold tracking-[-0.02em] text-ink">
                              设定常用 Minecraft 版本与输出路径
                            </h2>
                            <p className="mt-1 text-[12.5px] text-muted">
                              这些默认值将自动填入「转换」、「覆盖包工坊」和「分离覆盖包」，省去每次重复选择。
                            </p>
                          </div>

                          <div className="grid gap-5 md:grid-cols-2">
                            <div className="flex flex-col gap-3 rounded-2xl border border-line bg-surface-2/30 p-4">
                              <Field label="常用目标版本" hint="支持 1.6.1 – 26.4">
                                <VersionPicker
                                  value={settings.target}
                                  onChange={(target) => patchSettings({ target })}
                                  targets={targets}
                                />
                              </Field>
                              <div>
                                <div className="mb-1.5 text-[11px] text-faint">快捷切换</div>
                                <div className="flex flex-wrap gap-1.5">
                                  {QUICK_VERSIONS.map((item) => {
                                    const active = settings.target === item.id;
                                    return (
                                      <button
                                        key={item.id}
                                        type="button"
                                        onClick={() => patchSettings({ target: item.id })}
                                        className={clsx(
                                          "oobe-chip inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11.5px] font-medium",
                                          active
                                            ? "border-accent/55 bg-accent/12 text-accent"
                                            : "border-line bg-surface/60 text-muted hover:border-line-strong hover:text-ink",
                                        )}
                                      >
                                        <span className="num">{item.id}</span>
                                        <span className="text-[10px] opacity-75">{item.note}</span>
                                      </button>
                                    );
                                  })}
                                </div>
                              </div>
                            </div>

                            <div className="flex flex-col gap-4 rounded-2xl border border-line bg-surface-2/30 p-4">
                              <Field label="默认输出目录" hint="留空则输出到源包同目录">
                                <div className="flex gap-2">
                                  <Input
                                    value={settings.defaultOutputDirectory}
                                    onChange={(event) =>
                                      patchSettings({ defaultOutputDirectory: event.target.value })
                                    }
                                    onBlur={() =>
                                      patchSettings({
                                        defaultOutputDirectory: normalizePath(
                                          settings.defaultOutputDirectory,
                                        ),
                                      })
                                    }
                                    placeholder="例如：D:\Minecraft\resourcepacks"
                                    className="mono min-w-0 flex-1 text-[12px]"
                                  />
                                  <Button
                                    variant="secondary"
                                    onClick={() => void browseOutputDir()}
                                    className="flex-none"
                                  >
                                    <FolderOpen size={14} />
                                    浏览
                                  </Button>
                                </div>
                              </Field>

                              <div className="rounded-xl border border-line bg-surface/55 p-3">
                                <Switch
                                  checked={settings.keepOptifineCit}
                                  onChange={(keepOptifineCit) => patchSettings({ keepOptifineCit })}
                                  label="保留 optifine/cit 目录"
                                  description="如仍使用 OptiFine / CitResewn 客户端可开启；纯原版建议保持关闭。"
                                />
                              </div>
                            </div>
                          </div>
                        </motion.div>
                      )}

                      {step === 3 && (
                        <motion.div
                          key="oobe-step-3"
                          initial={{
                            opacity: 0,
                            transform: reduce ? "none" : `translateX(${direction * 22}px)`,
                          }}
                          animate={{ opacity: 1, transform: "translateX(0px)" }}
                          exit={{
                            opacity: 0,
                            transform: reduce ? "none" : `translateX(${direction * -18}px)`,
                          }}
                          transition={{ duration: reduce ? 0.14 : 0.26, ease: EASE_OUT }}
                          className="flex flex-col gap-5"
                        >
                          <div className="flex flex-wrap items-center gap-4">
                            <div className="relative flex h-12 w-12 flex-none items-center justify-center">
                              <span className="oobe-ready-ring absolute inset-0 rounded-2xl border border-accent/45 bg-accent/12" />
                              <span className="relative flex h-12 w-12 items-center justify-center rounded-2xl border border-accent/40 bg-accent/15 text-accent">
                                <Check size={22} strokeWidth={2.6} />
                              </span>
                            </div>
                            <div className="min-w-0">
                              <div className="eyebrow">ALL SET</div>
                              <h2 className="mt-0.5 text-[24px] font-bold tracking-[-0.02em] text-ink">
                                一切就绪，选择你的第一个起点
                              </h2>
                            </div>
                          </div>

                          {/* Configuration summary strip */}
                          <div className="grid gap-2.5 sm:grid-cols-3">
                            <div className="rounded-xl border border-line bg-surface-2/40 px-3.5 py-2.5">
                              <div className="text-[10.5px] text-faint">外观主题</div>
                              <div className="mt-0.5 text-[13px] font-semibold text-ink">
                                {themeLabel}
                              </div>
                            </div>
                            <div className="rounded-xl border border-line bg-surface-2/40 px-3.5 py-2.5">
                              <div className="text-[10.5px] text-faint">默认目标版本</div>
                              <div className="num mt-0.5 text-[13px] font-semibold text-accent">
                                Minecraft {settings.target}
                              </div>
                            </div>
                            <div className="rounded-xl border border-line bg-surface-2/40 px-3.5 py-2.5">
                              <div className="text-[10.5px] text-faint">默认输出位置</div>
                              <div
                                className="mono mt-0.5 truncate text-[12px] font-medium text-ink"
                                title={settings.defaultOutputDirectory || "源包同目录"}
                              >
                                {settings.defaultOutputDirectory || "源包同目录"}
                              </div>
                            </div>
                          </div>

                          {/* Launchpad destination selector */}
                          <div>
                            <div className="mb-2 flex items-center justify-between text-[11.5px] text-muted">
                              <span>进入后首先打开</span>
                              <span className="inline-flex items-center gap-1 text-[11px] text-faint">
                                <Zap size={11} className="text-accent" />
                                随时可用 Ctrl+1~8 切换工作区
                              </span>
                            </div>
                            <div className="grid gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
                              {LAUNCH_DESTINATIONS.map((dest) => {
                                const Icon = dest.icon;
                                const active = landingPage === dest.key;
                                return (
                                  <button
                                    key={dest.key}
                                    type="button"
                                    aria-pressed={active}
                                    onClick={() => setLandingPage(dest.key)}
                                    className={clsx(
                                      "oobe-card-interactive relative flex flex-col items-start gap-2 rounded-2xl border p-3.5 text-left",
                                      active
                                        ? "border-accent/60 bg-accent/10 shadow-[0_0_0_1px_color-mix(in_srgb,var(--accent)_25%,transparent)]"
                                        : "border-line bg-surface-2/35 hover:border-line-strong hover:bg-surface-2/65",
                                    )}
                                  >
                                    <span
                                      className={clsx(
                                        "flex h-8 w-8 items-center justify-center rounded-xl border",
                                        active
                                          ? "border-accent/35 bg-accent/15 text-accent"
                                          : "border-line bg-surface-solid/70 text-muted",
                                      )}
                                    >
                                      <Icon size={15} />
                                    </span>
                                    <div className="min-w-0">
                                      <div className="text-[13px] font-semibold text-ink">
                                        {dest.title}
                                      </div>
                                      <div className="mt-0.5 text-[11px] text-faint">
                                        {dest.hint}
                                      </div>
                                    </div>
                                    {active && (
                                      <span className="absolute right-3 top-3 flex h-4 w-4 items-center justify-center rounded-full bg-accent text-accent-ink">
                                        <Check size={10} strokeWidth={3} />
                                      </span>
                                    )}
                                  </button>
                                );
                              })}
                            </div>
                          </div>
                        </motion.div>
                      )}
                    </AnimatePresence>
                  </div>

                  {/* Wizard footer */}
                  <div className="flex items-center justify-between gap-4 border-t border-line bg-surface/40 px-6 py-4">
                    <div className="flex items-center gap-2">
                      {STEP_LABELS.map((label, idx) => (
                        <button
                          key={label}
                          type="button"
                          aria-label={`跳至第 ${idx + 1} 步：${label}`}
                          onClick={() => goToStep(idx)}
                          className={clsx(
                            "h-1.5 rounded-full transition-[background-color,transform] duration-200",
                            idx === step
                              ? "w-6 bg-accent shadow-[0_0_8px_var(--accent)]"
                              : idx < step
                                ? "w-2 bg-accent/45 hover:bg-accent/70"
                                : "w-2 bg-surface-3 hover:bg-line-strong",
                          )}
                        />
                      ))}
                      <span className="num ml-1.5 text-[11.5px] text-faint">
                        {step + 1} / {STEP_LABELS.length}
                      </span>
                    </div>

                    <div className="flex items-center gap-2">
                      {step > 0 && (
                        <Button variant="secondary" onClick={() => goToStep(step - 1)}>
                          <ArrowLeft size={14} />
                          上一步
                        </Button>
                      )}
                      {step < STEP_LABELS.length - 1 ? (
                        <Button variant="primary" onClick={() => goToStep(step + 1)}>
                          下一步
                          <ArrowRight size={14} />
                        </Button>
                      ) : (
                        <Button
                          variant="primary"
                          disabled={finishing}
                          onClick={() => void finishOobe(landingPage)}
                        >
                          <Sparkles size={14} />
                          开始使用 PackCraft
                        </Button>
                      )}
                    </div>
                  </div>
                </motion.div>
              )}
            </AnimatePresence>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
