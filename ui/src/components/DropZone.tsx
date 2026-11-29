import { useEffect, useState } from "react";
import clsx from "clsx";
import { Archive, FileSearch, FolderOpen, RefreshCw, X } from "lucide-react";
import { basename, dirname } from "../lib/format";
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
  onAnalyze,
  onClear,
  busy,
  analyzing,
}: {
  value: string;
  onPick: () => void;
  onAnalyze: () => void;
  onClear: () => void;
  busy?: boolean;
  analyzing?: boolean;
}) {
  const dragging = useDragActive();

  return (
    <div
      className={clsx(
        "relative overflow-hidden rounded-[20px] border border-dashed transition-all duration-300",
        dragging
          ? "border-accent/70 bg-accent/[0.07] shadow-[0_0_0_4px_var(--accent-ring),0_24px_60px_-30px_var(--accent)]"
          : "border-line-strong bg-surface/50 hover:border-line-strong hover:bg-surface",
      )}
    >
      <div className="pixel-grid pointer-events-none absolute inset-0 opacity-60 [mask-image:radial-gradient(70%_80%_at_50%_40%,#000_20%,transparent_85%)]" />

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
              <span className="truncate text-[15px] font-semibold text-ink">{basename(value)}</span>
              <Badge tone="accent">已选择</Badge>
            </div>
            <div className="mono mt-1 truncate text-[11px] text-faint">{dirname(value) || "资源包目录"}</div>
          </div>
          <div className="flex items-center gap-2">
            <Button variant="secondary" size="sm" onClick={onPick}>
              <RefreshCw size={13} />
              更换
            </Button>
            <Button variant="primary" size="sm" onClick={onAnalyze} disabled={busy}>
              {analyzing ? <Spinner size={13} /> : <FileSearch size={13} />}
              {analyzing ? "分析中" : "分析"}
            </Button>
            <IconButton label="清除输入" onClick={onClear} className="h-8 w-8">
              <X size={14} />
            </IconButton>
          </div>
        </div>
      ) : (
        <div className="relative flex flex-col items-center gap-3 px-6 py-10 text-center">
          <div className="float-slow relative flex h-16 w-16 items-center justify-center rounded-[20px] border border-line bg-gradient-to-br from-surface-2 to-transparent">
            <FolderOpen size={26} className="text-accent" />
            <div className="absolute -right-1.5 -top-1.5 h-3 w-3 rounded-sm border border-accent/40 bg-accent/20" />
            <div className="absolute -bottom-2 left-2 h-2 w-2 rounded-sm border border-accent-2/40 bg-accent-2/20" />
          </div>
          <div>
            <div className="text-[15px] font-semibold text-ink">
              {dragging ? "松开以载入资源包" : "把资源包拖到这里"}
            </div>
            <div className="mt-1 text-[12px] text-muted">
              支持 .zip / .rar（原生固实 RAR）以及解包后的资源包目录
            </div>
          </div>
          <div className="mt-1 flex items-center gap-2">
            <Button variant="secondary" size="sm" onClick={onPick}>
              <FolderOpen size={13} />
              选择文件
            </Button>
            <Button variant="ghost" size="sm" onClick={onAnalyze} disabled={busy}>
              先分析再转换
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
