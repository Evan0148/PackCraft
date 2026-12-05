import { useEffect, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import clsx from "clsx";
import { FolderOpen, PackageOpen, ScanSearch, Scissors } from "lucide-react";
import { PageHeader } from "../components/PageHeader";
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

const GROUP_LABEL: Record<SplitGroup, string> = {
  crosshair: "准星",
  sky: "天空",
  glint: "附魔流光",
  lines: "鱼竿线 / 选框",
  hud: "PVP HUD",
  font: "字体",
  cit: "CIT / 物品",
  sound: "音效",
};

export function SplitPage() {
  const targets = useApp((s) => s.targets);
  const settings = useApp((s) => s.settings);
  const toast = useApp((s) => s.toast);

  const [inputPath, setInputPath] = useState("");
  const [target, setTarget] = useState(settings.target || "1.21.11");
  const [analysis, setAnalysis] = useState<SplitAnalysis | null>(null);
  const [selected, setSelected] = useState<Set<SplitGroup>>(() => new Set());
  const [separate, setSeparate] = useState(true);
  const [outputDir, setOutputDir] = useState(settings.defaultOutputDirectory || "");
  const [description, setDescription] = useState("");
  const [analyzing, setAnalyzing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<JobProgressEvent | null>(null);
  const [result, setResult] = useState<SplitResult | null>(null);
  const [error, setError] = useState("");
  const [citConfirmOpen, setCitConfirmOpen] = useState(false);
  const reduce = Boolean(useReducedMotion());

  useEffect(() => {
    setTarget(settings.target || "1.21.11");
    setOutputDir((prev) => prev || settings.defaultOutputDirectory || "");
  }, [settings.target, settings.defaultOutputDirectory]);

  const detected = analysis?.groups.filter((info) => info.files > 0) ?? [];
  const detectedCount = detected.length;
  const citWarning = analysis?.warnings.some((warning) => warning.includes("optifine/cit")) ?? false;

  const pickInput = async () => {
    try {
      const path = await invoke<string | null>("pick_file", { filters: ["zip", "rar"] });
      if (!path) return;
      setInputPath(path);
      setAnalysis(null);
      setSelected(new Set());
      setResult(null);
      setError("");
      if (!outputDir) setOutputDir(dirname(path));
    } catch (err) {
      toast("error", "选择文件失败", toJobFailure(err).message);
    }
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
    const input = inputPath.trim();
    if (!input) return;
    setAnalyzing(true);
    setError("");
    setResult(null);
    try {
      const response = await invoke<SplitAnalysis>("split_analyze", {
        inputPath: input,
        target,
      });
      setAnalysis(response);
      setSelected(new Set(response.groups.filter((info) => info.files > 0).map((info) => info.group)));
      if (!outputDir) setOutputDir(dirname(input));
      const count = response.groups.filter((info) => info.files > 0).length;
      toast("info", "分析完成", `检测到 ${count} 个功能分组`);
    } catch (err) {
      const failure = toJobFailure(err);
      setError(failure.message);
      toast("error", "分析失败", failure.message);
    } finally {
      setAnalyzing(false);
    }
  };

  const toggle = (group: SplitGroup, next: boolean) => {
    setSelected((prev) => {
      const copy = new Set(prev);
      if (next) copy.add(group);
      else copy.delete(group);
      return copy;
    });
  };

  const selectAll = () => setSelected(new Set(detected.map((info) => info.group)));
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

  return (
    <div className="flex flex-col gap-5">
      <PageHeader
        eyebrow="SPLIT OVERLAY"
        title="分离覆盖包"
        description="读入一个多合一材质包，按功能拆成单一覆盖包（准星 / 天空 / 附魔流光 / 线条 / HUD / 字体 / CIT / 音效），可单独叠加到其他底包上。"
        meta={
          <>
            <Badge tone="accent">多合一 → 单一覆盖包</Badge>
            {analysis && <Badge tone="neutral">{detectedCount} 个功能可导出</Badge>}
          </>
        }
        actions={
          <Button
            variant="primary"
            onClick={() => void run()}
            disabled={busy || !analysis || selected.size === 0}
          >
            {busy ? <Spinner size={15} /> : <Scissors size={15} />}
            {busy ? "分离中…" : "开始分离"}
          </Button>
        }
      />

      <div className="grid gap-5 @min-[900px]:grid-cols-[minmax(0,1fr)_minmax(0,380px)]">
        <div className="flex min-w-0 flex-col gap-5">
          <Panel className="p-5">
            <SectionHeader
              eyebrow="INPUT"
              title="多合一材质包"
              description="选择要拆分的包；分析后会列出可导出的功能分组。"
            />
            <div className="mt-4 flex flex-col gap-3">
              <div className="flex gap-2">
                <Input
                  value={inputPath}
                  onChange={(event) => {
                    setInputPath(event.target.value);
                    setAnalysis(null);
                    setSelected(new Set());
                    setResult(null);
                  }}
                  onBlur={() => setInputPath((prev) => normalizePath(prev))}
                  placeholder="zip / rar / 解包目录"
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
              description="勾选需要导出的分组；0 文件的分组不可用。"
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
                transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
                className="mt-4 grid gap-2 sm:grid-cols-2"
              >
                {analysis.groups.map((info, index) => (
                  <motion.div
                    key={info.group}
                    initial={reduce ? false : { opacity: 0, y: 6 }}
                    animate={{ opacity: 1, y: 0 }}
                    transition={{
                      duration: 0.18,
                      ease: [0.22, 1, 0.36, 1],
                      delay: reduce ? 0 : Math.min(index, 6) * 0.03,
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
                ))}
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
                      <span className="mt-0.5 block truncate text-[11px] text-faint">{output.path}</span>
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
            1.21.4+ 原版客户端不会读取 <code className="text-ink">optifine/cit</code>，CIT
            分组需要 <b className="text-ink">OptiFine</b> 或 <b className="text-ink">CitResewn</b>{" "}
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
