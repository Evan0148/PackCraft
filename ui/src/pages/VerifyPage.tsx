import { useState, type ReactNode } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  FolderOpen,
  Play,
  ShieldAlert,
  ShieldCheck,
  XCircle,
  type LucideIcon,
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
  ProgressRing,
  Segmented,
  Spinner,
  type BadgeTone,
} from "../components/ui";
import { invoke, toJobFailure } from "../lib/bridge";
import { normalizePath } from "../lib/format";
import type { CheckStatus, VerificationReport, VerifyCheck } from "../lib/types";
import { useApp } from "../store/app";

type Filter = "all" | "pass" | "warn" | "fail";

const STATUS_META: Record<CheckStatus, { label: string; tone: BadgeTone; ink: string; icon: LucideIcon }> = {
  Pass: { label: "通过", tone: "success", ink: "text-ok", icon: CheckCircle2 },
  Warning: { label: "警告", tone: "warn", ink: "text-warn", icon: AlertTriangle },
  Fail: { label: "失败", tone: "danger", ink: "text-danger", icon: XCircle },
};

function matches(check: VerifyCheck, filter: Filter): boolean {
  if (filter === "all") return true;
  if (filter === "pass") return check.status === "Pass";
  if (filter === "warn") return check.status === "Warning";
  return check.status === "Fail";
}

export function VerifyPage() {
  const settings = useApp((s) => s.settings);
  const targets = useApp((s) => s.targets);
  const toast = useApp((s) => s.toast);

  const [inputPath, setInputPath] = useState("");
  const [target, setTarget] = useState(settings.target || "1.21.10");
  const [busy, setBusy] = useState(false);
  const [report, setReport] = useState<VerificationReport | null>(null);
  const [error, setError] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set<string>());
  const reduce = Boolean(useReducedMotion());

  const passCount = report?.checks.filter((check) => check.status === "Pass").length ?? 0;
  const warnCount = report?.checks.filter((check) => check.status === "Warning").length ?? 0;
  const failCount = report?.checks.filter((check) => check.status === "Fail").length ?? 0;
  const total = report?.checks.length ?? 0;
  const ratio = total > 0 ? (passCount / total) * 100 : 0;
  const passed = report?.passed ?? false;

  const filterOptions: Array<{ value: Filter; label: ReactNode }> = [
    { value: "all", label: <>全部 <span className="num text-faint">{total}</span></> },
    { value: "pass", label: <>通过 <span className="num text-ok">{passCount}</span></> },
    { value: "warn", label: <>警告 <span className="num text-warn">{warnCount}</span></> },
    { value: "fail", label: <>失败 <span className="num text-danger">{failCount}</span></> },
  ];

  const pick = async () => {
    try {
      const path = await invoke<string>("pick_file", { filters: ["zip", "rar"] });
      if (path) setInputPath(path);
    } catch (err) {
      toast("error", "选择文件失败", toJobFailure(err).message);
    }
  };

  const run = async () => {
    const path = normalizePath(inputPath);
    if (!path || busy) return;
    setBusy(true);
    setError("");
    setReport(null);
    setFilter("all");
    setExpanded(new Set<string>());
    try {
      const next = await invoke<VerificationReport>("verify", {
        inputPath: path,
        target,
        keepOptifineCit: settings.keepOptifineCit,
      });
      setReport(next);
    } catch (err) {
      const message = toJobFailure(err).message;
      setError(message);
      toast("error", "校验失败", message);
    } finally {
      setBusy(false);
    }
  };

  const toggle = (id: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const visible = report ? report.checks.filter((check) => matches(check, filter)) : [];

  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        eyebrow="VERIFICATION"
        title="校验"
        description="按目标版本规范检查：pack.mcmeta 字段、JSON 严格解析、items 定义结构、引用可解析、残留清理与着色器版本。"
      />

      <Panel className="p-5">
        <Field label="资源包路径" hint="支持 .zip / .rar">
          <div className="flex flex-wrap items-center gap-2">
            <Input
              className="mono min-w-[240px] flex-1"
              value={inputPath}
              onChange={(event) => setInputPath(event.target.value)}
              onBlur={() => setInputPath((prev) => normalizePath(prev))}
              placeholder="选择或输入要校验的资源包路径"
              onKeyDown={(event) => {
                if (event.key === "Enter") void run();
              }}
            />
            <Button onClick={() => void pick()} disabled={busy} className="flex-none">
              <FolderOpen size={14} />
              选择文件…
            </Button>
            <Button variant="primary" onClick={() => void run()} disabled={!inputPath.trim() || busy} className="flex-none">
              {busy ? <Spinner /> : <Play size={14} />}
              {busy ? "校验中…" : "运行校验"}
            </Button>
          </div>
        </Field>
        <div className="mt-3 flex flex-wrap items-end gap-x-4 gap-y-3">
          <Field label="目标版本" className="w-[220px]">
            <VersionPicker value={target} onChange={setTarget} targets={targets} />
          </Field>
          <div className="pb-2.5 text-[11.5px] text-faint">
            保留 optifine/cit：{settings.keepOptifineCit ? "是" : "否"} · 默认值可在设置中修改
          </div>
        </div>
      </Panel>

      {error && (
        <div className="flex items-start gap-2.5 rounded-[14px] border border-danger/25 bg-danger/10 px-4 py-3">
          <AlertTriangle size={15} className="mt-0.5 flex-none text-danger" />
          <div className="min-w-0">
            <div className="text-[12.5px] font-semibold text-danger">校验未能完成</div>
            <div className="mt-0.5 break-words text-[11.5px] leading-relaxed text-muted">{error}</div>
          </div>
        </div>
      )}

      {report ? (
        <>
          <Panel className="relative overflow-hidden p-6">
            <div
              className={`pointer-events-none absolute -right-20 -top-24 h-72 w-72 rounded-full blur-3xl ${
                passed ? "bg-accent/10" : "bg-danger/10"
              }`}
            />
            <div className="relative flex flex-wrap items-center gap-5">
              <motion.div
                key={passed ? "pass" : "fail"}
                initial={reduce ? false : { opacity: 0, scale: 0.86 }}
                animate={{ opacity: 1, scale: 1 }}
                transition={reduce ? { duration: 0.12 } : { type: "spring", stiffness: 320, damping: 22 }}
                className={`flex-none ${passed ? "text-ok" : "text-danger"}`}
              >
                {passed ? <ShieldCheck size={54} strokeWidth={1.4} /> : <ShieldAlert size={54} strokeWidth={1.4} />}
              </motion.div>
              <div className="min-w-0 flex-1">
                <div className="text-[22px] font-semibold tracking-[-0.02em] text-ink">
                  {passed ? "全部通过" : "存在失败项"}
                </div>
                <div className="mt-1 text-[12.5px] text-muted">
                  {passed
                    ? `${passCount} 项检查通过`
                    : `${failCount} 项失败 · ${warnCount} 项警告 · ${passCount} 项通过`}
                </div>
              </div>
              <div className="flex-none">
                <ProgressRing value={ratio} size={92} stroke={7}>
                  <span className="num text-[18px] font-semibold leading-none text-ink">{Math.round(ratio)}%</span>
                  <span className="mt-1 text-[10px] text-faint">通过率</span>
                </ProgressRing>
              </div>
            </div>
            <div className="relative mt-5 grid grid-cols-3 gap-2.5">
              <div className="panel-flat px-3.5 py-3">
                <div className="text-[10.5px] font-semibold uppercase tracking-[0.14em] text-faint">通过</div>
                <div className="num mt-0.5 text-[20px] font-semibold leading-none text-ok">{passCount}</div>
              </div>
              <div className="panel-flat px-3.5 py-3">
                <div className="text-[10.5px] font-semibold uppercase tracking-[0.14em] text-faint">警告</div>
                <div className="num mt-0.5 text-[20px] font-semibold leading-none text-warn">{warnCount}</div>
              </div>
              <div className="panel-flat px-3.5 py-3">
                <div className="text-[10.5px] font-semibold uppercase tracking-[0.14em] text-faint">失败</div>
                <div className="num mt-0.5 text-[20px] font-semibold leading-none text-danger">{failCount}</div>
              </div>
            </div>
          </Panel>

          <Panel className="p-5">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div>
                <div className="eyebrow mb-1.5">CHECKS</div>
                <h2 className="text-[16px] font-semibold tracking-[-0.01em] text-ink">检查明细</h2>
              </div>
              <Segmented options={filterOptions} value={filter} onChange={setFilter} size="sm" />
            </div>

            <div className="mt-4 flex flex-col gap-2">
              <AnimatePresence initial={false} mode="popLayout">
                {visible.map((check, index) => {
                  const meta = STATUS_META[check.status];
                  const Icon = meta.icon;
                  const isOpen = expanded.has(check.id);
                  return (
                    <motion.div
                      key={check.id}
                      layout
                      initial={{ opacity: 0, y: 8 }}
                      animate={{ opacity: 1, y: 0 }}
                      exit={{ opacity: 0, y: -4 }}
                      transition={{ duration: 0.24, delay: Math.min(index, 12) * 0.035, ease: [0.22, 1, 0.36, 1] }}
                      className="panel-flat overflow-hidden"
                    >
                      <button
                        type="button"
                        onClick={() => toggle(check.id)}
                        disabled={check.details.length === 0}
                        className="flex w-full items-center gap-3 px-3.5 py-3 text-left disabled:cursor-default"
                      >
                        <Icon size={16} className={`flex-none ${meta.ink}`} />
                        <span className="min-w-0 flex-1 truncate text-[12.5px] font-medium text-ink">{check.name}</span>
                        <Badge tone={meta.tone}>{meta.label}</Badge>
                        {check.details.length > 0 && (
                          <ChevronDown
                            size={14}
                            className={`flex-none text-faint transition-transform duration-200 ${isOpen ? "rotate-180" : ""}`}
                          />
                        )}
                      </button>
                      <Collapsible open={isOpen && check.details.length > 0}>
                        <div className="flex flex-col gap-1.5 border-t border-line px-3.5 py-3">
                          {check.details.map((detail, detailIndex) => (
                            <div key={detailIndex} className="flex items-start gap-2 text-[11.5px] leading-relaxed text-muted">
                              <span className="mt-[7px] h-1 w-1 flex-none rounded-full bg-faint" />
                              <span className="min-w-0 break-words">{detail}</span>
                            </div>
                          ))}
                        </div>
                      </Collapsible>
                    </motion.div>
                  );
                })}
              </AnimatePresence>
              {visible.length === 0 && (
                <div className="py-8 text-center text-[12px] text-faint">该分类下没有检查项</div>
              )}
            </div>
          </Panel>
        </>
      ) : (
        <EmptyState
          className="py-20"
          icon={<ShieldCheck size={34} strokeWidth={1.4} />}
          title="尚未运行校验"
          description="选择资源包并点击「运行校验」，检查结果会按状态分组显示在这里。"
        />
      )}
    </div>
  );
}
