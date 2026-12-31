import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { motion, useReducedMotion } from "motion/react";
import clsx from "clsx";
import { Archive, FileSearch, FolderOpen, RefreshCw, X } from "lucide-react";
import { basename, dirname, normalizePath } from "../lib/format";
import { Badge, Button, IconButton, Spinner } from "./ui";

export function useDragActive(): boolean {
  const [active, setActive] = useState(false);
  useEffect(() => {
    const on = () => setActive(true);
    const off = () => setActive(false);
    window.addEventListener("rpc-drag-enter", on);
    window.addEventListener("rpc-drag-leave", off);
    window.addEventListener("rpc-file-drop", off);
    return () => {
      window.removeEventListener("rpc-drag-enter", on);
      window.removeEventListener("rpc-drag-leave", off);
      window.removeEventListener("rpc-file-drop", off);
    };
  }, []);
  return active;
}

export function DropZone({
  value,
  onPick,
  onPickFolder,
  onAnalyze,
  onClear,
  busy,
  analyzing,
  emptyTitle = "把资源包拖到这里",
  draggingTitle = "松开以载入资源包",
  emptyDescription = "支持 .zip / .rar（原生固实 RAR）以及解包后的资源包目录",
  analyzeLabel = "分析",
  compact = false,
}: {
  value: string;
  onPick: () => void;
  onPickFolder?: () => void;
  onAnalyze: () => void;
  onClear: () => void;
  busy?: boolean;
  analyzing?: boolean;
  emptyTitle?: string;
  draggingTitle?: string;
  emptyDescription?: string;
  analyzeLabel?: string;
  compact?: boolean;
}) {
  const dragging = useDragActive();
  const reduce = Boolean(useReducedMotion());
  const contentRef = useRef<HTMLDivElement>(null);
  const [contentHeight, setContentHeight] = useState<number | null>(null);

  useLayoutEffect(() => {
    const element = contentRef.current;
    if (!element) return;
    const update = () => setContentHeight(element.getBoundingClientRect().height);
    update();
    const observer = new ResizeObserver(update);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  return (
    <motion.div
      initial={false}
      animate={reduce || contentHeight === null ? undefined : { height: contentHeight }}
      transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
      style={{ overflow: "hidden", height: reduce || contentHeight === null ? "auto" : undefined }}
      className={clsx(
        "relative rounded-[20px] border border-dashed transition-[border-color,background-color,box-shadow] duration-300",
        dragging
          ? "border-accent/70 bg-accent/[0.07] shadow-[0_0_0_4px_var(--accent-ring),0_24px_60px_-30px_var(--accent)]"
          : "border-line-strong bg-surface/50 hover:border-line-strong hover:bg-surface",
      )}
    >
      <div className="pixel-grid pointer-events-none absolute inset-0 opacity-60 [mask-image:radial-gradient(70%_80%_at_50%_40%,#000_20%,transparent_85%)]" />

      <div ref={contentRef}>
        <motion.div
          key={value ? "selected" : "empty"}
          initial={reduce ? false : { opacity: 0 }}
          animate={{ opacity: 1 }}
          transition={{ duration: reduce ? 0.12 : 0.16, ease: [0.22, 1, 0.36, 1] }}
        >

      {value ? (
        <div className="relative flex flex-wrap items-center gap-4 p-5">
          <div className="relative flex h-14 w-14 flex-none items-center justify-center rounded-2xl border border-accent/25 bg-gradient-to-br from-accent/20 to-accent-2/5">
            <Archive size={22} className="text-accent" />
            <span className="absolute -bottom-1 -right-1 rounded-md border border-line bg-canvas px-1 py-px text-[9px] font-bold uppercase tracking-wider text-muted">
              {value.toLowerCase().endsWith(".rar") ? "rar" : value.toLowerCase().endsWith(".zip") ? "zip" : "dir"}
            </span>
          </div>
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <span className="min-w-0 flex-1 truncate text-[15px] font-semibold text-ink" title={basename(value)}>
                {basename(value)}
              </span>
              <Badge tone="accent" className="flex-none">
                已选择
              </Badge>
            </div>
            <div className="mono mt-1 truncate text-[11px] text-faint">{normalizePath(dirname(value)) || "资源包目录"}</div>
          </div>
          <div className="flex items-center gap-2">
            <Button variant="secondary" size="sm" onClick={onPick}>
              <RefreshCw size={13} />
              更换
            </Button>
            <Button variant="primary" size="sm" onClick={onAnalyze} disabled={busy || analyzing}>
              {analyzing ? <Spinner size={13} /> : <FileSearch size={13} />}
              {analyzing ? "分析中" : analyzeLabel}
            </Button>
            <IconButton label="清除输入" onClick={onClear} className="h-8 w-8">
              <X size={14} />
            </IconButton>
          </div>
        </div>
      ) : (
        <div
          className={clsx(
            "relative flex flex-col items-center gap-3 px-6 text-center",
            compact ? "py-6" : "py-10",
          )}
        >
          <div
            className={clsx(
              "float-slow relative flex items-center justify-center rounded-[20px] border border-line bg-gradient-to-br from-surface-2 to-transparent",
              compact ? "h-12 w-12 rounded-2xl" : "h-16 w-16",
            )}
          >
            <FolderOpen size={compact ? 21 : 26} className="text-accent" />
            <div className="absolute -right-1.5 -top-1.5 h-3 w-3 rounded-sm border border-accent/40 bg-accent/20" />
            <div className="absolute -bottom-2 left-2 h-2 w-2 rounded-sm border border-accent-2/40 bg-accent-2/20" />
          </div>
          <div>
            <div className={clsx("font-semibold text-ink", compact ? "text-[14px]" : "text-[15px]")}>
              {dragging ? draggingTitle : emptyTitle}
            </div>
            <div className="mt-1 text-[12px] text-muted">{emptyDescription}</div>
          </div>
          <div className="mt-1 flex flex-wrap items-center justify-center gap-2">
            <Button variant="secondary" size="sm" onClick={onPick}>
              <FolderOpen size={13} />
              选择文件
            </Button>
            {onPickFolder ? (
              <Button variant="ghost" size="sm" onClick={onPickFolder}>
                选择目录
              </Button>
            ) : (
              <Button variant="ghost" size="sm" onClick={onAnalyze} disabled={busy}>
                先分析再转换
              </Button>
            )}
          </div>
        </div>
      )}
        </motion.div>
      </div>
    </motion.div>
  );
}
