import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import clsx from "clsx";
import {
  AlertTriangle,
  ArrowLeft,
  Check,
  CheckCircle2,
  ChevronRight,
  Download,
  Eraser,
  FolderOpen,
  Image as ImageIcon,
  Info,
  Plus,
  Radar,
  Rocket,
  Search,
  Sparkles,
  Trash2,
  WandSparkles,
  X,
  XCircle,
  Zap,
} from "lucide-react";
import { PageHeader } from "../components/PageHeader";
import type { IslandParent } from "../components/Sidebar";
import { VersionPicker } from "../components/VersionPicker";
import { ColorField } from "../components/ColorField";
import {
  Badge,
  Button,
  Dot,
  Field,
  IconButton,
  Input,
  Panel,
  ProgressBar,
  SectionHeader,
  Segmented,
  Select,
  Slider,
  Spinner,
  Switch,
} from "../components/ui";
import { invoke, toJobFailure } from "../lib/bridge";
import { normalizeHex } from "../lib/format";
import type {
  CanvasResponse,
  CatalogItem,
  ClientAudioDeployResult,
  ClientCandidate,
  CrosshairStyle,
  CustomItemRule,
  LightningCustomOptions,
  OverlayPackOptions,
  SkyTargetRuntime,
} from "../lib/types";
import { useApp } from "../store/app";
import { CrosshairCanvas, type PaintMode } from "./studio/CrosshairCanvas";
import { StudioPreview } from "./studio/preview/StudioPreview";
import { FeaturePreview } from "./studio/preview/FeaturePreview";
import type { StudioPreviewState } from "./studio/preview/types";
import { LightningEditorView } from "./studio/lightning/LightningEditorView";
import { LightningPreview } from "./studio/lightning/LightningPreview";
import {
  defaultLightningOptions,
  lightningPresetLabel,
  lightningSchemeLabel,
} from "./studio/lightning/model";
import "./split/splitAnimations.css";
import {
  CROSSHAIR_STYLE_OPTIONS,
  EASE,
  HUD_TILES,
  RAINBOW_GRADIENT,
  SKY_OPTIONS,
  emptyPixels,
  hexToRgb,
  ruleSummary,
  type HudKey,
} from "./studio/model";
import { useOverlayBuild } from "./studio/useOverlayBuild";

function Reveal({ index, children }: { index: number; children: ReactNode }) {
  return (
    <motion.div
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.24, ease: EASE, delay: index * 0.04 }}
    >
      {children}
    </motion.div>
  );
}

function LineRow({
  label,
  enabled,
  onEnabled,
  color,
  onColor,
  rainbow,
  onRainbow,
  width,
  onWidth,
}: {
  label: string;
  enabled: boolean;
  onEnabled: (next: boolean) => void;
  color: string;
  onColor: (next: string) => void;
  rainbow: boolean;
  onRainbow: (next: boolean) => void;
  width?: number;
  onWidth?: (next: number) => void;
}) {
  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-2 rounded-xl border border-line bg-surface-2/30 px-3 py-2.5">
      <div className="w-[124px] flex-none">
        <Switch checked={enabled} onChange={onEnabled} label={label} />
      </div>
      <ColorField value={color} onChange={onColor} disabled={!enabled && !rainbow} />
      <div className="w-[84px] flex-none">
        <Switch checked={rainbow} onChange={onRainbow} label="彩虹" />
      </div>
      {width !== undefined && onWidth && (
        <div className="w-[148px] flex-none">
          <Slider
            value={width}
            onChange={onWidth}
            min={0.5}
            max={8}
            step={0.5}
            label="线宽"
            format={(value) => `${value.toFixed(1)}×`}
          />
        </div>
      )}
      <div
        className="ml-auto h-[3px] w-10 flex-none rounded-full"
        style={{ background: rainbow ? RAINBOW_GRADIENT : color }}
      />
    </div>
  );
}

function clientKind(path: string): string {
  const lower = path.toLowerCase();
  if (lower.includes("mcl")) return "MCL";
  if (lower.includes("netease")) return "网易";
  return "自定义";
}

type StudioTitlePhase = "main" | "exiting-in" | "lightning" | "exiting-out";

export function StudioPage({
  onIslandChange,
}: {
  onIslandChange?: (island: IslandParent | null) => void;
}) {
  const settings = useApp((s) => s.settings);
  const targets = useApp((s) => s.targets);
  const presets = useApp((s) => s.presets);
  const ready = useApp((s) => s.ready);
  const toast = useApp((s) => s.toast);
  const { busy, stage, percent, result, error, build, cancel } = useOverlayBuild();

  const [target, setTarget] = useState(settings.target || "1.21.10");
  const [outputPath, setOutputPath] = useState("D:\\Desktop\\Custom-Overlay.zip");
  const [description, setDescription] = useState("§bResourcePack §r&#FF88CC专属覆盖包");
  const [iconPath, setIconPath] = useState("");
  const [iconPreview, setIconPreview] = useState<string | null>(null);

  const [enableCrosshair, setEnableCrosshair] = useState(true);
  const [rainbowCrosshair, setRainbowCrosshair] = useState(false);
  const [hideAttackIndicator, setHideAttackIndicator] = useState(false);
  const [pixels, setPixels] = useState<number[]>(emptyPixels);
  const [selectedPreset, setSelectedPreset] = useState<string | null>(null);
  const [drawColor, setDrawColor] = useState("#FFFFFF");
  const [genStyle, setGenStyle] = useState<CrosshairStyle>("Cross");
  const [genLength, setGenLength] = useState(4);
  const [genThickness, setGenThickness] = useState(1);
  const [genGap, setGenGap] = useState(1);
  const [genOutline, setGenOutline] = useState(true);

  const [enableGlint, setEnableGlint] = useState(false);
  const [glintColor, setGlintColor] = useState("#FF66CC");
  const [rainbowGlint, setRainbowGlint] = useState(false);
  const [enableFishing, setEnableFishing] = useState(false);
  const [fishingColor, setFishingColor] = useState("#00FFCC");
  const [fishingRainbow, setFishingRainbow] = useState(false);
  const [fishingWidth, setFishingWidth] = useState(2);
  const [enableOutline, setEnableOutline] = useState(false);
  const [outlineColor, setOutlineColor] = useState("#FF4466");
  const [outlineRainbow, setOutlineRainbow] = useState(false);
  const [outlineWidth, setOutlineWidth] = useState(2);

  const [enableLightning, setEnableLightning] = useState(false);
  const [lightningOptions, setLightningOptions] = useState<LightningCustomOptions>(defaultLightningOptions);
  const [view, setView] = useState<"main" | "lightning">("main");
  const [titlePhase, setTitlePhase] = useState<StudioTitlePhase>("main");
  const [contentVisible, setContentVisible] = useState(true);
  const [sectionKey, setSectionKey] = useState(0);
  const [hasTransitioned, setHasTransitioned] = useState(false);
  const phaseTimerRef = useRef<number | null>(null);
  const reduce = Boolean(useReducedMotion());

  const clearPhaseTimer = () => {
    if (phaseTimerRef.current !== null) {
      window.clearTimeout(phaseTimerRef.current);
      phaseTimerRef.current = null;
    }
  };

  const resetScrollTop = () => {
    const area = document.querySelector(".scroll-area");
    if (area) area.scrollTo({ top: 0, behavior: "instant" as ScrollBehavior });
  };

  const exitLightning = useCallback(() => {
    clearPhaseTimer();
    onIslandChange?.(null);
    setHasTransitioned(true);
    if (reduce) {
      setView("main");
      setTitlePhase("main");
      setContentVisible(true);
      setSectionKey((k) => k + 1);
      resetScrollTop();
      return;
    }
    setTitlePhase("exiting-out");
    phaseTimerRef.current = window.setTimeout(() => {
      setView("main");
      setTitlePhase("main");
      setContentVisible(true);
      setSectionKey((k) => k + 1);
      resetScrollTop();
      phaseTimerRef.current = null;
    }, 220);
  }, [onIslandChange, reduce]);

  const enterLightning = useCallback(() => {
    clearPhaseTimer();
    setHasTransitioned(true);
    onIslandChange?.({
      page: "studio",
      backLabel: "返回",
      onBack: exitLightning,
    });
    if (reduce) {
      setView("lightning");
      setTitlePhase("lightning");
      setContentVisible(true);
      setSectionKey((k) => k + 1);
      resetScrollTop();
      return;
    }
    setTitlePhase("exiting-in");
    setView("lightning");
    setContentVisible(false);
    resetScrollTop();
    phaseTimerRef.current = window.setTimeout(() => {
      setTitlePhase("lightning");
      setContentVisible(true);
      setSectionKey((k) => k + 1);
      phaseTimerRef.current = null;
    }, 220);
  }, [exitLightning, onIslandChange, reduce]);

  useEffect(() => {
    return () => {
      clearPhaseTimer();
      onIslandChange?.(null);
    };
  }, [onIslandChange]);

  useEffect(() => {
    if (view !== "lightning") return undefined;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        exitLightning();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [exitLightning, view]);

  const [hud, setHud] = useState<Record<HudKey, boolean>>({
    sharpness: false,
    goldenDurability: false,
    bowEnchantments: false,
    armorProtection: false,
    highlightNames: false,
    clearTooltips: false,
    rainbowOutline: false,
  });
  const [hudNameBg, setHudNameBg] = useState("#FF99CC");

  const [itemQuery, setItemQuery] = useState("sword");
  const [searchResults, setSearchResults] = useState<CatalogItem[]>([]);
  const [selectedItem, setSelectedItem] = useState<CatalogItem | null>(null);
  const [guiScale, setGuiScale] = useState(1);
  const [handScale, setHandScale] = useState(1);
  const [itemOutlineEnabled, setItemOutlineEnabled] = useState(false);
  const [itemOutlineHex, setItemOutlineHex] = useState("#FF3333");
  const [itemOutlineRainbow, setItemOutlineRainbow] = useState(false);
  const [itemRename, setItemRename] = useState("");
  const [rules, setRules] = useState<CustomItemRule[]>([]);

  const [viaItems, setViaItems] = useState(false);
  const [viaSounds, setViaSounds] = useState(false);
  const [autoNetherite, setAutoNetherite] = useState(false);
  const [autoNetheriteSword, setAutoNetheriteSword] = useState(false);
  const [fixModelIntegrity, setFixModelIntegrity] = useState(false);
  const [skyRuntime, setSkyRuntime] = useState<SkyTargetRuntime>("Preserve");
  const [clientDir, setClientDir] = useState("");
  const [clientCandidates, setClientCandidates] = useState<ClientCandidate[]>([]);
  const [deploying, setDeploying] = useState(false);

  const bootstrappedRef = useRef(false);

  const loadPreset = useCallback(
    async (id: string) => {
      try {
        const response = await invoke<CanvasResponse>("crosshair_load_builtin", { presetId: id });
        setPixels(response.pixels);
        setSelectedPreset(id);
      } catch (err) {
        toast("error", "加载准星预设失败", toJobFailure(err).message);
      }
    },
    [toast],
  );

  useEffect(() => {
    if (!ready || bootstrappedRef.current || presets.length === 0) return;
    bootstrappedRef.current = true;
    void loadPreset(presets[0].id);
  }, [ready, presets, loadPreset]);

  useEffect(() => {
    const handle = window.setTimeout(() => {
      void invoke<CatalogItem[]>("search_items", { target, query: itemQuery, limit: 35 })
        .then((items) => {
          setSearchResults(items);
          setSelectedItem((prev) => (prev && items.some((item) => item.id === prev.id) ? prev : (items[0] ?? null)));
        })
        .catch(() => setSearchResults([]));
    }, 180);
    return () => window.clearTimeout(handle);
  }, [target, itemQuery]);

  const paint = useCallback(
    (index: number, mode: PaintMode) => {
      const [r, g, b] = hexToRgb(drawColor);
      setPixels((prev) => {
        const next = prev.slice();
        const off = index * 4;
        if (mode === "erase") {
          next[off] = 0;
          next[off + 1] = 0;
          next[off + 2] = 0;
          next[off + 3] = 0;
        } else {
          next[off] = r;
          next[off + 1] = g;
          next[off + 2] = b;
          next[off + 3] = 255;
        }
        return next;
      });
      setSelectedPreset(null);
    },
    [drawColor],
  );

  const clearCanvas = () => {
    setPixels(emptyPixels());
    setSelectedPreset(null);
  };

  const generate = async () => {
    try {
      const response = await invoke<CanvasResponse>("crosshair_generate", {
        spec: {
          style: genStyle,
          length: genLength,
          thickness: genThickness,
          gap: genGap,
          outline: genOutline,
          color_hex: normalizeHex(drawColor),
        },
      });
      setPixels(response.pixels);
      setSelectedPreset(null);
    } catch (err) {
      toast("error", "生成准星失败", toJobFailure(err).message);
    }
  };

  const importCrosshair = async () => {
    try {
      const path = await invoke<string | null>("pick_file", { filters: ["png", "zip", "rar"] });
      if (!path) return;
      const response = await invoke<CanvasResponse>("crosshair_import", { path });
      setPixels(response.pixels);
      setSelectedPreset(null);
      setEnableCrosshair(true);
      toast("success", "准星已导入", "已从外部文件导入准星至画布。");
    } catch (err) {
      toast("error", "导入准星失败", toJobFailure(err).message);
    }
  };

  const browseOutput = async () => {
    try {
      const path = await invoke<string | null>("pick_save_path", {
        defaultName: "Custom-Overlay.zip",
        extension: "zip",
      });
      if (path) setOutputPath(path);
    } catch (err) {
      toast("error", "选择输出路径失败", toJobFailure(err).message);
    }
  };

  const browseIcon = async () => {
    try {
      const path = await invoke<string | null>("pick_file", { filters: ["png", "jpg", "jpeg"] });
      if (!path) return;
      setIconPath(path);
      const preview = await invoke<string>("prepare_icon", { path });
      setIconPreview(preview);
    } catch (err) {
      toast("error", "图标预览失败", toJobFailure(err).message);
    }
  };

  const toggleHud = (key: HudKey, next?: boolean) => {
    setHud((prev) => ({ ...prev, [key]: next ?? !prev[key] }));
  };

  const addRule = () => {
    if (!selectedItem) return;
    setRules((prev) => [
      ...prev,
      {
        item_id: selectedItem.id,
        hand_scale: Math.round(handScale * 100) / 100,
        gui_scale: Math.round(guiScale * 100) / 100,
        outline_color_hex: itemOutlineEnabled && !itemOutlineRainbow ? normalizeHex(itemOutlineHex) : null,
        rainbow_outline: itemOutlineEnabled && itemOutlineRainbow,
        custom_display_name: itemRename.trim() || null,
      },
    ]);
  };

  const discover = async () => {
    try {
      const found = await invoke<ClientCandidate[]>("discover_clients", { hint: clientDir || null });
      setClientCandidates(found);
      if (found.length > 0) {
        if (!found.some((candidate) => candidate.path === clientDir)) setClientDir(found[0].path);
        toast(
          "info",
          found.length > 1 ? `检测到 ${found.length} 个客户端` : "已探测到客户端",
          found.length > 1 ? "请在下方选择要部署的客户端。" : `${found[0].version} · ${found[0].path}`,
        );
      } else {
        toast("info", "未探测到客户端", "请手动输入客户端路径。");
      }
    } catch (err) {
      toast("error", "客户端探测失败", toJobFailure(err).message);
    }
  };

  const deploy = async () => {
    setDeploying(true);
    try {
      const response = await invoke<ClientAudioDeployResult>("deploy_client", {
        clientDir,
        pack: outputPath,
        target,
      });
      const detail = response.warnings.length > 0 ? `${response.summary} ${response.warnings.join("；")}` : response.summary;
      toast(response.deployed ? "success" : "info", "客户端部署", detail);
    } catch (err) {
      toast("error", "部署失败", toJobFailure(err).message);
    } finally {
      setDeploying(false);
    }
  };

  const hudAny = Object.values(hud).some(Boolean);

  const previewState: StudioPreviewState = {
    crosshair: {
      enabled: enableCrosshair,
      rainbow: rainbowCrosshair,
      hideAttackIndicator: hideAttackIndicator,
      pixels,
    },
    glint: { enabled: enableGlint, rainbow: rainbowGlint, color: glintColor },
    fishing: {
      enabled: enableFishing,
      rainbow: fishingRainbow,
      color: fishingColor,
      width: fishingWidth,
    },
    outline: {
      enabled: enableOutline,
      rainbow: outlineRainbow,
      color: outlineColor,
      width: outlineWidth,
    },
    hud,
    hudNameBg,
    item: {
      item: selectedItem,
      guiScale,
      handScale,
      outline: itemOutlineEnabled,
      outlineColor: itemOutlineHex,
      outlineRainbow: itemOutlineRainbow,
      rename: itemRename,
    },
    cover: { icon: iconPreview, description, target },
  };

  const handleBuild = async () => {
    const options: OverlayPackOptions = {
      output_path: outputPath,
      target,
      description: description.trim() || null,
      icon_path: iconPath.trim() || null,
      fix_model_integrity: fixModelIntegrity,
      auto_netherite: autoNetherite || autoNetheriteSword,
      auto_netherite_sword: autoNetheriteSword,
      sky_runtime: skyRuntime,
      glint:
        enableGlint || rainbowGlint
          ? {
              color_hex: enableGlint ? normalizeHex(glintColor) : null,
              rainbow: rainbowGlint,
              restore_vanilla: false,
            }
          : null,
      lines:
        enableFishing || fishingRainbow || enableOutline || outlineRainbow
          ? {
              fishing_color_hex: enableFishing ? normalizeHex(fishingColor) : null,
              outline_color_hex: enableOutline ? normalizeHex(outlineColor) : null,
              fishing_rainbow: fishingRainbow,
              outline_rainbow: outlineRainbow,
              fishing_width: enableFishing ? fishingWidth : null,
              outline_width: enableOutline ? outlineWidth : null,
            }
          : null,
      crosshair:
        enableCrosshair || rainbowCrosshair || hideAttackIndicator
          ? {
              builtin_id: null,
              source_file_path: null,
              generator: null,
              custom_rgba_pixels: enableCrosshair ? pixels : null,
              canvas_size: 15,
              rainbow: rainbowCrosshair,
              attack_indicator: hideAttackIndicator ? false : null,
            }
          : null,
      builtin_hud: hudAny
        ? {
            sharpness: hud.sharpness,
            golden_durability: hud.goldenDurability,
            bow_enchantments: hud.bowEnchantments,
            armor_protection: hud.armorProtection,
            highlight_names: hud.highlightNames,
            highlight_bg_color_hex: hud.highlightNames ? normalizeHex(hudNameBg) : null,
            clear_tooltips: hud.clearTooltips,
            rainbow_outline: hud.rainbowOutline,
          }
        : null,
      custom_items: rules.length > 0 ? rules : null,
      lightning: enableLightning ? lightningOptions : null,
      enable_via_items: viaItems,
      enable_via_sounds: viaSounds,
      dry_run: false,
    };
    await build(options);
  };

  const handleExportLightningStandalone = async () => {
    const picked = await invoke<string | null>("pick_save_path", {
      defaultName: `Starfield-Lightning-${target}.zip`,
      extension: "zip",
    }).catch((err) => {
      toast("error", "选择输出路径失败", toJobFailure(err).message);
      return null;
    });
    if (!picked) return;
    setEnableLightning(true);
    await build({
      output_path: picked,
      target,
      description: `§b${lightningSchemeLabel(lightningOptions.scheme)} §r§7(${lightningPresetLabel(lightningOptions.preset_id)})`,
      icon_path: iconPath.trim() || null,
      fix_model_integrity: false,
      auto_netherite: false,
      auto_netherite_sword: false,
      sky_runtime: "Preserve",
      glint: null,
      lines: null,
      crosshair: null,
      builtin_hud: null,
      custom_items: null,
      lightning: lightningOptions,
      enable_via_items: false,
      enable_via_sounds: false,
      dry_run: false,
    });
  };

  const renderTitle = () => {
    if (titlePhase === "lightning") {
      return (
        <span className="flex items-center gap-2">
          <button
            type="button"
            onClick={exitLightning}
            aria-label="返回覆盖包工坊"
            title="返回"
            className="lmn-title-back flex h-8 w-8 flex-none items-center justify-center rounded-lg"
          >
            <ArrowLeft size={19} />
          </button>
          <button
            type="button"
            onClick={exitLightning}
            className="lmn-title-parent cursor-pointer"
          >
            覆盖包工坊
          </button>
          <ChevronRight size={20} className="lmn-title-sep flex-none" />
          <span className="lmn-title-current text-gradient">星空闪电</span>
        </span>
      );
    }
    if (titlePhase === "exiting-in") {
      return <span className="lmn-title-exiting-in inline-block">覆盖包工坊</span>;
    }
    if (titlePhase === "exiting-out") {
      return (
        <span className="lmn-title-exiting-out inline-flex items-center gap-2">
          <ArrowLeft size={19} className="lmn-exit-muted" />
          <span className="lmn-exit-muted">覆盖包工坊</span>
          <ChevronRight size={20} className="lmn-exit-sep" />
          <span className="lmn-exit-current">星空闪电</span>
        </span>
      );
    }
    return (
      <span className={clsx("inline-block", hasTransitioned && "lmn-title-restore")}>
        覆盖包工坊
      </span>
    );
  };

  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        eyebrow={view === "lightning" ? "OVERLAY STUDIO / LIGHTNING" : "OVERLAY STUDIO"}
        title={renderTitle()}
        description={
          view === "lightning"
            ? "实时调整星空闪电方案、配色预设、呼吸变色、透明强度与鼠标视差，导出纯原版核心着色器覆盖包。"
            : "无需输入包，从零合成准星、附魔流光、鱼竿/方块选框、星空闪电、7 项 PVP HUD 与单物品缩放描边。"
        }
        actions={
          view === "lightning" ? (
            <VersionPicker value={target} onChange={setTarget} targets={targets} className="w-[210px]" />
          ) : (
            <>
              <VersionPicker value={target} onChange={setTarget} targets={targets} className="w-[210px]" />
              <Button variant="primary" onClick={() => void handleBuild()} disabled={!outputPath.trim() || busy}>
                {busy ? <Spinner size={15} /> : <Sparkles size={15} />}
                {busy ? "生成中…" : "生成覆盖包"}
              </Button>
            </>
          )
        }
      />

      {view === "lightning" ? (
        <div
          key={`lightning-${sectionKey}`}
          className={clsx(
            "transition-opacity duration-500 ease-[cubic-bezier(0.22,1,0.36,1)]",
            contentVisible ? "lmn-section-enter opacity-100" : "pointer-events-none opacity-0",
          )}
        >
          <LightningEditorView
            options={lightningOptions}
            onChange={setLightningOptions}
            enabled={enableLightning}
            onEnabledChange={setEnableLightning}
            target={target}
            busy={busy}
            onExportStandalone={() => void handleExportLightningStandalone()}
            onBack={exitLightning}
          />
        </div>
      ) : (
      <div
        key={`studio-main-${sectionKey}`}
        className={clsx("flex flex-col gap-6", hasTransitioned && "lmn-section-enter")}
      >
      <Reveal index={0}>
        <StudioPreview state={previewState} />
      </Reveal>

      <div className="grid grid-cols-1 gap-5 @min-[880px]:grid-cols-[minmax(0,1.75fr)_minmax(0,1fr)]">
        <div className="flex min-w-0 flex-col gap-5">
          <Reveal index={0}>
            <Panel className="p-5" glow>
              <SectionHeader
                eyebrow="CROSSHAIR"
                title="准星工坊"
                description="15×15 像素画布，实时预览，支持内置预设与参数生成。"
              />
              <FeaturePreview state={previewState} tab="crosshair" title="准星效果" detail="绘制像素、预设、颜色与攻击指示器会同步显示。" />
              <div className="mt-3 flex flex-wrap items-center gap-x-6 gap-y-2">
                <Switch checked={enableCrosshair} onChange={setEnableCrosshair} label="启用自定义准星" />
                <Switch checked={rainbowCrosshair} onChange={setRainbowCrosshair} label="动态彩虹" />
                <Switch checked={hideAttackIndicator} onChange={setHideAttackIndicator} label="隐藏攻击指示器" />
              </div>
              <div className="mt-4 grid grid-cols-1 gap-4 sm:grid-cols-[minmax(0,260px)_minmax(0,1fr)]">
                <div className="flex min-w-0 flex-col gap-3">
                  <CrosshairCanvas pixels={pixels} drawColor={drawColor} onPaint={paint} />
                  <div className="flex flex-wrap items-center gap-2">
                    <ColorField value={drawColor} onChange={setDrawColor} label="绘制颜色" />
                    <Button variant="ghost" size="sm" onClick={clearCanvas}>
                      <Eraser size={13} />
                      清空画布
                    </Button>
                  </div>
                  <Button variant="secondary" size="sm" onClick={() => void importCrosshair()}>
                    <Download size={13} />
                    导入 PNG/包…
                  </Button>
                </div>

                <div className="flex min-w-0 flex-col gap-4">
                  <div>
                    <div className="mb-2 flex items-center justify-between gap-2">
                      <span className="eyebrow">内置预设</span>
                      <span className="truncate text-[11px] text-faint">
                        {selectedPreset
                          ? presets.find((preset) => preset.id === selectedPreset)?.name ?? `${presets.length} 款`
                          : `${presets.length} 款`}
                      </span>
                    </div>
                    <div className="scroll-area grid max-h-[188px] grid-cols-5 gap-1.5 overflow-y-auto pr-1">
                      {presets.map((preset) => (
                        <button
                          key={preset.id}
                          type="button"
                          title={preset.name}
                          onClick={() => void loadPreset(preset.id)}
                          className={clsx(
                            "pressable flex items-center justify-center rounded-lg border p-1",
                            selectedPreset === preset.id
                              ? "border-accent/60 bg-accent/10"
                              : "border-line bg-surface-2 hover:border-line-strong",
                          )}
                        >
                          <img
                            src={preset.preview}
                            alt={preset.name}
                            className="pixelated h-11 w-11 rounded bg-[#101319]"
                          />
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="flex flex-col gap-3 rounded-xl border border-line bg-surface-2/40 p-3">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="eyebrow">参数生成器</span>
                      <Segmented options={CROSSHAIR_STYLE_OPTIONS} value={genStyle} onChange={setGenStyle} size="sm" />
                    </div>
                    <div className="flex flex-col gap-2.5">
                      <Slider label="臂长" value={genLength} onChange={setGenLength} min={1} max={7} />
                      <Slider label="粗细" value={genThickness} onChange={setGenThickness} min={1} max={3} />
                      <Slider label="间隙" value={genGap} onChange={setGenGap} min={0} max={4} />
                    </div>
                    <Switch checked={genOutline} onChange={setGenOutline} label="自动黑边描边" />
                    <Button variant="secondary" size="sm" onClick={() => void generate()}>
                      <WandSparkles size={13} />
                      生成到画布
                    </Button>
                  </div>
                </div>
              </div>
            </Panel>
          </Reveal>

          <Reveal index={1}>
            <Panel className="p-5">
              <SectionHeader
                eyebrow="SHADERS"
                title="附魔光效与线条"
                description="自定义附魔流光、鱼竿线与方块选框的配色和线宽。"
              />
              <FeaturePreview state={previewState} tab="glint" title="附魔流光" detail="同时查看流光颜色、鱼竿线和方块选框。" />
              <div className="mt-4 flex flex-col gap-2.5">
                <LineRow
                  label="附魔光效"
                  enabled={enableGlint}
                  onEnabled={setEnableGlint}
                  color={glintColor}
                  onColor={setGlintColor}
                  rainbow={rainbowGlint}
                  onRainbow={setRainbowGlint}
                />
                <LineRow
                  label="鱼竿线"
                  enabled={enableFishing}
                  onEnabled={setEnableFishing}
                  color={fishingColor}
                  onColor={setFishingColor}
                  rainbow={fishingRainbow}
                  onRainbow={setFishingRainbow}
                  width={fishingWidth}
                  onWidth={setFishingWidth}
                />
                <LineRow
                  label="方块选框"
                  enabled={enableOutline}
                  onEnabled={setEnableOutline}
                  color={outlineColor}
                  onColor={setOutlineColor}
                  rainbow={outlineRainbow}
                  onRainbow={setOutlineRainbow}
                  width={outlineWidth}
                  onWidth={setOutlineWidth}
                />
              </div>
            </Panel>
          </Reveal>

          <Reveal index={1}>
            <Panel className="p-5">
              <SectionHeader
                eyebrow="LIGHTNING OVERLAY"
                title="星空闪电覆盖包"
                description="内置 8 种特效方案与 18 款配色预设，生成原版 rendertype_lightning 星空核心着色器。"
                actions={
                  <Button size="sm" variant="secondary" onClick={enterLightning}>
                    打开调参器
                    <ChevronRight size={14} />
                  </Button>
                }
              />
              <div className="mt-4 grid grid-cols-1 items-center gap-4 sm:grid-cols-[minmax(0,1.2fr)_minmax(0,1fr)]">
                <LightningPreview options={lightningOptions} target={target} compact />
                <div className="flex min-w-0 flex-col gap-3">
                  <Switch
                    checked={enableLightning}
                    onChange={setEnableLightning}
                    label="启用星空闪电"
                    description="勾选后随覆盖包一并导出，也可在调参器中单独导出。"
                  />
                  <div className="flex flex-wrap gap-1.5">
                    <Badge tone={enableLightning ? "accent" : "neutral"}>
                      <Zap size={10} />
                      {lightningSchemeLabel(lightningOptions.scheme)}
                    </Badge>
                    <Badge tone="neutral">{lightningPresetLabel(lightningOptions.preset_id)}</Badge>
                    <Badge tone="neutral">1.17+ 核心着色器</Badge>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <Button size="sm" variant="secondary" onClick={enterLightning}>
                      进入调参界面
                      <ChevronRight size={13} />
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      disabled={busy}
                      onClick={() => void handleExportLightningStandalone()}
                    >
                      <Download size={13} />
                      单独导出
                    </Button>
                  </div>
                </div>
              </div>
            </Panel>
          </Reveal>

          <Reveal index={2}>
            <Panel className="p-5">
              <SectionHeader
                eyebrow="PVP HUD"
                title="7 项内置 PVP HUD"
                description="点选需要注入的 HUD 模块，生成时一并写入覆盖包。"
              />
              <FeaturePreview state={previewState} tab="hud" title="PVP HUD" detail={`${Object.values(hud).filter(Boolean).length} / 7 项已启用，昵称底色也会应用到预览。`} />
              <div className="mt-4 grid grid-cols-2 gap-2.5 sm:grid-cols-4">
                {HUD_TILES.map((tile) => {
                  const Icon = tile.icon;
                  const active = hud[tile.key];
                  return (
                    <button
                      key={tile.key}
                      type="button"
                      onClick={() => toggleHud(tile.key)}
                      className={clsx(
                        "pressable relative flex flex-col items-start gap-2 rounded-xl border p-3 text-left",
                        active ? "border-accent/60 bg-accent/10" : "border-line bg-surface-2/40 hover:border-line-strong",
                      )}
                    >
                      <span
                        className={clsx(
                          "flex h-8 w-8 items-center justify-center rounded-lg border",
                          active ? "border-accent/30 bg-accent/15 text-accent" : "border-line bg-surface-2 text-muted",
                        )}
                      >
                        <Icon size={15} />
                      </span>
                      <span className="min-w-0">
                        <span className="block truncate text-[12px] font-medium text-ink">{tile.label}</span>
                        <span className="block truncate text-[10px] text-faint">{tile.tag}</span>
                      </span>
                      <span
                        className={clsx(
                          "absolute right-2.5 top-2.5 flex h-4 w-4 items-center justify-center rounded-full border",
                          active ? "border-accent bg-accent text-accent-ink" : "border-line-strong",
                        )}
                      >
                        {active && <Check size={10} strokeWidth={3} />}
                      </span>
                    </button>
                  );
                })}
              </div>
              <AnimatePresence initial={false}>
                {hud.highlightNames && (
                  <motion.div
                    initial={{ opacity: 0, height: 0 }}
                    animate={{ opacity: 1, height: "auto" }}
                    exit={{ opacity: 0, height: 0 }}
                    transition={{ duration: 0.2, ease: EASE }}
                    className="overflow-hidden"
                  >
                    <div className="mt-3 flex flex-wrap items-center gap-3 rounded-xl border border-line bg-surface-2/30 px-3 py-2.5">
                      <span className="text-[12px] text-muted">昵称底色</span>
                      <ColorField value={hudNameBg} onChange={setHudNameBg} />
                    </div>
                  </motion.div>
                )}
              </AnimatePresence>
            </Panel>
          </Reveal>
        </div>

        <div className="flex min-w-0 flex-col gap-5">
          <Reveal index={3}>
              <Panel className="p-5">
                <SectionHeader eyebrow="OUTPUT" title="输出与封面" description="设置生成路径、包简介与封面图标。" />
                <FeaturePreview state={previewState} tab="cover" title="资源包封面" detail={`目标版本 ${target} · 包简介和图标实时同步。`} />
                <div className="mt-4 flex flex-col gap-3">
                  <Field label="输出路径" hint=".zip">
                    <div className="flex gap-2">
                      <Input
                        value={outputPath}
                        onChange={(event) => setOutputPath(event.target.value)}
                        placeholder="输出覆盖包 zip 路径"
                        className="mono min-w-0 flex-1 text-[12px]"
                      />
                      <Button variant="secondary" onClick={() => void browseOutput()} className="flex-none">
                        <FolderOpen size={14} />
                        浏览
                      </Button>
                    </div>
                  </Field>
                  <Field label="包简介" hint="支持 § 与 &#RRGGBB">
                    <Input
                      value={description}
                      onChange={(event) => setDescription(event.target.value)}
                      placeholder="包简介（支持 § 颜色码）"
                    />
                  </Field>
                  <Field label="封面图标" hint="PNG / JPG">
                    <div className="flex items-center gap-3">
                      <button
                        type="button"
                        onClick={() => void browseIcon()}
                        className="flex h-12 w-12 flex-none items-center justify-center overflow-hidden rounded-xl border border-line-strong bg-surface-2"
                      >
                        {iconPreview ? (
                          <img src={iconPreview} alt="封面预览" className="h-full w-full object-cover" />
                        ) : (
                          <ImageIcon size={18} className="text-faint" />
                        )}
                      </button>
                      <Button variant="secondary" size="sm" onClick={() => void browseIcon()}>
                        <ImageIcon size={13} />
                        选择图标 (PNG/JPG)
                      </Button>
                    </div>
                  </Field>
                </div>
              </Panel>
            </Reveal>

            <Reveal index={4}>
              <Panel className="p-5">
                <SectionHeader
                  eyebrow="BUILD STATUS"
                  title="生成状态"
                  actions={
                    <Dot
                      tone={busy ? "accent" : error ? "danger" : result ? "success" : "neutral"}
                      pulse={busy}
                    />
                  }
                />
                <div className="mt-4 flex flex-col gap-3">
                  {busy ? (
                    <>
                      <div className="flex items-center gap-2 text-[12.5px] text-ink">
                        <Spinner size={14} />
                        {stage || "正在生成…"}
                      </div>
                      <ProgressBar value={percent} indeterminate={percent == null} />
                      <Button variant="ghost" size="sm" onClick={() => void cancel()} className="self-start">
                        <X size={13} />
                        取消任务
                      </Button>
                    </>
                  ) : error ? (
                    <div className="flex items-start gap-2 rounded-xl border border-danger/25 bg-danger/10 px-3 py-2.5 text-[12px] text-danger">
                      <AlertTriangle size={14} className="mt-0.5 flex-none" />
                      <span className="min-w-0">{error}</span>
                    </div>
                  ) : result ? (
                    <div className="flex flex-col gap-2">
                      <div className="flex items-center gap-2 text-[12.5px] text-ink">
                        <CheckCircle2 size={15} className="text-ok" />
                        覆盖包生成成功
                      </div>
                      <div className="flex flex-wrap items-center gap-2">
                        <Badge tone="accent">{result.report.output_file_count} 个文件</Badge>
                        <Badge tone={result.verification.passed ? "success" : "danger"}>
                          {result.verification.passed ? (
                            <>
                              <Check size={11} />
                              校验通过
                            </>
                          ) : (
                            <>
                              <XCircle size={11} />
                              校验存在失败
                            </>
                          )}
                        </Badge>
                      </div>
                      <div className="mono truncate text-[11px] text-faint" title={result.output_path}>
                        {result.output_path}
                      </div>
                    </div>
                  ) : (
                    <div className="flex items-start gap-2 text-[12px] leading-relaxed text-faint">
                      <Info size={14} className="mt-0.5 flex-none" />
                      尚未生成覆盖包。配置完成后点击右上角「生成覆盖包」。
                    </div>
                  )}
                </div>
              </Panel>
            </Reveal>

          <Reveal index={5}>
            <Panel className="p-5">
              <SectionHeader
                eyebrow="CUSTOM ITEMS"
                title="单物品缩放 / 描边 / 改名"
                description="为单个物品添加独立规则。"
              />
              <FeaturePreview state={previewState} tab="item" title="单物品外观" detail="物品图标、GUI / 手持缩放、描边和自定义名称会同步显示。" />
              <div className="mt-4 flex flex-col gap-3">
                <Field label="搜索物品" hint="中英文 / ID">
                  <div className="relative">
                    <Search size={13} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-faint" />
                    <Input
                      value={itemQuery}
                      onChange={(event) => setItemQuery(event.target.value)}
                      placeholder="搜索物品（中英文 / ID）"
                      className="input-icon-left"
                    />
                  </div>
                </Field>
                <Field label="匹配结果" hint={`${searchResults.length} 项`}>
                  <div className="scroll-area max-h-[168px] overflow-y-auto rounded-xl border border-line bg-surface-2/30 p-1">
                    {searchResults.length === 0 ? (
                      <div className="px-3 py-6 text-center text-[12px] text-faint">没有匹配的物品</div>
                    ) : (
                      searchResults.map((item) => (
                        <button
                          key={item.id}
                          type="button"
                          onClick={() => setSelectedItem(item)}
                          className={clsx(
                            "flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left transition-colors",
                            selectedItem?.id === item.id ? "bg-accent/10 text-ink" : "text-muted hover:bg-surface-2",
                          )}
                        >
                          <span className="min-w-0 flex-1 truncate text-[12px]">
                            {item.chinese} <span className="text-faint">({item.english} · {item.id})</span>
                          </span>
                          {selectedItem?.id === item.id && <Check size={12} className="flex-none text-accent" />}
                        </button>
                      ))
                    )}
                  </div>
                </Field>
                <div className="grid grid-cols-2 gap-3">
                  <Slider
                    label="GUI 缩放"
                    value={guiScale}
                    onChange={setGuiScale}
                    min={0.25}
                    max={4}
                    step={0.05}
                    format={(value) => value.toFixed(2)}
                  />
                  <Slider
                    label="手持缩放"
                    value={handScale}
                    onChange={setHandScale}
                    min={0.25}
                    max={4}
                    step={0.05}
                    format={(value) => value.toFixed(2)}
                  />
                </div>
                <div className="flex flex-wrap items-center gap-3">
                  <div className="w-[84px] flex-none">
                    <Switch checked={itemOutlineEnabled} onChange={setItemOutlineEnabled} label="描边" />
                  </div>
                  <ColorField value={itemOutlineHex} onChange={setItemOutlineHex} disabled={!itemOutlineEnabled} />
                  <div className="w-[84px] flex-none">
                    <Switch checked={itemOutlineRainbow} onChange={setItemOutlineRainbow} label="彩虹" />
                  </div>
                </div>
                <Field label="重命名（可选）">
                  <Input
                    value={itemRename}
                    onChange={(event) => setItemRename(event.target.value)}
                    placeholder="自定义显示名"
                  />
                </Field>
                <Button variant="secondary" onClick={addRule} disabled={!selectedItem}>
                  <Plus size={14} />
                  添加规则
                </Button>
                <div className="flex flex-col gap-2">
                  <AnimatePresence initial={false}>
                    {rules.map((rule, index) => (
                      <motion.div
                        key={`${rule.item_id}-${index}`}
                        layout
                        initial={{ opacity: 0, y: -6 }}
                        animate={{ opacity: 1, y: 0 }}
                        exit={{ opacity: 0, x: 12 }}
                        transition={{ duration: 0.18, ease: EASE }}
                        className="flex items-center gap-2 rounded-xl border border-line bg-surface-2/40 px-3 py-2"
                      >
                        <span className="min-w-0 flex-1 truncate text-[11.5px] text-muted">{ruleSummary(rule)}</span>
                        <IconButton label="移除规则" onClick={() => setRules((prev) => prev.filter((_, i) => i !== index))}>
                          <Trash2 size={13} />
                        </IconButton>
                      </motion.div>
                    ))}
                  </AnimatePresence>
                  {rules.length === 0 && (
                    <div className="rounded-xl border border-dashed border-line px-3 py-4 text-center text-[11.5px] text-faint">
                      尚未添加规则
                    </div>
                  )}
                </div>
              </div>
            </Panel>
          </Reveal>

          <Reveal index={6}>
            <Panel className="p-5">
              <SectionHeader
                eyebrow="COMPAT & DEPLOY"
                title="跨协议 / 部署"
                description="协议补全、下界合金合成与客户端部署。"
              />
              <div className="mt-4 rounded-xl border border-line bg-surface-2/30 p-3" aria-live="polite">
                <div className="text-[12px] font-medium text-ink">兼容与部署配置</div>
                <div className="mt-2 flex flex-wrap gap-1.5 text-[11px] text-muted">
                  {[
                    viaItems && "ViaItems",
                    viaSounds && "ViaSounds",
                    autoNetherite && "自动合成下界合金",
                    autoNetheriteSword && "下界合金剑",
                    fixModelIntegrity && "模型完整性修复",
                    `天空：${SKY_OPTIONS.find((option) => option.value === skyRuntime)?.label ?? skyRuntime}`,
                  ].filter((label): label is string => typeof label === "string").map((label) => <span key={label} className="rounded-md bg-surface-3 px-2 py-1">{label}</span>)}
                  {!viaItems && !viaSounds && !autoNetherite && !autoNetheriteSword && !fixModelIntegrity && (
                    <span>未启用额外兼容选项</span>
                  )}
                </div>
                <div className="mt-2 break-all text-[10px] text-faint">{clientDir.trim() || "尚未选择客户端目录"}</div>
              </div>
              <div className="mt-4 flex flex-col gap-3">
                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                  <Switch checked={viaItems} onChange={setViaItems} label="ViaItems 高版物品模型补全" />
                  <Switch checked={viaSounds} onChange={setViaSounds} label="ViaSounds 高版音效补全" />
                  <Switch checked={autoNetherite} onChange={setAutoNetherite} label="自动合成下界合金" />
                  <Switch checked={autoNetheriteSword} onChange={setAutoNetheriteSword} label="包含下界合金剑" />
                  <Switch checked={fixModelIntegrity} onChange={setFixModelIntegrity} label="修复模型完整性" />
                </div>
                <Field label="天空运行时">
                  <Select value={skyRuntime} onChange={(event) => setSkyRuntime(event.target.value as SkyTargetRuntime)}>
                    {SKY_OPTIONS.map((option) => (
                      <option key={option.value} value={option.value}>
                        {option.label}
                      </option>
                    ))}
                  </Select>
                </Field>
                <Field label="客户端目录" hint="网易 1.20.1 / 1.21">
                  <Input
                    value={clientDir}
                    onChange={(event) => setClientDir(event.target.value)}
                    placeholder="留空后点击自动探测"
                  />
                </Field>
                {clientCandidates.length > 1 && (
                  <div className="flex flex-col gap-1 rounded-xl border border-line bg-surface-2/30 p-1.5">
                    <div className="px-1.5 pt-0.5 text-[10.5px] text-faint">
                      检测到 {clientCandidates.length} 个客户端，选择要部署的一个
                    </div>
                    {clientCandidates.map((candidate) => {
                      const selected = clientDir === candidate.path;
                      return (
                        <button
                          key={candidate.path}
                          type="button"
                          onClick={() => setClientDir(candidate.path)}
                          className={clsx(
                            "pressable flex items-center gap-2 rounded-lg px-2 py-1.5 text-left",
                            selected ? "bg-accent/10" : "hover:bg-surface-2",
                          )}
                        >
                          <span className="flex h-5 w-5 flex-none items-center justify-center">
                            {selected ? (
                              <Check size={13} className="text-accent" />
                            ) : (
                              <span className="h-1.5 w-1.5 rounded-full bg-faint/50" />
                            )}
                          </span>
                          <span className="mono min-w-0 flex-1 truncate text-[11px] text-muted">{candidate.path}</span>
                          <span className="flex-none text-[10px] text-faint">
                            {clientKind(candidate.path)} · {candidate.version}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}
                <div className="flex flex-wrap gap-2">
                  <Button variant="secondary" onClick={() => void discover()}>
                    <Radar size={14} />
                    自动探测
                  </Button>
                  <Button
                    variant="secondary"
                    onClick={() => void deploy()}
                    disabled={deploying || !clientDir.trim()}
                  >
                    {deploying ? <Spinner size={14} /> : <Rocket size={14} />}
                    安全部署到客户端
                  </Button>
                </div>
              </div>
            </Panel>
          </Reveal>
        </div>
      </div>
      </div>
      )}
    </div>
  );
}

