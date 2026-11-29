import { motion } from "motion/react";
import clsx from "clsx";
import { Archive, FileArchive, X } from "lucide-react";
import { Badge, Dot, IconButton, ProgressBar } from "../../components/ui";
import { basename, formatBytes } from "../../lib/format";
import type { QueueItem } from "../../store/queue";
import { hasOverrides, QUEUE_GRID, STATUS_META } from "./shared";

export function QueueRow({
  item,
  busy,
  onEdit,
  onRemove,
}: {
  item: QueueItem;
  busy: boolean;
  onEdit: () => void;
  onRemove: () => void;
}) {
  const meta = STATUS_META[item.state];
  const running = item.state === "analyzing" || item.state === "converting";
  const isRar = item.filePath.toLowerCase().endsWith(".rar");
  const FileIcon = isRar ? FileArchive : Archive;

  return (
    <motion.div
      layout
      initial={{ opacity: 0, y: -8 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, x: 14 }}
      transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
      className={clsx(
        QUEUE_GRID,
        "-mx-2 rounded-xl px-2 py-2.5 transition-colors duration-150 hover:bg-surface/60",
      )}
    >
      {/* 文件 */}
      <div className="flex min-w-0 items-center gap-2.5">
        <div
          className={clsx(
            "flex h-8 w-8 flex-none items-center justify-center rounded-[9px] border",
            isRar ? "border-accent-3/25 bg-accent-3/10 text-accent-3" : "border-accent-2/25 bg-accent-2/10 text-accent-2",
          )}
        >
          <FileIcon size={15} />
        </div>
        <div className="min-w-0 flex-1">
          <button
            type="button"
            onClick={onEdit}
            title="点击为此包单独覆盖参数"
            className="block max-w-full truncate text-left text-[13px] font-medium text-ink transition-colors duration-150 hover:text-accent"
          >
            {basename(item.filePath)}
          </button>
          <div className="mono mt-0.5 truncate text-[10.5px] leading-tight text-faint" title={item.filePath}>
            {item.filePath}
          </div>
          {running && (
            <div className="mt-1.5 flex items-center gap-2">
              <div className="min-w-0 flex-1">
                <ProgressBar value={item.progress} indeterminate={item.progress == null} />
              </div>
              <span className="num flex-none text-[10px] font-medium text-accent">
                {item.progress == null ? "—" : `${Math.round(item.progress)}%`}
              </span>
              {item.stage && (
                <span className="max-w-[132px] flex-none truncate text-[10px] text-faint" title={item.stage}>
                  {item.stage}
                </span>
              )}
            </div>
          )}
        </div>
      </div>

      {/* 大小 */}
      <div className="num truncate text-[12px] text-muted" title={`${item.sizeBytes} bytes`}>
        {formatBytes(item.sizeBytes)}
      </div>

      {/* 参数 */}
      <div>
        <Badge tone={hasOverrides(item) ? "accent" : "neutral"}>
          {hasOverrides(item) ? "已自定义" : "默认"}
        </Badge>
      </div>

      {/* 状态 */}
      <div className="min-w-0">
        <Badge tone={meta.tone} className="gap-1.5">
          <Dot tone={meta.tone} pulse={meta.pulse} />
          {meta.label}
        </Badge>
      </div>

      {/* 耗时 */}
      <div className="num text-[12px] tabular-nums text-muted">
        {item.durationMs == null ? "—" : `${(item.durationMs / 1000).toFixed(1)}s`}
      </div>

      {/* 详情 */}
      <div className="min-w-0">
        <div className="truncate text-[12px] text-muted" title={item.detail || undefined}>
          {item.detail || <span className="text-faint">—</span>}
        </div>
      </div>

      {/* 移除 */}
      <div className="flex justify-end">
        <IconButton label="从队列移除" disabled={busy} onClick={onRemove} className="h-7 w-7">
          <X size={14} />
        </IconButton>
      </div>
    </motion.div>
  );
}
