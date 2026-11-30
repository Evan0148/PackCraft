import { useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import clsx from "clsx";
import {
  AlertTriangle,
  Archive,
  Boxes,
  CheckCircle2,
  ChevronDown,
  CircleDashed,
  CloudSun,
  Code2,
  FileArchive,
  FileJson,
  FolderOpen,
  Gauge,
  Image as ImageIcon,
  Layers,
  Loader2,
  Music,
  Play,
  ShieldCheck,
  Sparkles,
  Type,
  Wand2,
  X,
} from "lucide-react";
import { PageHeader } from "../components/PageHeader";
import { DropZone } from "../components/DropZone";
import { VersionPicker } from "../components/VersionPicker";
import { ColorField } from "../components/ColorField";
import {
  Badge,
  Button,
  CheckRow,
  Collapsible,
  Field,
  Input,
  Panel,
  ProgressBar,
  ProgressRing,
  SectionHeader,
  Select,
  Spinner,
  Switch,
} from "../components/ui";
import { invoke, listen, toJobFailure } from "../lib/bridge";
import { basename, dirname, joinPath, normalizeHex, normalizePath, stripExtension, uid } from "../lib/format";
import { navigate } from "../lib/nav";
import {
  STAGE_LABEL,
  STAGE_ORDER,
  SKY_MODE_LABEL,
  type AnalyzeResponse,
  type ConversionResult,
  type ConversionStage,
  type ConvertOptions,
  type JobProgressEvent,
  type SkyTargetRuntime,
} from "../lib/types";
import { useApp } from "../store/app";
import { describePlan } from "./convert/plan";

const SKY_OPTIONS: SkyTargetRuntime[] = ["Preserve", "Auto", "Optifine", "FabricSkyBoxes", "Nuit"];

interface Trait {
  icon: typeof Wand2;
  label: string;
  value: string;
  tone?: "accent" | "warn" | "violet" | "info";
}

export function ConvertPage() {
  const settings = useApp((s) => s.settings);
  const targets = useApp((s) => s.targets);
  const ready = useApp((s) => s.ready);
  const setLastResult = useApp((s) => s.setLastResult);
  const toast = useApp((s) => s.toast);
  const patchSettings = useApp((s) => s.patchSettings);
  const persistSettings = useApp((s) => s.persistSettings);

  const [inputPath, setInputPath] = useState("");
  const [outputPath, setOutputPath] = useState("");
  const [prefix, setPrefix] = useState("");
  const [target, setTarget] = useState("1.21.10");
  const [keepCit, setKeepCit] = useState(false);
  const [dryRun, setDryRun] = useState(false);

  const [skyMode, setSkyMode] = useState<SkyTargetRuntime>("Preserve");
  const [fixIntegrity, setFixIntegrity] = useState(false);
  const [netherite, setNetherite] = useState(false);
  const [netheriteSword, setNetheriteSword] = useState(false);
  const [viaItems, setViaItems] = useState(false);
  const [viaSounds, setViaSounds] = useState(false);
  const [backups, setBackups] = useState(false);
  const [glintColor, setGlintColor] = useState("#FF66CC");
  const [rainbowGlint, setRainbowGlint] = useState(false);
  const [rainbowFishing, setRainbowFishing] = useState(false);
  const [rainbowOutline, setRainbowOutline] = useState(false);
  const [deployAudio, setDeployAudio] = useState(false);
  const [clientDir, setClientDir] = useState("");
  const [fontSize, setFontSize] = useState<number | "">("");
  const [advanced, setAdvanced] = useState(false);

  const [analysis, setAnalysis] = useState<AnalyzeResponse | null>(null);
  const [analyzing, setAnalyzing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<JobProgressEvent | null>(null);
  const [result, setResult] = useState<ConversionResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const reduce = Boolean(useReducedMotion());

  const jobRef = useRef<string | null>(null);
  const lastSuggested = useRef("");
  const hydrated = useRef(false);

  useEffect(() => {
    if (!ready || hydrated.current) return;
    hydrated.current = true;
    setTarget(settings.target || "1.21.10");
    setPrefix(settings.lastPrefix);
    setKeepCit(settings.keepOptifineCit);
  }, [ready, settings]);

  const suggestOutput = (path: string, version: string) => {
    if (!path) return "";
    const dir = settings.defaultOutputDirectory || dirname(path);
    return joinPath(dir, `${stripExtension(basename(path))}-${version || "converted"}.zip`);
  };

  useEffect(() => {
    if (!inputPath) return;
    setOutputPath((prev) => {
      if (!prev || prev === lastSuggested.current) {
        const next = suggestOutput(inputPath, target);
        lastSuggested.current = next;
        return next;
      }
      return prev;
    });
  }, [inputPath, target, settings.defaultOutputDirectory]);

  const analyzePath = async (path: string) => {
    if (!path) return;
    setAnalyzing(true);
    setError(null);
    try {
      const response = await invoke<AnalyzeResponse>("analyze", { inputPath: path });
      setAnalysis(response);
    } catch (err) {
      const failure = toJobFailure(err);
      setAnalysis(null);
      setError(failure.message);
      toast("error", "分析失败", failure.message);
    } finally {
      setAnalyzing(false);
    }
  };

  const applyInput = (path: string) => {
    if (!path) return;
    setInputPath(path);
    setResult(null);
    setProgress(null);
    setError(null);
    void analyzePath(path);
  };

  useEffect(() => {
    const onDrop = (event: Event) => {
      const paths = (event as CustomEvent<string[]>).detail ?? [];
      if (paths[0]) {
        setInputPath(paths[0]);
        setResult(null);
        setProgress(null);
        setError(null);
        void analyzePath(paths[0]);
      }
    };
    window.addEventListener("rpc-file-drop", onDrop);
    return () => window.removeEventListener("rpc-file-drop", onDrop);
  }, []);

  const pickFile = async () => {
    const path = await invoke<string | null>("pick_file", { filters: ["zip", "rar"] });
    if (path) applyInput(path);
  };

  const pickFolder = async () => {
    const path = await invoke<string | null>("pick_directory", { title: "选择资源包目录" });
    if (path) applyInput(path);
  };

  const browseOutput = async () => {
    const path = await invoke<string | null>("pick_save_path", {
      defaultName: basename(outputPath) || "converted.zip",
      extension: "zip",
    });
    if (path) setOutputPath(path);
  };

  const discoverClient = async () => {
    const found = await invoke<string[]>("discover_clients", { hint: clientDir || null });
    if (found[0]) {
      setClientDir(found[0]);
      toast("success", "已探测到客户端", found[0]);
    } else {
      toast("info", "未探测到客户端", "请手动填写布吉岛 1.20.1 客户端目录。");
    }
  };

  const canRun = Boolean(inputPath) && Boolean(target) && (dryRun || Boolean(outputPath)) && !busy;

  const planItems = describePlan(analysis, {
    target,
    targetInfo: targets.find((item) => item.version === target),
    keepCit,
    dryRun,
    skyMode,
    fixIntegrity,
    netherite,
    netheriteSword,
    viaItems,
    viaSounds,
    fontSize,
  });

  const run = async () => {
    if (!canRun) return;
    const jobId = uid();
    jobRef.current = jobId;
    setBusy(true);
    setError(null);
    setResult(null);
    setProgress({ jobId, stage: "Analyzing", message: "准备转换…", percent: null });

    const unlisten = await listen<JobProgressEvent>("job-progress", (event) => {
      if (event.jobId === jobId) setProgress(event);
    });

    const hasGlint = Boolean(glintColor.trim()) || rainbowGlint;
    const options: ConvertOptions = {
      input_path: inputPath,
      output_path: dryRun ? null : outputPath,
      target,
      prefix: prefix.trim() ? prefix.trim() : null,
      report_path: null,
      dry_run: dryRun,
      keep_optifine_cit: keepCit,
      verbose: false,
      fix_model_integrity: fixIntegrity,
      auto_netherite: netherite || netheriteSword,
      auto_netherite_sword: netheriteSword,
      sky_runtime: skyMode,
      glint: hasGlint
        ? { color_hex: rainbowGlint ? null : normalizeHex(glintColor), rainbow: rainbowGlint, restore_vanilla: false }
        : null,
      lines:
        rainbowFishing || rainbowOutline
          ? {
              fishing_color_hex: null,
              outline_color_hex: null,
              fishing_rainbow: rainbowFishing,
              outline_rainbow: rainbowOutline,
              fishing_width: null,
              outline_width: null,
            }
          : null,
      crosshair: null,
      builtin_hud: null,
      custom_items: null,
      enable_via_items: viaItems,
      enable_via_sounds: viaSounds,
      deploy_client_audio: deployAudio,
      client_directory: deployAudio && clientDir.trim() ? clientDir.trim() : null,
      record_backups: backups,
      description: null,
      icon_path: null,
      font_size: fontSize === "" ? null : Number(fontSize),
    };

    try {
      const response = await invoke<ConversionResult>("convert", { options, jobId });
      setResult(response);
      setLastResult(response);
      setProgress({ jobId, stage: "Done", message: "转换完成", percent: 100 });
      toast(
        "success",
        dryRun ? "分析完成（dry-run）" : "转换完成",
        `物品 ${response.report.items_migrated.length} · 降级 ${response.report.dropped_features.length} · 警告 ${response.report.warnings.length}`,
      );
      patchSettings({ lastPrefix: prefix, target, keepOptifineCit: keepCit });
      void persistSettings();
    } catch (err) {
      const failure = toJobFailure(err);
      if (failure.kind === "cancelled") {
        toast("info", "已取消", failure.message);
        setProgress(null);
      } else {
        setError(failure.message);
        toast("error", "转换失败", failure.message);
      }
    } finally {
      unlisten();
      setBusy(false);
      jobRef.current = null;
    }
  };

  const cancel = () => {
    if (jobRef.current) void invoke("cancel_job", { jobId: jobRef.current });
  };

  const traits = useMemo<Trait[]>(() => {
    if (!analysis) return [];
    const a = analysis.analysis;
    const list: Trait[] = [
      { icon: FileArchive, label: "文件总数", value: `${a.total_file_count}` },
      { icon: FileJson, label: "pack_format", value: a.source_pack_format != null ? `${a.source_pack_format}` : "缺失" },
    ];
    if (a.is_rar_input) list.push({ icon: Archive, label: "输入格式", value: "RAR", tone: "info" });
    if (a.has_min_format_only) list.push({ icon: FileJson, label: "格式", value: "min_format", tone: "info" });
    if (a.cit_rule_count > 0)
      list.push({ icon: Wand2, label: "OptiFine CIT", value: `${a.cit_rule_count} 条 / ${a.cit_affected_items.length} 物品` });
    if (a.override_affected_items.length > 0)
      list.push({ icon: Boxes, label: "overrides", value: `${a.override_affected_items.length} 物品` });
    if (a.native_item_definition_count > 0)
      list.push({ icon: FileJson, label: "items 定义", value: `${a.native_item_definition_count} 个` });
    if (a.shader_files.length > 0)
      list.push({ icon: Code2, label: "core shader", value: `${a.shader_files.length} 个文件` });
    if (a.has_font_override) list.push({ icon: Type, label: "字体覆盖", value: "font/default.json" });
    if (a.has_legacy_grass_refs) list.push({ icon: Layers, label: "旧版命名", value: "grass → short_grass" });
    if (a.has_format_version_fields) list.push({ icon: Layers, label: "Bedrock 遗留", value: "format_version" });
    if (a.disguised_jpeg_count > 0)
      list.push({ icon: ImageIcon, label: "伪装 JPEG", value: `${a.disguised_jpeg_count} 张`, tone: "warn" });
    if (a.non_square_panorama_count > 0)
      list.push({ icon: ImageIcon, label: "非正方形全景", value: `${a.non_square_panorama_count} 张`, tone: "warn" });
    if (a.legacy_entity_or_block_texture_count > 0)
      list.push({ icon: Boxes, label: "旧版实体贴图", value: `${a.legacy_entity_or_block_texture_count} 张` });
    if (a.optifine_ctm_count > 0)
      list.push({ icon: Layers, label: "OptiFine CTM", value: `${a.optifine_ctm_count} 组` });
    if (a.custom_sky_layer_count > 0)
      list.push({ icon: CloudSun, label: "自定义天空", value: `${a.custom_sky_layer_count} 层`, tone: "violet" });
    if (a.sound_file_count > 0) list.push({ icon: Music, label: "音效文件", value: `${a.sound_file_count} 个` });
    return list;
  }, [analysis]);

  const warnings = useMemo(() => {
    if (!analysis) return [];
    return [...analysis.analysis.warnings, ...analysis.analysis.sound_warnings];
  }, [analysis]);

  const advancedCount =
    [
      fixIntegrity,
      netherite,
      netheriteSword,
      viaItems,
      viaSounds,
      backups,
      deployAudio,
      rainbowGlint,
      rainbowFishing,
      rainbowOutline,
    ].filter(Boolean).length +
    (skyMode !== "Preserve" ? 1 : 0) +
    (fontSize !== "" ? 1 : 0);

  const currentStage = progress?.stage ?? null;
  const currentIndex = currentStage ? STAGE_ORDER.indexOf(currentStage) : -1;
  const percent = result ? 100 : progress?.percent ?? null;
  const stageText = busy
    ? progress?.message ?? "准备中…"
    : result
      ? dryRun
        ? "分析完成（dry-run），未写入文件"
        : "转换完成，输出已写入"
      : error
        ? "任务失败，查看下方错误"
        : "等待开始";

  return (
    <div className="flex flex-col gap-5">
      <PageHeader
        eyebrow="MIGRATION"
        title="转换"
        description="把旧版或高版资源包（OptiFine CIT / overrides / items 定义 / 旧着色器 / 自定义天空）双向迁移到目标版本，支持 1.6.1 – 26.4。"
        meta={
          <>
            <Badge tone="accent">{target}</Badge>
            {analysis && <Badge tone="success">已分析</Badge>}
            {analysis?.analysis.is_rar_input && <Badge tone="info">RAR</Badge>}
            <span className="text-[11px] text-faint">输出与 CLI 字节一致</span>
          </>
        }
        actions={
          result ? (
            <Button variant="secondary" onClick={() => navigate("report")}>
              <ShieldCheck size={14} />
              查看报告
            </Button>
          ) : undefined
        }
      />

      <div className="grid grid-cols-1 gap-5 @min-[860px]:grid-cols-[minmax(0,1fr)_340px]">
        <div className="flex min-w-0 flex-col gap-5">
          <DropZone
            value={inputPath}
            onPick={() => void pickFile()}
            onAnalyze={() => void analyzePath(inputPath)}
            onClear={() => {
              setInputPath("");
              setAnalysis(null);
              setOutputPath("");
              setResult(null);
              setProgress(null);
              setError(null);
            }}
            busy={analyzing}
            analyzing={analyzing}
          />

          <div className="flex gap-2">
            <div className="relative min-w-0 flex-1">
              <Input
                value={inputPath}
                placeholder="输入包路径（zip / rar 或解包目录）"
                className="mono input-icon-left text-[12px]"
                onChange={(event) => {
                  setInputPath(event.target.value);
                  setAnalysis(null);
                }}
                onBlur={() => setInputPath((prev) => normalizePath(prev))}
                onKeyDown={(event) => {
                  if (event.key === "Enter") void analyzePath(inputPath);
                }}
              />
              <Archive size={14} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-faint" />
            </div>
            <Button variant="secondary" onClick={() => void pickFile()}>
              <FolderOpen size={14} />
              文件
            </Button>
            <Button variant="ghost" onClick={() => void pickFolder()}>
              目录
            </Button>
            <Button variant="secondary" onClick={() => void analyzePath(inputPath)} disabled={!inputPath || analyzing}>
              {analyzing ? <Spinner size={13} /> : <Gauge size={14} />}
              分析
            </Button>
          </div>

          <Panel className="overflow-hidden">
            <div className="flex items-center justify-between gap-4 border-b border-line px-5 py-4">
              <SectionHeader
                eyebrow="ANALYSIS"
                title="输入包探测"
                description={analysis ? undefined : "选择或拖入资源包后自动分析，转换前就能看到会动哪些文件。"}
              />
              {analysis && (
                <Badge tone={warnings.length ? "warn" : "success"}>
                  {warnings.length ? `${warnings.length} 条提示` : "无异常"}
                </Badge>
              )}
            </div>

            <AnimatePresence mode="wait">
              {analysis ? (
                <motion.div
                  key={analysis.analysis.input_path}
                  initial={{ opacity: 0, y: 8 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
                  className="p-5"
                >
                  <div className="flex items-start gap-4">
                    <div className="relative flex h-16 w-16 flex-none items-center justify-center overflow-hidden rounded-2xl border border-line bg-surface-2">
                      {analysis.packIcon ? (
                        <img src={analysis.packIcon} alt="pack icon" className="pixelated h-full w-full object-cover" />
                      ) : (
                        <Archive size={24} className="text-muted" />
                      )}
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-[15px] font-semibold text-ink">
                        {basename(analysis.analysis.input_path)}
                      </div>
                      <div className="mono mt-0.5 truncate text-[11px] text-faint">
                        {dirname(analysis.analysis.input_path)}
                      </div>
                      <div className="mt-2 flex flex-wrap gap-1.5">
                        <Badge tone="accent">format {analysis.analysis.source_pack_format ?? "?"}</Badge>
                        {analysis.analysis.mcmeta_present ? (
                          <Badge tone="success">mcmeta 完整</Badge>
                        ) : (
                          <Badge tone="warn">mcmeta 缺失</Badge>
                        )}
                        {analysis.analysis.pack_root_found && <Badge tone="neutral">包根已定位</Badge>}
                      </div>
                    </div>
                  </div>

                  <div className="mt-4 grid grid-cols-2 gap-2 sm:grid-cols-3">
                    {traits.map((trait) => {
                      const Icon = trait.icon;
                      return (
                        <div
                          key={`${trait.label}-${trait.value}`}
                          className="flex items-center gap-2.5 rounded-xl border border-line bg-surface-2/50 px-3 py-2.5"
                        >
                          <Icon
                            size={14}
                            className={clsx(
                              "flex-none",
                              trait.tone === "warn"
                                ? "text-warn"
                                : trait.tone === "violet"
                                  ? "text-accent-3"
                                  : trait.tone === "info"
                                    ? "text-accent-2"
                                    : "text-accent",
                            )}
                          />
                          <div className="min-w-0">
                            <div className="truncate text-[10px] uppercase tracking-wide text-faint">{trait.label}</div>
                            <div className="truncate text-[12px] font-semibold text-ink">{trait.value}</div>
                          </div>
                        </div>
                      );
                    })}
                  </div>

                  {warnings.length > 0 && (
                    <div className="mt-4 rounded-xl border border-warn/25 bg-warn/[0.06] p-3">
                      <div className="flex items-center gap-2 text-[11.5px] font-semibold text-warn">
                        <AlertTriangle size={13} />
                        探测提示
                      </div>
                      <ul className="mt-1.5 space-y-1">
                        {warnings.slice(0, 3).map((warning) => (
                          <li key={warning} className="text-[11.5px] leading-relaxed text-muted">
                            · {warning}
                          </li>
                        ))}
                      </ul>
                    </div>
                  )}

                  {analysis.skyPreview && (
                    <div className="mt-4 overflow-hidden rounded-xl border border-line">
                      <img src={analysis.skyPreview} alt="sky preview" className="h-[132px] w-full object-cover" />
                      <div className="flex items-center justify-between bg-surface-2/60 px-3 py-2 text-[11px] text-muted">
                        <span>{analysis.skyCaption ?? "天空盒预览"}</span>
                        <Badge tone="violet">panorama</Badge>
                      </div>
                    </div>
                  )}
                </motion.div>
              ) : (
                <motion.div
                  key="empty"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  className="flex flex-col items-center gap-2 px-5 py-12 text-center"
                >
                  <div className="flex h-12 w-12 items-center justify-center rounded-2xl border border-line bg-surface-2">
                    <Gauge size={20} className="text-faint" />
                  </div>
                  <div className="text-[13px] font-medium text-muted">尚未分析</div>
                  <div className="max-w-sm text-[11.5px] leading-relaxed text-faint">
                    CIT 规则、overrides、着色器、字体、旧版贴图与自定义天空都会被逐项列出，转换前心里有数。
                  </div>
                </motion.div>
              )}
            </AnimatePresence>
          </Panel>

          <Panel glow className="p-5">
            <SectionHeader
              title="转换参数"
              description="目标版本决定 items 定义、着色器体系与贴图图集的升级策略。"
              actions={
                <Badge tone="accent">
                  format {targets.find((t) => t.versions.includes(target))?.packFormat ?? "?"}
                </Badge>
              }
            />

            <div className="mt-4 grid gap-4 sm:grid-cols-2">
              <Field label="输出路径" hint={dryRun ? "dry-run 不需要输出" : "zip 输出文件"} className="sm:col-span-2">
                <div className="flex gap-2">
                  <Input
                    value={outputPath}
                    disabled={dryRun}
                    placeholder="输出 zip 路径"
                    className="mono text-[12px]"
                    onChange={(event) => setOutputPath(event.target.value)}
                    onBlur={() => setOutputPath((prev) => normalizePath(prev))}
                  />
                  <Button variant="secondary" onClick={() => void browseOutput()} disabled={dryRun}>
                    <FolderOpen size={14} />
                    浏览
                  </Button>
                </div>
              </Field>
              <Field label="目标版本" hint="按 pack_format 机制分代">
                <VersionPicker value={target} onChange={setTarget} targets={targets} />
              </Field>
              <Field label="命名空间前缀" hint="留空自动推导">
                <Input value={prefix} placeholder="例如 bw / azhe" onChange={(event) => setPrefix(event.target.value)} />
              </Field>
            </div>

            <div className="mt-4 flex flex-wrap gap-x-8 gap-y-3 rounded-xl border border-line bg-surface-2/40 px-4 py-3.5">
              <CheckRow
                checked={keepCit}
                onChange={setKeepCit}
                label="保留 optifine/cit"
                description="默认删除（1.21.4+ 由 items 定义接管）"
              />
              <CheckRow checked={dryRun} onChange={setDryRun} label="Dry-run" description="只分析并校验，不写任何文件" />
            </div>

            <button
              type="button"
              onClick={() => setAdvanced((prev) => !prev)}
              className="mt-4 flex w-full items-center justify-between rounded-xl border border-line bg-surface-2/30 px-4 py-3 text-left transition-colors hover:bg-surface-2/60"
            >
              <span className="flex items-center gap-2.5">
                <Sparkles size={14} className="text-accent" />
                <span className="text-[12.5px] font-medium text-ink">高级兼容 / 天空 / PVP 扩展</span>
                {advancedCount > 0 && <Badge tone="accent">{advancedCount} 项已启用</Badge>}
              </span>
              <ChevronDown size={15} className={clsx("text-faint transition-transform", advanced && "rotate-180")} />
            </button>

            <Collapsible open={advanced}>
              <div className="mt-4 flex flex-col gap-5 rounded-xl border border-line bg-surface-2/20 p-4">
                <Field label="自定义天空运行时" hint="仅在探测到自定义天空时生效">
                  <Select value={skyMode} onChange={(event) => setSkyMode(event.target.value as SkyTargetRuntime)}>
                    {SKY_OPTIONS.map((mode) => (
                      <option key={mode} value={mode}>
                        {SKY_MODE_LABEL[mode]}
                      </option>
                    ))}
                  </Select>
                </Field>

                <Field label="字体大小" hint="留空保持原包；8 接近原版 UI">
                  <Input
                    type="number"
                    min={6}
                    max={32}
                    step={1}
                    value={fontSize}
                    placeholder="保持原包（例如 14）"
                    onChange={(event) => {
                      const value = event.target.value;
                      setFontSize(value === "" ? "" : Number(value));
                    }}
                  />
                </Field>

                <div className="grid gap-3 sm:grid-cols-2">
                  <Switch
                    checked={fixIntegrity}
                    onChange={setFixIntegrity}
                    label="模型完整性修复"
                    description="清理模型指纹、补全断链与 blocks 图集"
                  />
                  <Switch checked={netherite} onChange={setNetherite} label="合成缺失下界合金" description="从钻石装备调色合成" />
                  <Switch checked={netheriteSword} onChange={setNetheriteSword} label="包含下界合金剑" description="额外合成剑的外观" />
                  <Switch checked={viaItems} onChange={setViaItems} label="ViaItems 补全" description="高版本物品外观" />
                  <Switch checked={viaSounds} onChange={setViaSounds} label="ViaSounds 补全" description="高版本音效" />
                  <Switch checked={backups} onChange={setBackups} label="保存原资产备份" description="写入 rpc/ 目录" />
                </div>

                <div className="h-px bg-line" />

                <div className="flex flex-col gap-3">
                  <div className="flex flex-wrap items-center gap-3">
                    <CheckRow checked={rainbowGlint} onChange={setRainbowGlint} label="彩虹附魔光效" />
                    <ColorField value={glintColor} onChange={setGlintColor} disabled={rainbowGlint} label="附魔光效颜色" />
                  </div>
                  <div className="flex flex-wrap items-center gap-6">
                    <CheckRow checked={rainbowFishing} onChange={setRainbowFishing} label="彩虹鱼竿线" />
                    <CheckRow checked={rainbowOutline} onChange={setRainbowOutline} label="彩虹方块选框" />
                  </div>
                </div>

                <div className="h-px bg-line" />

                <div className="flex flex-col gap-2">
                  <Switch
                    checked={deployAudio}
                    onChange={setDeployAudio}
                    label="导出后部署到布吉岛 1.20.1"
                    description="更新官方汉化映射与 packs 目录，仅在本机探测到客户端时执行"
                  />
                  <div className="flex gap-2">
                    <Input
                      value={clientDir}
                      placeholder="客户端路径（留空自动探测）"
                      className="mono text-[12px]"
                      onChange={(event) => setClientDir(event.target.value)}
                    />
                    <Button variant="secondary" onClick={() => void discoverClient()}>
                      探测
                    </Button>
                  </div>
                </div>
              </div>
            </Collapsible>
          </Panel>

          <Panel className="p-5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.14em] text-faint">
                <ShieldCheck size={13} className="text-accent" />
                这次会做什么
              </div>
              <span className="text-[11px] text-faint">
                {analysis ? `按包体生成 · ${planItems.length} 项` : "同一输入与参数下，GUI 与 CLI 产出的 zip 字节一致"}
              </span>
            </div>
            <ul className="mt-3 grid gap-x-6 gap-y-2 sm:grid-cols-2">
              {planItems.map((line, index) => (
                <li key={`${index}-${line}`} className="flex gap-2 text-[11.5px] leading-relaxed text-muted">
                  <span className="mt-[7px] h-1 w-1 flex-none rounded-full bg-accent/70" />
                  {line}
                </li>
              ))}
            </ul>
          </Panel>
        </div>

        <div className="flex flex-col gap-5">
          <Panel glow className="overflow-hidden">
            <div className="flex items-center justify-between border-b border-line px-5 py-4">
              <div>
                <div className="eyebrow">JOB</div>
                <div className="mt-0.5 text-[15px] font-semibold text-ink">转换任务</div>
              </div>
              <Badge tone={busy ? "accent" : result ? "success" : error ? "danger" : "neutral"}>
                {busy ? "运行中" : result ? "已完成" : error ? "失败" : "就绪"}
              </Badge>
            </div>

            <div className="flex flex-col items-center gap-3 px-5 pb-2 pt-6">
              <ProgressRing value={percent} size={126} stroke={9} indeterminate={busy && progress?.percent == null}>
                {result ? (
                  <motion.span
                    initial={reduce ? false : { opacity: 0, scale: 0.86 }}
                    animate={{ opacity: 1, scale: 1 }}
                    transition={reduce ? { duration: 0.12 } : { type: "spring", stiffness: 320, damping: 22 }}
                    className="inline-flex"
                  >
                    <CheckCircle2 size={30} className="text-accent" />
                  </motion.span>
                ) : error ? (
                  <X size={28} className="text-danger" />
                ) : busy ? (
                  <>
                    <span className="num text-[24px] font-bold text-ink">
                      {progress?.percent != null ? Math.round(progress.percent) : ""}
                    </span>
                    <span className="text-[10px] uppercase tracking-wider text-faint">
                      {progress?.percent != null ? "percent" : "working"}
                    </span>
                  </>
                ) : (
                  <>
                    <Gauge size={26} className="text-faint" />
                    <span className="mt-1 text-[10px] uppercase tracking-wider text-faint">idle</span>
                  </>
                )}
              </ProgressRing>
              <div className="min-h-[36px] text-center text-[11.5px] leading-relaxed text-muted">{stageText}</div>
              <div className="w-full">
                <ProgressBar value={percent} indeterminate={busy && progress?.percent == null} />
              </div>
            </div>

            <div className="mt-3 flex flex-col gap-2 border-t border-line px-4 pb-2 pt-3">
              {busy ? (
                <Button variant="danger" onClick={cancel} className="w-full">
                  <X size={14} />
                  取消任务
                </Button>
              ) : (
                <Button variant="primary" onClick={() => void run()} disabled={!canRun} className="w-full">
                  <Play size={14} />
                  开始转换
                </Button>
              )}
              {result && (
                <div className="grid grid-cols-2 gap-2">
                  <Button variant="secondary" size="sm" onClick={() => void invoke("open_path", { path: result.output_path })}>
                    打开输出
                  </Button>
                  <Button variant="ghost" size="sm" onClick={() => void invoke("reveal_path", { path: result.output_path })}>
                    定位文件
                  </Button>
                </div>
              )}
              <div className="text-center text-[10.5px] text-faint">
                {dryRun ? "dry-run：不会写入文件" : "确定性打包 · 先写 tmp 再原子替换"}
              </div>
            </div>

            <div className="mt-1 grid grid-cols-2 gap-x-4 gap-y-0.5 px-5 pb-3">
              {STAGE_ORDER.filter((stage) => stage !== "Done").map((stage: ConversionStage) => {
                const index = STAGE_ORDER.indexOf(stage);
                const done = result ? true : currentIndex > index;
                const active = busy && currentIndex === index;
                return (
                  <div key={stage} className="flex items-center gap-1.5 py-[3px] text-[11px]">
                    {done ? (
                      <CheckCircle2 size={11} className="flex-none text-accent" />
                    ) : active ? (
                      <Loader2 size={11} className="flex-none animate-spin text-accent-2" />
                    ) : (
                      <CircleDashed size={11} className="flex-none text-faint" />
                    )}
                    <span className={clsx("truncate", active ? "font-medium text-ink" : done ? "text-muted" : "text-faint")}>
                      {STAGE_LABEL[stage]}
                    </span>
                    {active && progress?.percent != null && (
                      <span className="num ml-auto text-[9.5px] text-faint">{Math.round(progress.percent)}%</span>
                    )}
                  </div>
                );
              })}
            </div>

            <AnimatePresence>
              {result && (
                <motion.div
                  initial={{ opacity: 0, y: 6 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0 }}
                  className="mx-4 mb-3 rounded-xl border border-accent/25 bg-accent/[0.06] p-3"
                >
                  <div className="text-[10px] font-semibold uppercase tracking-[0.14em] text-faint">输出</div>
                  <button
                    type="button"
                    className="mono mt-1 block w-full truncate text-left text-[11px] text-accent hover:underline"
                    title={result.output_path}
                    onClick={() => void invoke("reveal_path", { path: result.output_path })}
                  >
                    {result.output_path}
                  </button>
                  <div className="mt-2.5 grid grid-cols-3 gap-2 text-center">
                    {[
                      ["物品", result.report.items_migrated.length],
                      ["降级", result.report.dropped_features.length],
                      ["警告", result.report.warnings.length],
                    ].map(([label, value]) => (
                      <div key={String(label)} className="rounded-lg bg-canvas/30 px-1 py-1.5">
                        <div className="num text-[14px] font-semibold text-ink">{value}</div>
                        <div className="text-[9.5px] uppercase tracking-wider text-faint">{label}</div>
                      </div>
                    ))}
                  </div>
                </motion.div>
              )}
            </AnimatePresence>

            {error && (
              <div className="mx-4 mb-3 rounded-xl border border-danger/30 bg-danger/[0.07] p-3">
                <div className="flex items-center gap-2 text-[11px] font-semibold text-danger">
                  <AlertTriangle size={12} />
                  错误
                </div>
                <div className="mt-1 break-words text-[11px] leading-relaxed text-muted">{error}</div>
              </div>
            )}
          </Panel>
        </div>
      </div>
    </div>
  );
}

