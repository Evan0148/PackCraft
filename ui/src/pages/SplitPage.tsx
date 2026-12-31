import { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import clsx from "clsx";
import {
  ArrowLeft,
  Boxes,
  ChevronRight,
  FolderOpen,
  PackageOpen,
  ScanSearch,
  Scissors,
} from "lucide-react";
import { DropZone } from "../components/DropZone";
import { PageHeader } from "../components/PageHeader";
import type { IslandParent } from "../components/Sidebar";
import { VersionPicker } from "../components/VersionPicker";
import {
  Badge,
  Button,
  CheckRow,
  EmptyState,
  Field,
  Input,
  Modal,
  Panel,
  SectionHeader,
  Spinner,
  Switch,
} from "../components/ui";
import { invoke, listen, toJobFailure } from "../lib/bridge";
import { dirname, formatBytes, normalizePath } from "../lib/format";
import type {
  JobProgressEvent,
  SplitAnalysis,
  SplitGroup,
  SplitOptions,
  SplitResult,
} from "../lib/types";
import { useApp } from "../store/app";
import { SplitBlocksView } from "./split/SplitBlocksView";
import "./split/splitAnimations.css";

const GROUP_LABEL: Record<SplitGroup, string> = {
  crosshair: "准星",
  sky: "天空",
  glint: "附魔流光",
  lines: "鱼竿线 / 选框",
  hud: "PVP HUD",
  font: "字体",
  cit: "CIT / 物品",
  sound: "音效",
  blocks: "方块类",
};

type TitlePhase = "main" | "exiting-in" | "blocks" | "exiting-out";

export function SplitPage({
  onIslandChange,
}: {
  onIslandChange?: (island: IslandParent | null) => void;
}) {
  const targets = useApp((s) => s.targets);
  const settings = useApp((s) => s.settings);
  const toast = useApp((s) => s.toast);

  const [inputPath, setInputPath] = useState("");
  const [target, setTarget] = useState(settings.target || "1.21.11");
  const [analysis, setAnalysis] = useState<SplitAnalysis | null>(null);
  const [selected, setSelected] = useState<Set<SplitGroup>>(() => new Set());
  const [selectedBlocks, setSelectedBlocks] = useState<Set<string>>(() => new Set());
  const [blockPreviews, setBlockPreviews] = useState<Record<string, string>>({});
  const [separate, setSeparate] = useState(true);
  const [outputDir, setOutputDir] = useState(settings.defaultOutputDirectory || "");
  const [description, setDescription] = useState("");
  const [analyzing, setAnalyzing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<JobProgressEvent | null>(null);
  const [result, setResult] = useState<SplitResult | null>(null);
  const [error, setError] = useState("");
  const [citConfirmOpen, setCitConfirmOpen] = useState(false);

  const [view, setView] = useState<"main" | "blocks">("main");
  const [titlePhase, setTitlePhase] = useState<TitlePhase>("main");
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

  const exitBlocks = useCallback(() => {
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

  const enterBlocks = useCallback(() => {
    if (!analysis || analysis.blocks.length === 0) return;
    clearPhaseTimer();
    setHasTransitioned(true);
    onIslandChange?.({
      page: "split",
      backLabel: "返回",
      onBack: exitBlocks,
    });
    if (reduce) {
      setView("blocks");
      setTitlePhase("blocks");
      setContentVisible(true);
      setSectionKey((k) => k + 1);
      resetScrollTop();
      return;
    }
    setTitlePhase("exiting-in");
    setView("blocks");
    setContentVisible(false);
    resetScrollTop();
    phaseTimerRef.current = window.setTimeout(() => {
      setTitlePhase("blocks");
      setContentVisible(true);
      setSectionKey((k) => k + 1);
      phaseTimerRef.current = null;
    }, 220);
  }, [analysis, exitBlocks, onIslandChange, reduce]);

  useEffect(() => {
    return () => {
      clearPhaseTimer();
      onIslandChange?.(null);
    };
  }, [onIslandChange]);

  useEffect(() => {
    if (view !== "blocks") return undefined;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        exitBlocks();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [exitBlocks, view]);

  useEffect(() => {
    setTarget(settings.target || "1.21.11");
    setOutputDir((prev) => prev || settings.defaultOutputDirectory || "");
  }, [settings.target, settings.defaultOutputDirectory]);

  const detected = analysis?.groups.filter((info) => info.files > 0) ?? [];
  const detectedCount = detected.length;
  const totalBlocks = analysis?.blocks.length ?? 0;
  const selectedBlockCount = selectedBlocks.size;
  const citWarning = analysis?.warnings.some((warning) => warning.includes("optifine/cit")) ?? false;

  const resetAnalysisState = useCallback(() => {
    setAnalysis(null);
    setSelected(new Set());
    setSelectedBlocks(new Set());
    setBlockPreviews({});
    setResult(null);
    if (view === "blocks") {
      onIslandChange?.(null);
      setView("main");
      setTitlePhase("main");
      setContentVisible(true);
    }
  }, [onIslandChange, view]);

  const analyzePath = useCallback(
    async (rawInput: string) => {
      const input = rawInput.trim();
      if (!input) return;
      setAnalyzing(true);
      setError("");
      setResult(null);
      setBlockPreviews({});
      try {
        const response = await invoke<SplitAnalysis>("split_analyze", {
          inputPath: input,
          target,
        });
        setAnalysis(response);
        setSelected(new Set(response.groups.filter((info) => info.files > 0).map((info) => info.group)));
        setSelectedBlocks(new Set((response.blocks ?? []).map((item) => item.path)));
        setOutputDir((prev) => prev || dirname(input));
        const count = response.groups.filter((info) => info.files > 0).length;
        const blockCount = response.blocks?.length ?? 0;
        toast(
          "info",
          "分析完成",
          blockCount > 0 ? `检测到 ${count} 个功能分组，含 ${blockCount} 张方块贴图` : `检测到 ${count} 个功能分组`,
        );
      } catch (err) {
        const failure = toJobFailure(err);
        setError(failure.message);
        toast("error", "分析失败", failure.message);
      } finally {
        setAnalyzing(false);
      }
    },
    [target, toast],
  );

  const applyInput = useCallback(
    (path: string, autoAnalyze = false) => {
      const normalized = normalizePath(path);
      if (!normalized) return;
      setInputPath(normalized);
      resetAnalysisState();
      setError("");
      setOutputDir((prev) => prev || dirname(normalized));
      if (autoAnalyze) {
        void analyzePath(normalized);
      }
    },
    [analyzePath, resetAnalysisState],
  );

  useEffect(() => {
    const onDrop = (event: Event) => {
      const paths = (event as CustomEvent<string[]>).detail ?? [];
      if (paths[0]) {
        applyInput(paths[0], true);
      }
    };
    window.addEventListener("rpc-file-drop", onDrop);
    return () => window.removeEventListener("rpc-file-drop", onDrop);
  }, [applyInput]);

  const pickInput = async () => {
    try {
      const path = await invoke<string | null>("pick_file", { filters: ["zip", "rar"] });
      if (!path) return;
      applyInput(path, true);
    } catch (err) {
      toast("error", "选择文件失败", toJobFailure(err).message);
    }
  };

  const pickInputFolder = async () => {
    try {
      const directory = await invoke<string | null>("pick_directory", {
        title: "选择解包后的材质包目录",
      });
      if (!directory) return;
      applyInput(directory, true);
    } catch {
      // 用户取消目录选择时保持原值
    }
  };

  const clearInput = () => {
    setInputPath("");
    resetAnalysisState();
    setError("");
  };

  const pickOutput = async () => {
    try {
      const directory = await invoke<string | null>("pick_directory", {
        title: "选择覆盖包输出目录",
      });
      if (directory) setOutputDir(directory);
    } catch {
      // 用户取消目录选择时保持原值
    }
  };

  const analyze = async () => {
    await analyzePath(inputPath);
  };

  const toggle = (group: SplitGroup, next: boolean) => {
    setSelected((prev) => {
      const copy = new Set(prev);
      if (next) copy.add(group);
      else copy.delete(group);
      return copy;
    });
    if (group === "blocks" && next && selectedBlocks.size === 0 && analysis && analysis.blocks.length > 0) {
      setSelectedBlocks(new Set(analysis.blocks.map((item) => item.path)));
    }
  };

  const handleToggleBlock = useCallback((path: string) => {
    setSelectedBlocks((prev) => {
      const copy = new Set(prev);
      if (copy.has(path)) copy.delete(path);
      else copy.add(path);
      setSelected((groups) => {
        const nextGroups = new Set(groups);
        if (copy.size === 0) nextGroups.delete("blocks");
        else nextGroups.add("blocks");
        return nextGroups;
      });
      return copy;
    });
  }, []);

  const handleBatchSelectBlocks = useCallback((paths: string[], mode: "add" | "invert" | "clear") => {
    setSelectedBlocks((prev) => {
      const copy = mode === "clear" ? new Set<string>() : new Set(prev);
      if (mode === "add") {
        paths.forEach((path) => copy.add(path));
      } else if (mode === "invert") {
        paths.forEach((path) => {
          if (copy.has(path)) copy.delete(path);
          else copy.add(path);
        });
      }
      setSelected((groups) => {
        const nextGroups = new Set(groups);
        if (copy.size === 0) nextGroups.delete("blocks");
        else nextGroups.add("blocks");
        return nextGroups;
      });
      return copy;
    });
  }, []);

  const handleMergePreviews = useCallback((next: Record<string, string>) => {
    setBlockPreviews((prev) => ({ ...prev, ...next }));
  }, []);

  const selectAll = () => {
    setSelected(new Set(detected.map((info) => info.group)));
    if (analysis && analysis.blocks.length > 0) {
      setSelectedBlocks(new Set(analysis.blocks.map((item) => item.path)));
    }
  };
  const clearAll = () => setSelected(new Set());

  const run = async (force = false) => {
    const input = inputPath.trim();
    const directory = outputDir.trim();
    if (!input || !directory) {
      toast("error", "参数不完整", "请选择输入包与输出目录。");
      return;
    }
    if (selected.size === 0) {
      toast("error", "未选择功能", "至少勾选一个功能分组。");
      return;
    }
    if (selected.has("blocks") && totalBlocks > 0 && selectedBlocks.size === 0) {
      toast("error", "未选择方块贴图", "请至少勾选一张方块贴图，或取消勾选「方块类」。");
      return;
    }
    if (!force && selected.has("cit") && citWarning) {
      setCitConfirmOpen(true);
      return;
    }
    setBusy(true);
    setError("");
    setResult(null);
    setProgress(null);
    const jobId = `split-${Date.now()}`;
    const unlisten = await listen<JobProgressEvent>("job-progress", (payload) => {
      if (payload.jobId === jobId) setProgress(payload);
    });
    try {
      const options: SplitOptions = {
        input_path: input,
        output_dir: directory,
        target,
        groups: [...selected],
        separate,
        description: description.trim() ? description.trim() : null,
        icon_path: null,
        selected_blocks:
          analysis && selectedBlocks.size === analysis.blocks.length ? null : [...selectedBlocks],
      };
      const response = await invoke<SplitResult>("split_run", { options, jobId });
      setResult(response);
      toast("success", "分离完成", `已导出 ${response.outputs.length} 个覆盖包`);
    } catch (err) {
      const failure = toJobFailure(err);
      if (failure.kind !== "cancelled") {
        setError(failure.message);
        toast("error", "分离失败", failure.message);
      }
    } finally {
      unlisten();
      setBusy(false);
      setProgress(null);
    }
  };

  const renderTitle = () => {
    if (titlePhase === "blocks") {
      return (
        <span className="flex items-center gap-2">
          <button
            type="button"
            onClick={exitBlocks}
            aria-label="返回分离覆盖包"
            title="返回"
            className="lmn-title-back flex h-8 w-8 flex-none items-center justify-center rounded-lg text-muted hover:bg-surface-2 hover:text-ink"
          >
            <ArrowLeft size={19} />
          </button>
          <button
            type="button"
            onClick={exitBlocks}
            className="lmn-title-parent cursor-pointer text-muted hover:text-ink"
          >
            分离覆盖包
          </button>
          <ChevronRight size={20} className="lmn-title-sep flex-none text-faint" />
          <span className="lmn-title-current text-gradient">方块类</span>
        </span>
      );
    }
    if (titlePhase === "exiting-in") {
      return <span className="lmn-title-exiting-in inline-block">分离覆盖包</span>;
    }
    if (titlePhase === "exiting-out") {
      return (
        <span className="lmn-title-exiting-out inline-flex items-center gap-2">
          <ArrowLeft size={19} className="lmn-exit-muted" />
          <span className="lmn-exit-muted">分离覆盖包</span>
          <ChevronRight size={20} className="lmn-exit-sep" />
          <span className="lmn-exit-current">方块类</span>
        </span>
      );
    }
    return (
      <span className={clsx("inline-block", hasTransitioned && "lmn-title-restore")}>
        分离覆盖包
      </span>
    );
  };

  return (
    <div className="flex flex-col gap-5">
      <PageHeader
        eyebrow={view === "blocks" ? "SPLIT OVERLAY / BLOCKS" : "SPLIT OVERLAY"}
        title={renderTitle()}
        description={
          view === "blocks"
            ? "浏览并筛选包内方块贴图，支持分类、搜索、动画识别与按张导出。"
            : "读入一个多合一材质包，按功能拆成单一覆盖包（准星 / 天空 / 附魔流光 / 线条 / HUD / 字体 / CIT / 音效 / 方块类），可单独叠加到其他底包上。"
        }
        meta={
          <>
            <Badge tone="accent">{view === "blocks" ? "方块贴图二级视图" : "多合一 → 单一覆盖包"}</Badge>
            {analysis && view === "main" && <Badge tone="neutral">{detectedCount} 个功能可导出</Badge>}
            {analysis && view === "blocks" && (
              <Badge tone="neutral">
                {selectedBlockCount} / {totalBlocks} 张已选
              </Badge>
            )}
          </>
        }
        actions={
          view === "blocks" ? undefined : (
            <Button
              variant="primary"
              onClick={() => void run()}
              disabled={busy || !analysis || selected.size === 0}
            >
              {busy ? <Spinner size={15} /> : <Scissors size={15} />}
              {busy ? "分离中…" : "开始分离"}
            </Button>
          )
        }
      />

      {view === "blocks" && analysis ? (
        <div
          key={`blocks-${sectionKey}`}
          className={clsx(
            "transition-opacity duration-500 ease-[cubic-bezier(0.22,1,0.36,1)]",
            contentVisible ? "lmn-section-enter opacity-100" : "pointer-events-none opacity-0",
          )}
        >
          <SplitBlocksView
            inputPath={inputPath.trim()}
            blocks={analysis.blocks}
            selectedBlocks={selectedBlocks}
            previews={blockPreviews}
            onMergePreviews={handleMergePreviews}
            onToggleBlock={handleToggleBlock}
            onBatchSelect={handleBatchSelectBlocks}
            onBack={exitBlocks}
          />
        </div>
      ) : (
        <div
          key={`main-${sectionKey}`}
          className={clsx(
            "grid gap-5 @min-[900px]:grid-cols-[minmax(0,1fr)_minmax(0,380px)]",
            hasTransitioned && "lmn-section-enter",
          )}
        >
          <div className="flex min-w-0 flex-col gap-5">
            <Panel className="p-5">
              <SectionHeader
                eyebrow="INPUT"
                title="多合一材质包"
                description="拖入或选择要拆分的包；载入后会自动分析可导出的功能分组。"
              />
              <div className="mt-4 flex flex-col gap-3">
                <DropZone
                  value={inputPath}
                  onPick={() => void pickInput()}
                  onPickFolder={() => void pickInputFolder()}
                  onAnalyze={() => void analyze()}
                  onClear={clearInput}
                  busy={busy}
                  analyzing={analyzing}
                  compact
                  emptyTitle="把多合一材质包拖到这里"
                  draggingTitle="松开以载入并分析材质包"
                  analyzeLabel="重新分析"
                />
                <div className="flex gap-2">
                  <Input
                    value={inputPath}
                    onChange={(event) => {
                      setInputPath(event.target.value);
                      resetAnalysisState();
                    }}
                    onBlur={() => setInputPath((prev) => normalizePath(prev))}
                    placeholder="zip / rar / 解包目录（可直接拖入窗口）"
                    className="mono text-[12px]"
                  />
                  <Button variant="secondary" onClick={() => void pickInput()}>
                    <FolderOpen size={14} />
                    浏览
                  </Button>
                </div>
                <div className="grid gap-3 sm:grid-cols-2">
                  <Field label="目标版本" hint="决定输出 pack.mcmeta">
                    <VersionPicker value={target} onChange={setTarget} targets={targets} />
                  </Field>
                  <Field label="输出目录" hint="覆盖包写入此目录">
                    <div className="flex gap-2">
                      <Input
                        value={outputDir}
                        onChange={(event) => setOutputDir(event.target.value)}
                        onBlur={() => setOutputDir((prev) => normalizePath(prev))}
                        placeholder="选择输出目录"
                        className="mono text-[12px]"
                      />
                      <Button variant="secondary" onClick={() => void pickOutput()}>
                        <FolderOpen size={14} />
                      </Button>
                    </div>
                  </Field>
                </div>
                <Button
                  variant="secondary"
                  onClick={() => void analyze()}
                  disabled={analyzing || !inputPath.trim()}
                >
                  {analyzing ? <Spinner size={14} /> : <ScanSearch size={14} />}
                  {analyzing ? "分析中…" : "分析功能分组"}
                </Button>
              </div>
            </Panel>

            <Panel className="p-5">
              <SectionHeader
                eyebrow="GROUPS"
                title="检测到的功能"
                description="勾选需要导出的分组；0 文件的分组不可用。方块类支持进入二级界面逐张筛选。"
                actions={
                  <div className="flex gap-2">
                    <Button size="sm" variant="ghost" onClick={selectAll} disabled={!analysis}>
                      全选
                    </Button>
                    <Button size="sm" variant="ghost" onClick={clearAll} disabled={!analysis}>
                      清空
                    </Button>
                  </div>
                }
              />
              {analysis ? (
                <motion.div
                  initial={reduce ? false : { opacity: 0 }}
                  animate={{ opacity: 1 }}
                  transition={{ duration: 0.32, ease: [0.22, 1, 0.36, 1] }}
                  className="mt-4 grid gap-2 sm:grid-cols-2"
                >
                  {analysis.groups.map((info, index) => {
                    const isBlocks = info.group === "blocks";
                    const canOpenBlocks = isBlocks && info.files > 0 && analysis.blocks.length > 0;
                    const blocksCustomized = isBlocks && totalBlocks > 0 && selectedBlockCount !== totalBlocks;

                    if (isBlocks) {
                      return (
                        <motion.div
                          key={info.group}
                          initial={reduce ? false : { opacity: 0, y: 8 }}
                          animate={{ opacity: 1, y: 0 }}
                          transition={{
                            duration: 0.36,
                            ease: [0.22, 1, 0.36, 1],
                            delay: reduce ? 0 : Math.min(index, 6) * 0.045,
                          }}
                          className={clsx(
                            "sm:col-span-2 flex flex-wrap items-center justify-between gap-3 rounded-xl border px-3.5 py-3 transition-colors",
                            canOpenBlocks
                              ? selected.has("blocks")
                                ? "border-accent/35 bg-accent/[0.045]"
                                : "border-line bg-surface-2/25 hover:border-line-strong"
                              : "border-line bg-surface-2/20 opacity-40",
                          )}
                        >
                          <div className="flex min-w-0 flex-1 items-center gap-2.5">
                            <input
                              type="checkbox"
                              className="check flex-none"
                              checked={selected.has("blocks")}
                              disabled={!canOpenBlocks}
                              onChange={(event) => toggle("blocks", event.target.checked)}
                              aria-label="选择方块类"
                            />
                            <button
                              type="button"
                              disabled={!canOpenBlocks}
                              onClick={enterBlocks}
                              className="flex min-w-0 flex-1 items-center gap-2.5 text-left disabled:cursor-not-allowed"
                            >
                              <span className="flex h-8 w-8 flex-none items-center justify-center rounded-lg border border-accent/20 bg-accent/10 text-accent">
                                <Boxes size={15} />
                              </span>
                              <span className="min-w-0">
                                <span className="flex flex-wrap items-center gap-1.5 text-[13px] font-medium text-ink">
                                  <span>{info.label}</span>
                                  {canOpenBlocks && (
                                    <Badge
                                      tone={blocksCustomized ? "accent" : "neutral"}
                                      className="h-[19px] px-1.5 text-[10px]"
                                    >
                                      已选 {selectedBlockCount}/{totalBlocks} 张
                                    </Badge>
                                  )}
                                </span>
                                <span className="num mt-0.5 block text-[11px] text-faint">
                                  {info.files} 文件 · {formatBytes(info.bytes)}
                                  {canOpenBlocks ? " · 点击筛选方块贴图" : ""}
                                </span>
                              </span>
                            </button>
                          </div>

                          <Button
                            size="sm"
                            variant="secondary"
                            disabled={!canOpenBlocks}
                            onClick={enterBlocks}
                            className="flex-none"
                          >
                            管理贴图
                            <ChevronRight size={14} />
                          </Button>
                        </motion.div>
                      );
                    }

                    return (
                      <motion.div
                        key={info.group}
                        initial={reduce ? false : { opacity: 0, y: 8 }}
                        animate={{ opacity: 1, y: 0 }}
                        transition={{
                          duration: 0.36,
                          ease: [0.22, 1, 0.36, 1],
                          delay: reduce ? 0 : Math.min(index, 6) * 0.045,
                        }}
                        className={clsx(
                          "rounded-xl border border-line bg-surface-2/20 px-3 py-2.5",
                          info.files === 0 && "opacity-40",
                        )}
                      >
                        <CheckRow
                          checked={selected.has(info.group)}
                          onChange={(next) => toggle(info.group, next)}
                          label={
                            <span className="flex items-center justify-between gap-2">
                              <span>{info.label}</span>
                              <span className="num text-[10.5px] text-faint">
                                {info.files} 文件 · {formatBytes(info.bytes)}
                              </span>
                            </span>
                          }
                        />
                      </motion.div>
                    );
                  })}
                </motion.div>
              ) : (
                <EmptyState
                  icon={<PackageOpen size={22} />}
                  title="尚未分析"
                  description="选择输入包后点击「分析功能分组」。"
                  className="mt-4"
                />
              )}
              {analysis && analysis.warnings.length > 0 && (
                <div className="mt-3 rounded-lg border border-warn/25 bg-warn/10 px-3 py-2 text-[11.5px] leading-relaxed text-warn">
                  {analysis.warnings.join("；")}
                </div>
              )}
            </Panel>
          </div>

          <div className="flex min-w-0 flex-col gap-5">
            <Panel className="p-5">
              <SectionHeader
                eyebrow="OUTPUT"
                title="导出设置"
                description="每个功能一个覆盖包，或合并成一个。"
              />
              <div className="mt-4 flex flex-col gap-4">
                <Switch
                  checked={separate}
                  onChange={setSeparate}
                  label="每个功能单独导出"
                  description="关闭则把选中功能合并成一个覆盖包"
                />
                <Field label="覆盖包简介" hint="留空自动生成">
                  <Input
                    value={description}
                    onChange={(event) => setDescription(event.target.value)}
                    placeholder="例如：默离 · 准星覆盖包"
                  />
                </Field>
                <Button
                  variant="primary"
                  onClick={() => void run()}
                  disabled={busy || selected.size === 0 || !inputPath.trim() || !outputDir.trim()}
                >
                  {busy ? <Spinner size={14} /> : <Scissors size={14} />}
                  {busy ? "分离中…" : "开始分离"}
                </Button>
                {progress && (
                  <div className="flex flex-col gap-1.5">
                    <div className="h-1.5 overflow-hidden rounded-full bg-surface-2">
                      <div
                        className="h-full rounded-full bg-accent transition-[width] duration-300"
                        style={{ width: `${progress.percent ?? 0}%` }}
                      />
                    </div>
                    <span className="text-[11px] text-faint">{progress.message}</span>
                  </div>
                )}
                {error && (
                  <div className="rounded-lg border border-danger/25 bg-danger/10 px-3 py-2 text-[11.5px] text-danger">
                    {error}
                  </div>
                )}
              </div>
            </Panel>

            <AnimatePresence>
              {result && (
                <motion.div
                  key="split-result"
                  initial={reduce ? false : { opacity: 0, y: 8 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: reduce ? 0.12 : 0.2, ease: [0.22, 1, 0.36, 1] }}
                >
                  <Panel className="p-5">
                    <SectionHeader
                      eyebrow="RESULT"
                      title="输出覆盖包"
                      description={`共 ${result.outputs.length} 个文件`}
                    />
                    <div className="mt-4 flex flex-col gap-2">
                      {result.outputs.map((output) => (
                        <button
                          key={output.path}
                          type="button"
                          onClick={() => void invoke("reveal_path", { path: output.path })}
                          className="pressable flex items-center gap-3 rounded-xl border border-line bg-surface-2/25 px-3 py-2.5 text-left hover:bg-surface-2/60"
                        >
                          <span className="flex h-8 w-8 flex-none items-center justify-center rounded-lg bg-accent/10 text-accent">
                            <Scissors size={14} />
                          </span>
                          <span className="min-w-0 flex-1">
                            <span className="block text-[12.5px] font-medium text-ink">
                              {output.group ? GROUP_LABEL[output.group] : "合并覆盖包"}
                            </span>
                            <span className="mt-0.5 block truncate text-[11px] text-faint">
                              {output.path}
                            </span>
                          </span>
                          <Badge tone="neutral">{output.files} 文件</Badge>
                        </button>
                      ))}
                    </div>
                    {result.warnings.length > 0 && (
                      <div className="mt-3 rounded-lg border border-warn/25 bg-warn/10 px-3 py-2 text-[11.5px] leading-relaxed text-warn">
                        {result.warnings.join("；")}
                      </div>
                    )}
                  </Panel>
                </motion.div>
              )}
            </AnimatePresence>
          </div>
        </div>
      )}

      <Modal
        open={citConfirmOpen}
        onClose={() => setCitConfirmOpen(false)}
        title="CIT 分组需要兼容客户端"
        description="检测到这个包的 CIT 规则是 OptiFine 格式（optifine/cit），不是 1.21.4+ 的 items 定义。"
        footer={
          <>
            <Button variant="ghost" onClick={() => setCitConfirmOpen(false)}>
              取消
            </Button>
            <Button
              variant="primary"
              onClick={() => {
                setCitConfirmOpen(false);
                void run(true);
              }}
            >
              仍然导出
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-2.5 px-5 pb-5 text-[12px] leading-relaxed text-muted">
          <p>
            1.21.4+ 原版客户端不会读取 <code className="text-ink">optifine/cit</code>，CIT 分组需要{" "}
            <b className="text-ink">OptiFine</b> 或 <b className="text-ink">CitResewn</b>{" "}
            类模组才能生效。你的客户端已装 CitResewn，可以直接使用。
          </p>
          <p>
            如果目标是纯原版 1.21.11：先到「转换」页把包转换成 1.21.4+ items 定义，再用本页分离，CIT
            分组就会变成原版可读的 items 覆盖包。
          </p>
          <p className="text-faint">其他分组（准星 / 天空 / 字体等）不受影响，可正常使用。</p>
        </div>
      </Modal>
    </div>
  );
}
