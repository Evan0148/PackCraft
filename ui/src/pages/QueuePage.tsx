import { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence } from "motion/react";
import clsx from "clsx";
import {
  CheckCircle2,
  ChevronDown,
  Clock3,
  FolderOpen,
  ListChecks,
  Play,
  Plus,
  Sparkles,
  X,
  XCircle,
} from "lucide-react";
import { PageHeader } from "../components/PageHeader";
import { VersionPicker } from "../components/VersionPicker";
import {
  Badge,
  Button,
  Collapsible,
  EmptyState,
  Field,
  Input,
  Panel,
  Select,
  Spinner,
  Stat,
  Switch,
} from "../components/ui";
import { invoke, listen, toJobFailure } from "../lib/bridge";
import { dirname, isArchivePath, joinPath, normalizePath, stripExtension, uid } from "../lib/format";
import type { ConversionResult, JobProgressEvent, Settings, SkyTargetRuntime } from "../lib/types";
import { SKY_MODE_LABEL, STAGE_LABEL } from "../lib/types";
import { useApp } from "../store/app";
import { useQueue } from "../store/queue";
import { OverrideModal, type OverridePatch } from "./queue/OverrideModal";
import { QueueRow } from "./queue/QueueRow";
import {
  buildConvertOptions,
  DEFAULT_QUEUE_ADVANCED,
  QUEUE_GRID,
  type QueueAdvancedOptions,
} from "./queue/shared";

const SKY_OPTIONS: SkyTargetRuntime[] = ["Preserve", "Auto", "Optifine", "FabricSkyBoxes", "Nuit"];

export function QueuePage() {
  const items = useQueue((s) => s.items);
  const busy = useQueue((s) => s.busy);
  const add = useQueue((s) => s.add);
  const remove = useQueue((s) => s.remove);
  const update = useQueue((s) => s.update);
  const resetFinished = useQueue((s) => s.resetFinished);

  const ready = useApp((s) => s.ready);
  const settings = useApp((s) => s.settings);
  const targets = useApp((s) => s.targets);

  const [batchTarget, setBatchTarget] = useState(settings.target);
  const [batchPrefix, setBatchPrefix] = useState(settings.lastPrefix ?? "");
  const [batchKeepCit, setBatchKeepCit] = useState(settings.keepOptifineCit);
  const [batchOutputDirectory, setBatchOutputDirectory] = useState(settings.defaultOutputDirectory);
  const [batchConcurrency, setBatchConcurrency] = useState(1);
  const [advanced, setAdvanced] = useState<QueueAdvancedOptions>(DEFAULT_QUEUE_ADVANCED);
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);

  const cancelRef = useRef(false);

  // Settings arrive asynchronously during app init; adopt them once on ready.
  useEffect(() => {
    if (!ready) return;
    setBatchTarget(settings.target);
    setBatchPrefix(settings.lastPrefix ?? "");
    setBatchKeepCit(settings.keepOptifineCit);
    setBatchOutputDirectory(settings.defaultOutputDirectory);
  }, [ready]);

  const addFiles = useCallback(async () => {
    try {
      const paths = await invoke<string[]>("pick_files", { filters: ["zip", "rar"] });
      if (!paths?.length) return;
      const sizes = await invoke<number[]>("path_sizes", { paths });
      const sizeMap = new Map(paths.map((path, index) => [path, sizes[index] ?? 0]));
      add(paths, (path) => sizeMap.get(path) ?? 0);
    } catch (err) {
      useApp.getState().toast("error", "添加文件失败", toJobFailure(err).message);
    }
  }, [add]);

  const browseOutputDirectory = useCallback(async () => {
    try {
      const directory = await invoke<string>("pick_directory");
      if (directory) setBatchOutputDirectory(directory);
    } catch {
      // 用户取消目录选择时保持原值
    }
  }, []);

  // Accept .zip / .rar dropped anywhere in the window (App forwards the drop event).
  useEffect(() => {
    const onDrop = (event: Event) => {
      const paths = (event as CustomEvent<string[]>).detail;
      if (!Array.isArray(paths)) return;
      const archives = paths.filter((path) => isArchivePath(path));
      if (!archives.length) return;
      void (async () => {
        try {
          const sizes = await invoke<number[]>("path_sizes", { paths: archives });
          const sizeMap = new Map(archives.map((path, index) => [path, sizes[index] ?? 0]));
          add(archives, (path) => sizeMap.get(path) ?? 0);
        } catch {
          // 拖入路径无法读取大小时按 0 处理
        }
      })();
    };
    window.addEventListener("rpc-file-drop", onDrop);
    return () => window.removeEventListener("rpc-file-drop", onDrop);
  }, [add]);

  const startAll = useCallback(async () => {
    const queue = useQueue.getState();
    if (queue.busy) return;
    const runnable = queue.items.filter(
      (item) => item.state === "waiting" || item.state === "failed" || item.state === "cancelled",
    );
    if (!runnable.length) return;

    cancelRef.current = false;
    queue.setBusy(true);

    // Mirror the C# behavior: batch params become the next session's defaults.
    const app = useApp.getState();
    const patch: Partial<Settings> = {
      keepOptifineCit: batchKeepCit,
      lastPrefix: batchPrefix,
      defaultOutputDirectory: batchOutputDirectory,
    };
    if (batchTarget.trim()) patch.target = batchTarget;
    app.patchSettings(patch);
    void app.persistSettings();

    const advancedSnapshot = advanced;
    const concurrency = Math.max(1, Math.min(8, Math.floor(batchConcurrency) || 1));
    let succeeded = 0;
    let failed = 0;
    let cancelledCount = 0;
    let nextIndex = 0;

    const worker = async () => {
      while (true) {
        if (cancelRef.current) return;
        const index = nextIndex++;
        if (index >= runnable.length) return;
        const snapshot = runnable[index];

        const current = useQueue.getState().items.find((item) => item.id === snapshot.id);
        if (!current || current.state === "success") continue;

        const target = current.target ?? batchTarget;
        if (!target.trim()) {
          useQueue.getState().update(current.id, {
            state: "failed",
            detail: "未选择目标版本：请在上方批量参数中选择，或点击包名单独指定。",
            progress: null,
            stage: null,
            durationMs: null,
          });
          failed += 1;
          continue;
        }

        const prefix = current.prefix ?? (batchPrefix.trim() || null);
        const keepCit = current.keepCit ?? batchKeepCit;
        const outputPath =
          current.outputPath ||
          joinPath(
            batchOutputDirectory || dirname(current.filePath),
            `${stripExtension(current.filePath)}-${target}.zip`,
          );

        useQueue.getState().update(current.id, {
          state: "converting",
          detail: "",
          progress: null,
          stage: null,
          durationMs: null,
        });

        const jobId = uid();
        const startedAt = performance.now();
        let unsubscribe: (() => void) | null = null;

        try {
          // Subscribe before invoking so no early stage event is missed.
          unsubscribe = await listen<JobProgressEvent>("job-progress", (event) => {
            if (cancelRef.current || event.jobId !== jobId) return;
            useQueue.getState().update(current.id, {
              stage: STAGE_LABEL[event.stage],
              progress: event.percent,
              state: event.stage === "Analyzing" ? "analyzing" : "converting",
            });
          });

          const options = buildConvertOptions({
            filePath: current.filePath,
            outputPath,
            target,
            prefix,
            keepCit,
            advanced: advancedSnapshot,
          });

          const result = await invoke<ConversionResult>("convert", { options, jobId });
          if (cancelRef.current) continue;

          const durationMs = performance.now() - startedAt;
          const passed = result.verification.passed;
          const detail = passed
            ? `物品 ${result.report.items_migrated.length} · 降级 ${result.report.dropped_features.length} · 警告 ${result.report.warnings.length} → ${result.output_path}`
            : result.verification.checks.flatMap((check) => check.details).join("\n");

          useQueue.getState().update(current.id, {
            state: passed ? "success" : "failed",
            durationMs,
            detail,
            progress: 100,
            stage: STAGE_LABEL.Done,
          });
          useApp.getState().setLastResult(result);
          if (passed) succeeded += 1;
          else failed += 1;
        } catch (err) {
          const durationMs = performance.now() - startedAt;
          const failure = toJobFailure(err);
          if (failure.kind === "cancelled") {
            useQueue.getState().update(current.id, {
              state: "cancelled",
              durationMs,
              detail: failure.message,
              progress: null,
              stage: null,
            });
            cancelledCount += 1;
          } else {
            useQueue.getState().update(current.id, {
              state: "failed",
              durationMs,
              detail: failure.message,
              progress: null,
              stage: null,
            });
            failed += 1;
          }
        } finally {
          unsubscribe?.();
        }
      }
    };

    try {
      await Promise.all(Array.from({ length: concurrency }, () => worker()));
    } finally {
      useQueue.getState().setBusy(false);
      const parts: string[] = [];
      if (succeeded) parts.push(`成功 ${succeeded}`);
      if (failed) parts.push(`失败 ${failed}`);
      if (cancelledCount) parts.push(`取消 ${cancelledCount}`);
      const tone = failed > 0 ? "error" : cancelledCount > 0 ? "info" : "success";
      useApp.getState().toast(
        tone,
        parts.length ? `批量转换结束 · ${parts.join(" · ")}` : "批量转换结束",
        `共处理 ${runnable.length} 个资源包`,
      );
    }
  }, [
    batchTarget,
    batchPrefix,
    batchKeepCit,
    batchOutputDirectory,
    batchConcurrency,
    advanced,
  ]);

  const cancelAll = useCallback(async () => {
    cancelRef.current = true;
    try {
      await invoke("cancel_all_jobs");
    } catch {
      // 取消请求失败时仍停止本地循环
    }
    const queue = useQueue.getState();
    queue.items.forEach((item) => {
      if (item.state === "converting" || item.state === "analyzing") {
        queue.update(item.id, { state: "cancelled", progress: null, stage: null });
      }
    });
  }, []);

  const confirmOverride = (patch: OverridePatch) => {
    if (editingId) update(editingId, patch);
    setEditingId(null);
  };

  const waitingCount = items.filter((item) => item.state === "waiting").length;
  const successCount = items.filter((item) => item.state === "success").length;
  const failedCount = items.filter((item) => item.state === "failed").length;
  const hasFinished = items.some(
    (item) => item.state === "success" || item.state === "failed" || item.state === "cancelled",
  );
  const hasRunnable = items.some(
    (item) => item.state === "waiting" || item.state === "failed" || item.state === "cancelled",
  );
  const editingItem = items.find((item) => item.id === editingId) ?? null;
  const advancedCount =
    (advanced.skyRuntime !== "Preserve" ? 1 : 0) +
    [
      advanced.fixIntegrity,
      advanced.netherite,
      advanced.netheriteSword,
      advanced.viaItems,
      advanced.viaSounds,
      advanced.backups,
    ].filter(Boolean).length;

  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        eyebrow="BATCH"
        title="批量转换"
        description="把多个资源包迁移到目标版本；可配置并行数量，单个失败不会阻断后续。点击包名可为此包单独覆盖参数。"
        actions={
          <>
            <Button variant="primary" onClick={() => void addFiles()}>
              <Plus size={14} />
              添加文件
            </Button>
            <Button variant="secondary" onClick={() => void startAll()} disabled={busy || !hasRunnable}>
              <Play size={14} />
              全部开始
            </Button>
            {busy && (
              <>
                <Button variant="danger" onClick={() => void cancelAll()}>
                  <X size={14} />
                  全部取消
                </Button>
                <Spinner size={15} className="text-accent" />
              </>
            )}
          </>
        }
      />

      <Panel className="p-5">
        <div className="mb-4">
          <div className="eyebrow">Batch parameters</div>
          <h2 className="mt-1 text-[15px] font-semibold text-ink">批量参数</h2>
          <p className="mt-0.5 text-[12px] leading-relaxed text-muted">
            对列表中所有资源包生效；点击包名可为单个包覆盖，单包设置优先于批量默认。
          </p>
        </div>
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_minmax(0,1.4fr)]">
          <Field label="目标版本">
            <VersionPicker value={batchTarget} onChange={setBatchTarget} targets={targets} />
          </Field>
          <Field label="命名空间前缀" hint="留空自动推导">
            <Input
              value={batchPrefix}
              placeholder="例如 custom"
              onChange={(event) => setBatchPrefix(event.target.value)}
            />
          </Field>
          <Field label="输出目录" hint="留空则输出到源包同目录">
            <div className="flex gap-2">
              <Input
                value={batchOutputDirectory}
                placeholder="选择批量输出目录"
                onChange={(event) => setBatchOutputDirectory(event.target.value)}
                onBlur={() => setBatchOutputDirectory((prev) => normalizePath(prev))}
              />
              <Button variant="secondary" className="flex-none" onClick={() => void browseOutputDirectory()}>
                <FolderOpen size={13} />
                浏览…
              </Button>
            </div>
          </Field>
        </div>
        <div className="mt-4 flex flex-wrap items-end justify-between gap-4 border-t border-line pt-4">
          <Switch
            checked={batchKeepCit}
            onChange={setBatchKeepCit}
            label="保留 optifine/cit"
            description="默认删除；开启后保留 CIT 规则与相关贴图。"
          />
          <Field label="并行数量" hint="同时转换的包数（1 = 串行）" className="w-[200px]">
            <Input
              type="number"
              min={1}
              max={8}
              step={1}
              value={batchConcurrency}
              onChange={(event) => setBatchConcurrency(Number(event.target.value) || 1)}
            />
          </Field>
        </div>

        <button
          type="button"
          onClick={() => setAdvancedOpen((prev) => !prev)}
          className="mt-4 flex w-full items-center justify-between rounded-xl border border-line bg-surface-2/30 px-4 py-3 text-left transition-colors hover:bg-surface-2/60"
        >
          <span className="flex items-center gap-2.5">
            <Sparkles size={14} className="text-accent" />
            <span className="text-[12.5px] font-medium text-ink">高级兼容 / 天空 / PVP 扩展</span>
            {advancedCount > 0 && <Badge tone="accent">{advancedCount} 项已启用</Badge>}
          </span>
          <ChevronDown
            size={15}
            className={clsx("text-faint transition-transform", advancedOpen && "rotate-180")}
          />
        </button>
        <Collapsible open={advancedOpen}>
          <div className="mt-4 flex flex-col gap-5 rounded-xl border border-line bg-surface-2/20 p-4">
            <Field label="自定义天空运行时" hint="仅在探测到自定义天空时生效">
              <Select
                value={advanced.skyRuntime}
                onChange={(event) =>
                  setAdvanced((prev) => ({
                    ...prev,
                    skyRuntime: event.target.value as SkyTargetRuntime,
                  }))
                }
              >
                {SKY_OPTIONS.map((mode) => (
                  <option key={mode} value={mode}>
                    {SKY_MODE_LABEL[mode]}
                  </option>
                ))}
              </Select>
            </Field>
            <div className="grid gap-3 sm:grid-cols-2">
              <Switch
                checked={advanced.fixIntegrity}
                onChange={(value) => setAdvanced((prev) => ({ ...prev, fixIntegrity: value }))}
                label="模型完整性修复"
                description="清理模型指纹、补全断链与 blocks 图集"
              />
              <Switch
                checked={advanced.netherite}
                onChange={(value) => setAdvanced((prev) => ({ ...prev, netherite: value }))}
                label="合成缺失下界合金"
                description="从钻石装备调色合成"
              />
              <Switch
                checked={advanced.netheriteSword}
                onChange={(value) => setAdvanced((prev) => ({ ...prev, netheriteSword: value }))}
                label="包含下界合金剑"
                description="额外合成剑的外观"
              />
              <Switch
                checked={advanced.viaItems}
                onChange={(value) => setAdvanced((prev) => ({ ...prev, viaItems: value }))}
                label="ViaItems 补全"
                description="高版本物品外观"
              />
              <Switch
                checked={advanced.viaSounds}
                onChange={(value) => setAdvanced((prev) => ({ ...prev, viaSounds: value }))}
                label="ViaSounds 补全"
                description="高版本音效"
              />
              <Switch
                checked={advanced.backups}
                onChange={(value) => setAdvanced((prev) => ({ ...prev, backups: value }))}
                label="保存原资产备份"
                description="写入 rpc/ 目录"
              />
            </div>
          </div>
        </Collapsible>
      </Panel>

      {items.length > 0 && (
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
          <Stat label="队列总数" value={items.length} icon={<ListChecks size={16} />} />
          <Stat label="等待" value={waitingCount} icon={<Clock3 size={16} />} />
          <Stat label="成功" value={successCount} icon={<CheckCircle2 size={16} />} tone="accent" />
          <Stat label="失败" value={failedCount} icon={<XCircle size={16} />} tone="danger" />
        </div>
      )}

      <Panel className="overflow-hidden">
        <div className="flex items-center justify-between gap-3 border-b border-line px-5 py-4">
          <div>
            <div className="eyebrow">Queue</div>
            <h2 className="mt-1 text-[15px] font-semibold text-ink">转换队列</h2>
          </div>
          <div className="flex items-center gap-2">
            {hasFinished && !busy && (
              <Button variant="ghost" size="sm" onClick={resetFinished}>
                清除已完成
              </Button>
            )}
            <Badge tone={items.length ? "accent" : "neutral"}>{items.length} 项</Badge>
          </div>
        </div>

        {items.length === 0 ? (
          <div className="p-5">
            <EmptyState
              icon={<ListChecks size={28} />}
              title="队列为空"
              description="添加 .zip / .rar 资源包，或直接把文件拖到窗口任意位置。"
              action={
                <Button variant="primary" onClick={() => void addFiles()}>
                  <Plus size={14} />
                  添加文件
                </Button>
              }
            />
          </div>
        ) : (
          <>
            <div className={QUEUE_GRID + " border-b border-line px-4 py-2.5"}>
              <span className="eyebrow">文件</span>
              <span className="eyebrow">大小</span>
              <span className="eyebrow">参数</span>
              <span className="eyebrow">状态</span>
              <span className="eyebrow">耗时</span>
              <span className="eyebrow">详情</span>
              <span />
            </div>
            <div className="scroll-area max-h-[440px] overflow-y-auto px-4 py-2">
              <div className="divide-y divide-line/60">
                <AnimatePresence initial={false}>
                  {items.map((item) => (
                    <QueueRow
                      key={item.id}
                      item={item}
                      busy={busy}
                      onEdit={() => setEditingId(item.id)}
                      onRemove={() => remove(item.id)}
                    />
                  ))}
                </AnimatePresence>
              </div>
            </div>
          </>
        )}
      </Panel>

      <OverrideModal
        open={editingItem !== null}
        item={editingItem}
        targets={targets}
        onClose={() => setEditingId(null)}
        onConfirm={confirmOverride}
      />
    </div>
  );
}
