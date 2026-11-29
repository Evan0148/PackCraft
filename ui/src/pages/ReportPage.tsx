import { useState, type ReactNode } from "react";
import { motion } from "motion/react";
import {
  AlertTriangle,
  Copy,
  ExternalLink,
  FileJson,
  FileText,
  FolderOpen,
  Layers3,
  PackageCheck,
  ShieldCheck,
  ShieldX,
  Sparkles,
  XCircle,
} from "lucide-react";
import { PageHeader } from "../components/PageHeader";
import {
  Badge,
  Button,
  Dot,
  EmptyState,
  IconButton,
  Panel,
  SectionHeader,
  Spinner,
  Stat,
} from "../components/ui";
import { invoke, toJobFailure } from "../lib/bridge";
import type { ConversionResult } from "../lib/types";
import { useApp } from "../store/app";

function buildSummary(result: ConversionResult): string {
  const r = result.report;
  const lines: string[] = [
    `目标: ${r.target}   源 pack_format: ${r.source_pack_format ?? "未知"}`,
    `迁移物品: ${r.items_migrated.length}   贴图/图集迁移: ${r.textures_migrated}   着色器迁移: ${r.shaders_migrated.length} / 放弃: ${r.shaders_dropped.length}   降级特性: ${r.dropped_features.length}   警告: ${r.warnings.length}`,
  ];
  for (const item of r.items_migrated) {
    lines.push(`  物品 ${item.item}: ${item.rules} 条规则 [${item.condition}]`);
  }
  for (const dropped of r.dropped_features) {
    lines.push(`  [降级] ${dropped.feature}: ${dropped.reason}`);
  }
  for (const warning of r.warnings) {
    lines.push(`  [警告] ${warning}`);
  }
  return lines.join("\n");
}

function Reveal({ index, children, className }: { index: number; children: ReactNode; className?: string }) {
  return (
    <motion.div
      className={className}
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.28, delay: Math.min(index, 14) * 0.035, ease: [0.22, 1, 0.36, 1] }}
    >
      {children}
    </motion.div>
  );
}

export function ReportPage() {
  const result = useApp((s) => s.lastResult);
  const toast = useApp((s) => s.toast);
  const [exporting, setExporting] = useState(false);

  const copyText = async (text: string, title: string) => {
    try {
      await navigator.clipboard.writeText(text);
      toast("success", title);
    } catch (err) {
      toast("error", "复制失败", toJobFailure(err).message);
    }
  };

  const exportJson = async () => {
    if (!result) return;
    setExporting(true);
    try {
      const path = await invoke<string>("save_text_file", {
        content: JSON.stringify(result.report, null, 2),
        defaultName: "report.json",
      });
      toast("success", "报告已导出", path);
    } catch (err) {
      toast("error", "导出失败", toJobFailure(err).message);
    } finally {
      setExporting(false);
    }
  };

  const runPathAction = async (cmd: "open_path" | "reveal_path") => {
    if (!result) return;
    try {
      await invoke(cmd, { path: result.output_path });
    } catch (err) {
      toast("error", "操作失败", toJobFailure(err).message);
    }
  };

  const actions = (
    <>
      <Button size="sm" onClick={() => void exportJson()} disabled={!result || exporting}>
        {exporting ? <Spinner /> : <FileJson size={13} />}
        导出 JSON
      </Button>
      <Button size="sm" onClick={() => result && void copyText(buildSummary(result), "摘要已复制")} disabled={!result}>
        <Copy size={13} />
        复制摘要
      </Button>
      <Button size="sm" onClick={() => void runPathAction("open_path")} disabled={!result}>
        <ExternalLink size={13} />
        打开输出
      </Button>
      <Button size="sm" variant="ghost" onClick={() => void runPathAction("reveal_path")} disabled={!result}>
        <FolderOpen size={13} />
        在资源管理器中显示
      </Button>
    </>
  );

  if (!result) {
    return (
      <div className="flex flex-col gap-6">
        <PageHeader
          eyebrow="REPORT"
          title="报告"
          description="最近一次转换或覆盖包的结构化结果，降级项绝不静默丢弃。"
          actions={actions}
        />
        <EmptyState
          className="py-24"
          icon={<FileText size={36} strokeWidth={1.4} />}
          title="还没有报告"
          description="先在「转换」或「批量转换」页执行一次任务，结果会自动汇总到这里。"
          action={
            <div className="flex flex-wrap items-center justify-center gap-2 pt-2">
              {["迁移物品", "显式降级", "着色器", "警告"].map((label) => (
                <span
                  key={label}
                  className="rounded-full border border-line bg-surface-2 px-2.5 py-1 text-[11px] text-faint"
                >
                  {label}
                </span>
              ))}
            </div>
          }
        />
      </div>
    );
  }

  const report = result.report;
  const verification = result.verification;

  return (
    <div className="flex flex-col gap-6">
      <PageHeader
        eyebrow="REPORT"
        title="报告"
        description="最近一次转换或覆盖包的结构化结果，降级项绝不静默丢弃。"
        actions={actions}
      />

      <Panel className="p-5">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="min-w-0 flex-1">
            <div className="eyebrow mb-2">OUTPUT</div>
            <div className="flex items-center gap-2">
              <code className="mono min-w-0 flex-1 truncate text-[13px] text-ink" title={result.output_path}>
                {result.output_path}
              </code>
              <IconButton label="复制输出路径" onClick={() => void copyText(result.output_path, "路径已复制")}>
                <Copy size={14} />
              </IconButton>
            </div>
            <div className="mt-3 flex flex-wrap items-center gap-2">
              <Badge tone="accent">{report.target}</Badge>
              <Badge tone="neutral">源 pack_format {report.source_pack_format ?? "未知"}</Badge>
              <Badge tone={verification.passed ? "success" : "danger"}>
                {verification.passed ? <ShieldCheck size={11} /> : <ShieldX size={11} />}
                {verification.passed ? "校验通过" : "校验未通过"}
              </Badge>
              {result.dry_run && <Badge tone="warn">试运行</Badge>}
            </div>
          </div>
        </div>
        <div className="mt-5 grid grid-cols-2 gap-2.5 sm:grid-cols-3 xl:grid-cols-6">
          <Stat label="迁移物品" value={report.items_migrated.length} icon={<PackageCheck size={15} />} tone="accent" />
          <Stat label="贴图迁移" value={report.textures_migrated} icon={<Layers3 size={15} />} />
          <Stat label="着色器" value={`${report.shaders_migrated.length} / ${report.shaders_dropped.length}`} icon={<Sparkles size={15} />} />
          <Stat label="降级特性" value={report.dropped_features.length} icon={<XCircle size={15} />} tone="danger" />
          <Stat label="警告" value={report.warnings.length} icon={<AlertTriangle size={15} />} tone="warn" />
          <Stat label="输出文件" value={report.output_file_count} icon={<FileText size={15} />} />
        </div>
      </Panel>

      <div className="flex flex-col gap-7">
        {report.items_migrated.length > 0 && (
          <section>
            <SectionHeader
              eyebrow="ITEMS"
              title="迁移物品"
              description="由 OptiFine CIT 或原版 overrides 转换为 items 定义。"
              actions={<Badge tone="accent">{report.items_migrated.length}</Badge>}
            />
            <div className="mt-3 grid gap-2 md:grid-cols-2">
              {report.items_migrated.map((item, index) => (
                <Reveal key={`${item.item}-${index}`} index={index}>
                  <div className="panel-flat p-3.5">
                    <div className="flex items-center justify-between gap-3">
                      <code className="mono min-w-0 truncate text-[12.5px] font-semibold text-ink">{item.item}</code>
                      <Badge tone="neutral" className="flex-none">{item.rules} 条规则</Badge>
                    </div>
                    <div className="mt-1.5 text-[11.5px] text-muted">条件：{item.condition}</div>
                    <div className="mono mt-1 truncate text-[10.5px] text-faint" title={item.source}>
                      {item.source}
                    </div>
                  </div>
                </Reveal>
              ))}
            </div>
          </section>
        )}

        {report.dropped_features.length > 0 && (
          <section>
            <SectionHeader
              eyebrow="DROPPED"
              title="显式降级"
              description="无原生等价条件，游戏内不再生效；这些项不会被静默丢弃。"
              actions={<Badge tone="danger">{report.dropped_features.length}</Badge>}
            />
            <div className="mt-3 flex flex-col gap-2">
              {report.dropped_features.map((feature, index) => (
                <Reveal key={`${feature.feature}-${index}`} index={index}>
                  <div className="rounded-[14px] border border-danger/25 bg-danger/10 p-3.5">
                    <div className="flex items-start gap-2.5">
                      <XCircle size={15} className="mt-0.5 flex-none text-danger" />
                      <div className="min-w-0">
                        <div className="text-[12.5px] font-semibold text-danger">{feature.feature}</div>
                        <div className="mt-1 text-[11.5px] leading-relaxed text-muted">{feature.reason}</div>
                        {feature.item && <div className="mono mt-1 text-[10.5px] text-faint">{feature.item}</div>}
                      </div>
                    </div>
                  </div>
                </Reveal>
              ))}
            </div>
          </section>
        )}

        {(report.shaders_migrated.length > 0 || report.shaders_dropped.length > 0) && (
          <section>
            <SectionHeader eyebrow="SHADERS" title="着色器" description="迁移到新基线或回退原版的着色器文件。" />
            <div className="mt-3 grid gap-3 md:grid-cols-2">
              {report.shaders_migrated.length > 0 && (
                <div className="panel-flat p-4">
                  <div className="mb-3 flex items-center justify-between gap-2">
                    <span className="flex items-center gap-2 text-[12px] font-medium text-ink">
                      <Dot tone="success" />
                      已迁移
                    </span>
                    <span className="num text-[11px] text-faint">{report.shaders_migrated.length}</span>
                  </div>
                  <div className="flex flex-col gap-2">
                    {report.shaders_migrated.map((shader, index) => (
                      <Reveal key={`${shader}-${index}`} index={index} className="flex items-center gap-2">
                        <Dot tone="success" />
                        <code className="mono min-w-0 truncate text-[11.5px] text-muted">{shader}</code>
                      </Reveal>
                    ))}
                  </div>
                </div>
              )}
              {report.shaders_dropped.length > 0 && (
                <div className="panel-flat p-4">
                  <div className="mb-3 flex items-center justify-between gap-2">
                    <span className="flex items-center gap-2 text-[12px] font-medium text-ink">
                      <Dot tone="warn" />
                      已放弃 / 回退原版
                    </span>
                    <span className="num text-[11px] text-faint">{report.shaders_dropped.length}</span>
                  </div>
                  <div className="flex flex-col gap-2">
                    {report.shaders_dropped.map((shader, index) => (
                      <Reveal key={`${shader}-${index}`} index={index} className="flex items-center gap-2">
                        <Dot tone="warn" />
                        <code className="mono min-w-0 truncate text-[11.5px] text-muted">{shader}</code>
                      </Reveal>
                    ))}
                  </div>
                </div>
              )}
            </div>
          </section>
        )}

        {report.warnings.length > 0 && (
          <section>
            <SectionHeader
              eyebrow="WARNINGS"
              title="警告"
              description="已记录但不影响输出可用性的诊断信息。"
              actions={<Badge tone="warn">{report.warnings.length}</Badge>}
            />
            <div className="mt-3 flex flex-col gap-2">
              {report.warnings.map((warning, index) => (
                <Reveal key={`${warning}-${index}`} index={index}>
                  <div className="panel-flat flex items-start gap-2.5 p-3">
                    <AlertTriangle size={14} className="mt-0.5 flex-none text-warn" />
                    <span className="min-w-0 text-[12px] leading-relaxed text-muted">{warning}</span>
                  </div>
                </Reveal>
              ))}
            </div>
          </section>
        )}
      </div>
    </div>
  );
}
