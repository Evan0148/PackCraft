import { useEffect, useMemo, useRef, useState } from "react";
import { motion, useReducedMotion } from "motion/react";
import clsx from "clsx";
import {
  Boxes,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Film,
  LayoutGrid,
  List,
  Search,
  X,
} from "lucide-react";
import {
  Badge,
  Button,
  EmptyState,
  Panel,
  Segmented,
} from "../../components/ui";
import { invoke } from "../../lib/bridge";
import { formatBytes } from "../../lib/format";
import type { SplitBlockTexture } from "../../lib/types";
import "./splitAnimations.css";

const PAGE_SIZE = 48;

type FilterMode = "all" | "selected" | "unselected" | "animated";
type SortMode = "default" | "name" | "size" | "resolution";
type ViewMode = "grid" | "list";

const SORT_OPTIONS: Array<{ value: SortMode; label: string }> = [
  { value: "default", label: "默认排序" },
  { value: "name", label: "按名称" },
  { value: "size", label: "按大小" },
  { value: "resolution", label: "按分辨率" },
];

interface SplitBlocksViewProps {
  inputPath: string;
  blocks: SplitBlockTexture[];
  selectedBlocks: Set<string>;
  previews: Record<string, string>;
  onMergePreviews: (next: Record<string, string>) => void;
  onToggleBlock: (path: string) => void;
  onBatchSelect: (paths: string[], mode: "add" | "invert" | "clear") => void;
  onBack: () => void;
}

export function SplitBlocksView({
  inputPath,
  blocks,
  selectedBlocks,
  previews,
  onMergePreviews,
  onToggleBlock,
  onBatchSelect,
  onBack,
}: SplitBlocksViewProps) {
  const [category, setCategory] = useState<string>("all");
  const [query, setQuery] = useState("");
  const [filterMode, setFilterMode] = useState<FilterMode>("all");
  const [sortMode, setSortMode] = useState<SortMode>("default");
  const [sortOpen, setSortOpen] = useState(false);
  const [viewMode, setViewMode] = useState<ViewMode>("grid");
  const [page, setPage] = useState(0);
  const [loadingThumbs, setLoadingThumbs] = useState(false);
  const inflightRef = useRef<Set<string>>(new Set());
  const sortRef = useRef<HTMLDivElement>(null);
  const mountedRef = useRef(true);
  const reduce = Boolean(useReducedMotion());

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  useEffect(() => {
    if (!sortOpen) return undefined;
    const onPointerDown = (event: MouseEvent) => {
      if (sortRef.current && !sortRef.current.contains(event.target as Node)) {
        setSortOpen(false);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        setSortOpen(false);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [sortOpen]);

  useEffect(() => {
    inflightRef.current.clear();
  }, [inputPath]);

  const categories = useMemo(() => {
    const map = new Map<string, { key: string; label: string; count: number }>();
    for (const item of blocks) {
      const existing = map.get(item.category);
      if (existing) existing.count += 1;
      else map.set(item.category, { key: item.category, label: item.category_label, count: 1 });
    }
    return [
      { key: "all", label: "全部", count: blocks.length },
      ...Array.from(map.values()),
    ];
  }, [blocks]);

  const stats = useMemo(() => {
    let selectedCount = 0;
    let selectedBytes = 0;
    let animatedCount = 0;
    for (const item of blocks) {
      if (item.animated) animatedCount += 1;
      if (selectedBlocks.has(item.path)) {
        selectedCount += 1;
        selectedBytes += item.bytes;
      }
    }
    return { selectedCount, selectedBytes, animatedCount };
  }, [blocks, selectedBlocks]);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    const list = blocks.filter((item) => {
      if (category !== "all" && item.category !== category) return false;
      if (filterMode === "selected" && !selectedBlocks.has(item.path)) return false;
      if (filterMode === "unselected" && selectedBlocks.has(item.path)) return false;
      if (filterMode === "animated" && !item.animated) return false;
      if (!needle) return true;
      return (
        item.label.toLowerCase().includes(needle) ||
        item.id.toLowerCase().includes(needle) ||
        item.path.toLowerCase().includes(needle) ||
        item.namespace.toLowerCase().includes(needle) ||
        item.category_label.toLowerCase().includes(needle)
      );
    });

    if (sortMode === "default") return list;
    const copy = [...list];
    if (sortMode === "name") {
      copy.sort((a, b) => a.label.localeCompare(b.label, "zh-CN") || a.id.localeCompare(b.id));
    } else if (sortMode === "size") {
      copy.sort((a, b) => b.bytes - a.bytes || a.id.localeCompare(b.id));
    } else if (sortMode === "resolution") {
      copy.sort((a, b) => {
        const ra = (a.width ?? 0) * (a.height ?? 0);
        const rb = (b.width ?? 0) * (b.height ?? 0);
        return rb - ra || a.id.localeCompare(b.id);
      });
    }
    return copy;
  }, [blocks, category, filterMode, query, selectedBlocks, sortMode]);

  const totalPages = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE));
  const safePage = Math.min(page, totalPages - 1);

  useEffect(() => {
    setPage(0);
  }, [category, query, filterMode, sortMode]);

  const visible = useMemo(
    () => filtered.slice(safePage * PAGE_SIZE, (safePage + 1) * PAGE_SIZE),
    [filtered, safePage],
  );

  useEffect(() => {
    if (!inputPath || visible.length === 0) return;
    const missing = visible
      .map((item) => item.path)
      .filter((path) => !(path in previews) && !inflightRef.current.has(path));
    if (missing.length === 0) return;

    missing.forEach((path) => inflightRef.current.add(path));
    setLoadingThumbs(true);
    let alive = true;

    void invoke<Record<string, string>>("split_block_previews", {
      inputPath,
      paths: missing,
    })
      .then((res) => {
        if (!alive || !mountedRef.current) return;
        if (res && Object.keys(res).length > 0) {
          onMergePreviews(res);
        }
      })
      .catch(() => {
        // 缩略图失败时保留占位图标，不阻断选择操作
      })
      .finally(() => {
        missing.forEach((path) => inflightRef.current.delete(path));
        if (alive && mountedRef.current) {
          setLoadingThumbs(false);
        }
      });

    return () => {
      alive = false;
    };
  }, [inputPath, onMergePreviews, previews, visible]);

  const filteredPaths = useMemo(() => filtered.map((item) => item.path), [filtered]);
  const allFilteredSelected =
    filteredPaths.length > 0 && filteredPaths.every((path) => selectedBlocks.has(path));

  const formatDims = (item: SplitBlockTexture) => {
    if (item.width && item.height) return `${item.width}×${item.height}`;
    return "未知尺寸";
  };

  return (
    <div className="flex flex-col gap-4">
      {/* Status summary bar (adapted from Lmn-copy .update-status-bar) */}
      <Panel glow className="flex flex-wrap items-center justify-between gap-4 px-5 py-4">
        <div className="flex min-w-0 items-center gap-3.5">
          <div className="flex h-11 w-11 flex-none items-center justify-center rounded-xl border border-accent/25 bg-accent/10 text-accent shadow-[inset_0_1px_0_rgba(255,255,255,0.08)]">
            <Boxes size={20} />
          </div>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-[15px] font-semibold text-ink">方块贴图清单</span>
              <Badge tone={stats.selectedCount > 0 ? "accent" : "neutral"}>
                已选 {stats.selectedCount} / {blocks.length} 张
              </Badge>
              {stats.animatedCount > 0 && (
                <Badge tone="info">
                  <Film size={11} />
                  {stats.animatedCount} 张动态
                </Badge>
              )}
            </div>
            <div className="mt-1 flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-[12px] text-muted">
              <span className="num">选中体积 {formatBytes(stats.selectedBytes)}</span>
              <span className="hidden text-faint sm:inline">·</span>
              <span>导出时自动带上同名 .png.mcmeta 动画配置</span>
            </div>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Button
            size="sm"
            variant="ghost"
            onClick={() => onBatchSelect(filteredPaths, "add")}
            disabled={filteredPaths.length === 0 || allFilteredSelected}
          >
            全选当前
          </Button>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => onBatchSelect(filteredPaths, "invert")}
            disabled={filteredPaths.length === 0}
          >
            反选
          </Button>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => onBatchSelect([], "clear")}
            disabled={stats.selectedCount === 0}
          >
            清空
          </Button>
          <Button size="sm" variant="primary" onClick={onBack}>
            完成并返回
          </Button>
        </div>
      </Panel>

      {/* Category pivot tabs + filters (adapted from Lmn-copy .pivot-container) */}
      <Panel className="relative z-20 overflow-visible">
        <div className="block-pivot-scroll flex items-center gap-1 overflow-x-auto border-b border-line px-3 pt-2">
          {categories.map((tab) => {
            const active = category === tab.key;
            return (
              <button
                key={tab.key}
                type="button"
                onClick={() => setCategory(tab.key)}
                className={clsx(
                  "relative flex flex-none items-center gap-1.5 whitespace-nowrap px-3 pb-2.5 pt-2 text-[12.5px] font-medium transition-colors",
                  active ? "text-ink" : "text-muted hover:text-ink",
                )}
              >
                <span>{tab.label}</span>
                <span
                  className={clsx(
                    "num rounded-full px-1.5 py-px text-[10px] leading-tight",
                    active ? "bg-accent/15 text-accent" : "bg-surface-2 text-faint",
                  )}
                >
                  {tab.count}
                </span>
                {active && (
                  <motion.span
                    layoutId="split-blocks-pivot"
                    transition={
                      reduce
                        ? { duration: 0 }
                        : { type: "spring", stiffness: 290, damping: 32 }
                    }
                    className="absolute inset-x-2 bottom-0 h-[2px] rounded-full bg-accent shadow-[0_0_8px_var(--accent)]"
                  />
                )}
              </button>
            );
          })}
        </div>

        <div className="flex flex-wrap items-center gap-2.5 px-4 py-3">
          <div className="relative min-w-[200px] flex-1">
            <Search
              size={14}
              className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-faint"
            />
            <input
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="搜索方块名、ID 或路径…"
              className="input block-search-input w-full"
            />
            {query && (
              <button
                type="button"
                aria-label="清空搜索"
                onClick={() => setQuery("")}
                className="absolute right-2 top-1/2 flex h-5 w-5 -translate-y-1/2 items-center justify-center rounded-md text-faint hover:bg-surface-2 hover:text-ink"
              >
                <X size={12} />
              </button>
            )}
          </div>

          <Segmented<FilterMode>
            size="sm"
            value={filterMode}
            onChange={setFilterMode}
            options={[
              { value: "all", label: "全部" },
              { value: "selected", label: "已选" },
              { value: "unselected", label: "未选" },
              { value: "animated", label: "动态" },
            ]}
          />

          <div className="flex flex-none items-center gap-2">
            <div ref={sortRef} className="relative">
              <button
                type="button"
                aria-haspopup="listbox"
                aria-expanded={sortOpen}
                aria-label="排序方式"
                onClick={() => setSortOpen((prev) => !prev)}
                className={clsx(
                  "flex h-[34px] w-[112px] items-center justify-between gap-1.5 rounded-[11px] border px-3 text-[12px] font-medium transition-colors",
                  sortOpen
                    ? "border-accent/55 bg-surface text-ink shadow-[0_0_0_3px_var(--accent-ring)]"
                    : "border-line bg-surface-2/60 text-ink hover:border-line-strong hover:bg-surface-2",
                )}
              >
                <span className="truncate">
                  {SORT_OPTIONS.find((item) => item.value === sortMode)?.label}
                </span>
                <ChevronDown
                  size={13}
                  className={clsx(
                    "flex-none text-muted transition-transform duration-150",
                    sortOpen && "rotate-180 text-accent",
                  )}
                />
              </button>
              {sortOpen && (
                <div
                  role="listbox"
                  aria-label="排序方式"
                  className="panel-pop absolute left-0 top-[calc(100%+6px)] z-50 w-[132px] overflow-hidden p-1"
                >
                  {SORT_OPTIONS.map((option) => {
                    const active = option.value === sortMode;
                    return (
                      <button
                        key={option.value}
                        type="button"
                        role="option"
                        aria-selected={active}
                        onClick={() => {
                          setSortMode(option.value);
                          setSortOpen(false);
                        }}
                        className={clsx(
                          "flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[12px] transition-colors",
                          active
                            ? "bg-accent/12 font-medium text-accent"
                            : "text-ink hover:bg-surface-2",
                        )}
                      >
                        <span>{option.label}</span>
                        {active && <Check size={12} />}
                      </button>
                    );
                  })}
                </div>
              )}
            </div>

            <Segmented<ViewMode>
              size="sm"
              value={viewMode}
              onChange={setViewMode}
              options={[
                { value: "grid", label: <LayoutGrid size={13} /> },
                { value: "list", label: <List size={13} /> },
              ]}
            />
          </div>
        </div>
      </Panel>

      {/* Content grid / list */}
      {visible.length === 0 ? (
        <Panel className="relative z-0 p-5">
          <EmptyState
            icon={<Boxes size={24} />}
            title="没有匹配的方块贴图"
            description={
              blocks.length === 0
                ? "当前资源包中未检测到 textures/block(s) 目录下的 PNG 贴图。"
                : "尝试清空搜索词或切换分类 / 筛选条件。"
            }
            action={
              blocks.length > 0 ? (
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => {
                    setCategory("all");
                    setQuery("");
                    setFilterMode("all");
                  }}
                >
                  重置筛选
                </Button>
              ) : undefined
            }
          />
        </Panel>
      ) : viewMode === "grid" ? (
        <div className="relative z-0 grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-6">
          {visible.map((item) => {
            const checked = selectedBlocks.has(item.path);
            const thumb = previews[item.path];
            return (
              <button
                key={item.path}
                type="button"
                role="checkbox"
                aria-checked={checked}
                onClick={() => onToggleBlock(item.path)}
                className={clsx(
                  "pressable group relative flex flex-col overflow-hidden rounded-xl border p-2.5 text-left transition-all",
                  checked
                    ? "border-accent/45 bg-accent/[0.06] shadow-[0_0_0_1px_color-mix(in_srgb,var(--accent)_18%,transparent)]"
                    : "border-line bg-surface hover:border-line-strong hover:bg-surface-2/60",
                )}
              >
                <div className="block-thumb-checker relative flex aspect-square w-full items-center justify-center overflow-hidden rounded-lg border border-line/80">
                  {thumb ? (
                    <img
                      src={thumb}
                      alt={item.label}
                      draggable={false}
                      className="h-[72%] w-[72%] object-contain transition-transform duration-200 group-hover:scale-105"
                      style={{ imageRendering: "pixelated" }}
                    />
                  ) : (
                    <Boxes
                      size={24}
                      className={clsx("text-faint/60", loadingThumbs && "animate-pulse")}
                    />
                  )}

                  <span
                    className={clsx(
                      "absolute left-1.5 top-1.5 flex h-5 w-5 items-center justify-center rounded-md border transition-colors",
                      checked
                        ? "border-accent bg-accent text-accent-ink"
                        : "border-line-strong bg-surface-solid/85 text-transparent group-hover:border-accent/50",
                    )}
                  >
                    <Check size={12} strokeWidth={2.8} />
                  </span>

                  <div className="absolute bottom-1.5 right-1.5 flex items-center gap-1">
                    {item.animated && (
                      <span className="rounded bg-accent-2/90 px-1 py-0.5 text-[9.5px] font-semibold leading-none text-white shadow-sm">
                        动态
                      </span>
                    )}
                    <span className="num rounded bg-black/55 px-1 py-0.5 font-mono text-[9.5px] leading-none text-white/95 backdrop-blur-sm">
                      {formatDims(item)}
                    </span>
                  </div>
                </div>

                <div className="mt-2.5 min-w-0">
                  <div className="truncate text-[12.5px] font-medium text-ink">{item.label}</div>
                  <div className="mono mt-0.5 truncate text-[10.5px] text-faint">{item.id}.png</div>
                </div>

                <div className="mt-1.5 flex items-center justify-between gap-1.5 text-[10.5px] text-muted">
                  <span className="num">{formatBytes(item.bytes)}</span>
                  {item.namespace !== "minecraft" ? (
                    <span className="max-w-[78px] truncate rounded bg-surface-2 px-1.5 py-px font-mono text-[9.5px] text-muted">
                      {item.namespace}
                    </span>
                  ) : (
                    <span className="truncate text-[10px] text-faint">{item.category_label}</span>
                  )}
                </div>
              </button>
            );
          })}
        </div>
      ) : (
        <Panel className="relative z-0 divide-y divide-line overflow-hidden">
          {visible.map((item) => {
            const checked = selectedBlocks.has(item.path);
            const thumb = previews[item.path];
            return (
              <button
                key={item.path}
                type="button"
                role="checkbox"
                aria-checked={checked}
                onClick={() => onToggleBlock(item.path)}
                className={clsx(
                  "flex w-full items-center gap-3 px-4 py-2.5 text-left transition-colors",
                  checked ? "bg-accent/[0.06]" : "hover:bg-surface-2/50",
                )}
              >
                <span
                  className={clsx(
                    "flex h-[18px] w-[18px] flex-none items-center justify-center rounded-[5px] border transition-colors",
                    checked
                      ? "border-accent bg-accent text-accent-ink"
                      : "border-line-strong bg-surface text-transparent",
                  )}
                >
                  <Check size={11} strokeWidth={2.8} />
                </span>

                <div className="block-thumb-checker flex h-9 w-9 flex-none items-center justify-center overflow-hidden rounded-lg border border-line">
                  {thumb ? (
                    <img
                      src={thumb}
                      alt={item.label}
                      draggable={false}
                      className="h-7 w-7 object-contain"
                      style={{ imageRendering: "pixelated" }}
                    />
                  ) : (
                    <Boxes size={15} className="text-faint/60" />
                  )}
                </div>

                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="truncate text-[13px] font-medium text-ink">{item.label}</span>
                    {item.namespace !== "minecraft" && (
                      <Badge tone="violet" className="h-[18px] px-1.5 text-[9.5px]">
                        {item.namespace}
                      </Badge>
                    )}
                    {item.animated && (
                      <Badge tone="info" className="h-[18px] px-1.5 text-[9.5px]">
                        动态
                      </Badge>
                    )}
                  </div>
                  <div className="mono truncate text-[10.5px] text-faint">{item.path}</div>
                </div>

                <Badge tone="neutral" className="hidden sm:inline-flex">
                  {item.category_label}
                </Badge>
                <span className="num hidden w-[74px] text-right font-mono text-[11px] text-muted md:block">
                  {formatDims(item)}
                </span>
                <span className="num w-[68px] text-right text-[11.5px] text-muted">
                  {formatBytes(item.bytes)}
                </span>
              </button>
            );
          })}
        </Panel>
      )}

      {/* Pagination */}
      {filtered.length > PAGE_SIZE && (
        <div className="flex items-center justify-between gap-3 px-1 pt-1">
          <span className="num text-[12px] text-muted">
            显示 {safePage * PAGE_SIZE + 1}–{Math.min((safePage + 1) * PAGE_SIZE, filtered.length)} / 共{" "}
            {filtered.length} 张
          </span>
          <div className="flex items-center gap-2">
            <Button
              size="sm"
              variant="secondary"
              disabled={safePage === 0}
              onClick={() => setPage((p) => Math.max(0, p - 1))}
            >
              <ChevronLeft size={14} />
              上一页
            </Button>
            <span className="num px-2 text-[12px] font-medium text-ink">
              {safePage + 1} / {totalPages}
            </span>
            <Button
              size="sm"
              variant="secondary"
              disabled={safePage >= totalPages - 1}
              onClick={() => setPage((p) => Math.min(totalPages - 1, p + 1))}
            >
              下一页
              <ChevronRight size={14} />
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
