import { useEffect, useRef, useState } from "react";
import clsx from "clsx";
import { motion } from "motion/react";
import {
  ArrowLeft,
  Crosshair,
  FileText,
  ListChecks,
  Music2,
  PanelLeftClose,
  PanelLeftOpen,
  Settings2,
  ShieldCheck,
  Sparkles,
  Split,
} from "lucide-react";
import type { PageKey } from "../lib/nav";
import { PAGES } from "../lib/nav";
import { IconButton, Kbd } from "./ui";
import { useApp } from "../store/app";
import "../pages/split/splitAnimations.css";

export interface IslandParent {
  page: PageKey;
  onBack: () => void;
  backLabel?: string;
}

const ICONS: Record<PageKey, typeof Sparkles> = {
  convert: Sparkles,
  studio: Crosshair,
  queue: ListChecks,
  verify: ShieldCheck,
  report: FileText,
  settings: Settings2,
  split: Split,
  sound: Music2,
};

export function Sidebar({
  page,
  onChange,
  collapsed,
  onToggleCollapsed,
  queueCount,
  islandParent = null,
}: {
  page: PageKey;
  onChange: (page: PageKey) => void;
  collapsed: boolean;
  onToggleCollapsed: () => void;
  queueCount: number;
  islandParent?: IslandParent | null;
}) {
  const version = useApp((s) => s.ready);
  const prevIslandRef = useRef<IslandParent | null>(null);
  const [staggerReturn, setStaggerReturn] = useState(false);

  useEffect(() => {
    const wasIsland = prevIslandRef.current !== null;
    prevIslandRef.current = islandParent;
    if (wasIsland && !islandParent) {
      setStaggerReturn(true);
      const timer = window.setTimeout(() => setStaggerReturn(false), 1150);
      return () => window.clearTimeout(timer);
    }
    if (islandParent) {
      setStaggerReturn(false);
    }
    return undefined;
  }, [islandParent]);

  const visiblePages = islandParent
    ? PAGES.filter((item) => item.key === islandParent.page)
    : PAGES;

  return (
    <aside
      className={clsx(
        "relative z-20 flex flex-none flex-col border-r border-line bg-canvas/45 backdrop-blur-xl transition-[width] duration-500 ease-[cubic-bezier(0.22,1,0.36,1)]",
        collapsed ? "w-[74px]" : "w-[238px]",
      )}
    >
      <div className={clsx("flex h-12 flex-none items-center gap-2 px-3", collapsed && "justify-center")}>
        {!collapsed && (
          <span className="eyebrow">{islandParent ? "聚焦视图" : "工作区"}</span>
        )}
        <IconButton
          label={collapsed ? "展开侧栏" : "收起侧栏"}
          onClick={onToggleCollapsed}
          className={clsx(!collapsed && "ml-auto", "h-7 w-7")}
        >
          {collapsed ? <PanelLeftOpen size={15} /> : <PanelLeftClose size={15} />}
        </IconButton>
      </div>

      <nav className="flex min-h-0 flex-1 flex-col gap-1 overflow-x-hidden overflow-y-auto px-2.5 pb-3">
        {islandParent && (
          <>
            <button
              type="button"
              title={collapsed ? (islandParent.backLabel ?? "返回") : undefined}
              onClick={islandParent.onBack}
              className={clsx(
                "lmn-sidebar-back-enter group flex h-[40px] flex-none items-center gap-2.5 rounded-xl px-3 text-left text-muted transition-colors hover:bg-surface/80 hover:text-ink active:scale-[0.98]",
                collapsed && "justify-center gap-0 px-0",
              )}
            >
              <ArrowLeft size={16} className="flex-none transition-transform duration-200 group-hover:-translate-x-0.5" />
              {!collapsed && (
                <span className="truncate text-[13px] font-medium leading-tight">
                  {islandParent.backLabel ?? "返回"}
                </span>
              )}
            </button>
            <div className="mx-2 my-1.5 h-px flex-none bg-line" />
          </>
        )}

        {visiblePages.map((item, index) => {
          const Icon = ICONS[item.key];
          const active = islandParent ? item.key === islandParent.page : item.key === page;
          return (
            <button
              key={item.key}
              type="button"
              title={collapsed ? item.label : undefined}
              style={staggerReturn ? ({ "--nav-index": index } as React.CSSProperties) : undefined}
              onClick={() => (islandParent ? islandParent.onBack() : onChange(item.key))}
              className={clsx(
                "group relative flex h-[46px] flex-none items-center gap-3 rounded-xl px-3 text-left transition-colors",
                islandParent && "lmn-sidebar-island-parent",
                staggerReturn && "lmn-sidebar-item-stagger",
                active ? "text-ink" : "text-muted hover:bg-surface/70 hover:text-ink",
                collapsed && "justify-center gap-0 px-0",
              )}
            >
              {active && (
                <>
                  <motion.span
                    layoutId="nav-active"
                    className="absolute inset-0 rounded-xl border border-accent/20 bg-gradient-to-r from-accent/[0.14] via-accent/[0.05] to-transparent"
                    transition={{ type: "spring", stiffness: 260, damping: 30 }}
                  />
                  <span className="absolute left-0 top-1/2 h-5 w-[2.5px] -translate-y-1/2 rounded-full bg-accent shadow-[0_0_12px_var(--accent)]" />
                </>
              )}
              <Icon size={17} className={clsx("relative z-10 flex-none", active && "text-accent")} />
              <span
                aria-hidden={collapsed}
                className={clsx(
                  "relative z-10 min-w-0 overflow-hidden transition-[opacity,transform] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)]",
                  collapsed ? "max-w-0 -translate-x-1 opacity-0" : "max-w-full translate-x-0 opacity-100 delay-[60ms]",
                )}
              >
                <span className="block truncate text-[13px] font-medium leading-tight">{item.label}</span>
                <span className="mt-0.5 block truncate text-[10.5px] leading-tight text-faint">{item.hint}</span>
              </span>
              <span
                aria-hidden={collapsed}
                className={clsx(
                  "relative z-10 ml-auto flex items-center gap-1 overflow-hidden transition-[opacity,transform] duration-150 ease-[cubic-bezier(0.22,1,0.36,1)]",
                  collapsed ? "max-w-0 opacity-0" : "max-w-full opacity-100 delay-[60ms]",
                )}
              >
                {item.key === "queue" && queueCount > 0 ? (
                  <span className="rounded-full border border-accent/30 bg-accent/10 px-1.5 py-px text-[10px] font-semibold text-accent">
                    {queueCount}
                  </span>
                ) : (
                  <Kbd>{item.shortcut}</Kbd>
                )}
              </span>
              {collapsed && item.key === "queue" && queueCount > 0 && (
                <span className="absolute right-2 top-2 h-1.5 w-1.5 rounded-full bg-accent" />
              )}
            </button>
          );
        })}
      </nav>

      <div className={clsx("flex-none border-t border-line p-3", collapsed && "flex flex-col items-center gap-2")}>
        {collapsed ? (
          <div className="flex h-2 w-2 rounded-full bg-accent shadow-[0_0_10px_var(--accent)]" title="本地引擎就绪" />
        ) : (
          <>
            <div className="flex items-center gap-2 text-[11px] text-muted">
              <span
                className={clsx(
                  "h-1.5 w-1.5 rounded-full",
                  version ? "bg-accent shadow-[0_0_8px_var(--accent)]" : "bg-warn",
                )}
              />
              {version ? "本地引擎就绪" : "初始化中…"}
            </div>
            <div className="mt-1 text-[10.5px] text-faint">Tauri · rpc-core v0.1.0</div>
          </>
        )}
      </div>
    </aside>
  );
}

