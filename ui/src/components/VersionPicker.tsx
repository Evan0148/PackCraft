import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "motion/react";
import clsx from "clsx";
import { Check, ChevronDown, Search } from "lucide-react";
import type { TargetInfo } from "../lib/types";

const POPOVER_WIDTH = 344;
const POPOVER_ESTIMATED_HEIGHT = 360;

interface PopoverPosition {
  left: number;
  width: number;
  top?: number;
  bottom?: number;
}

export function VersionPicker({
  value,
  onChange,
  targets,
  className,
}: {
  value: string;
  onChange: (version: string) => void;
  targets: TargetInfo[];
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [position, setPosition] = useState<PopoverPosition | null>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);

  const updatePosition = () => {
    const element = rootRef.current;
    if (!element) return;
    const rect = element.getBoundingClientRect();
    const left = Math.max(12, Math.min(rect.left, window.innerWidth - POPOVER_WIDTH - 12));
    const spaceBelow = window.innerHeight - rect.bottom;
    const spaceAbove = rect.top;
    const openUp = spaceBelow < POPOVER_ESTIMATED_HEIGHT && spaceAbove > spaceBelow;
    setPosition({
      left,
      width: POPOVER_WIDTH,
      ...(openUp ? { bottom: window.innerHeight - rect.top + 8 } : { top: rect.bottom + 8 }),
    });
  };

  useLayoutEffect(() => {
    if (open) updatePosition();
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (!rootRef.current?.contains(target) && !popoverRef.current?.contains(target)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    const onReposition = () => updatePosition();
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    window.addEventListener("scroll", onReposition, true);
    window.addEventListener("resize", onReposition);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
      window.removeEventListener("scroll", onReposition, true);
      window.removeEventListener("resize", onReposition);
    };
  }, [open]);

  const current =
    targets.find((target) => target.versions.includes(value)) ?? targets.find((target) => target.version === value);
  const needle = query.trim().toLowerCase();
  const list = targets.filter(
    (target) => !needle || target.versions.some((version) => version.toLowerCase().includes(needle)),
  );

  return (
    <div ref={rootRef} className={clsx("relative", className)}>
      <button
        type="button"
        onClick={() => setOpen((prev) => !prev)}
        className="input flex items-center justify-between text-left"
        aria-haspopup="listbox"
        aria-expanded={open}
      >
        <span className="flex min-w-0 items-center gap-2">
          <span className="num truncate text-[13px] font-semibold text-ink">{current?.version ?? value}</span>
          {current && (
            <span className="num flex-none rounded-md border border-line bg-surface-2 px-1.5 py-px text-[10px] font-semibold text-muted">
              format {current.packFormat}
            </span>
          )}
        </span>
        <ChevronDown size={14} className={clsx("flex-none text-faint transition-transform duration-200", open && "rotate-180")} />
      </button>

      {createPortal(
        <AnimatePresence>
          {open && position && (
            <motion.div
              ref={popoverRef}
              role="listbox"
              style={{
                position: "fixed",
                left: position.left,
                top: position.top,
                bottom: position.bottom,
                width: position.width,
                zIndex: 120,
              }}
              className="panel-pop p-2"
              initial={{ opacity: 0, y: position.bottom ? 6 : -6, scale: 0.99 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: position.bottom ? 4 : -4, scale: 0.995 }}
              transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
            >
              <div className="relative mb-1.5">
                <Search size={13} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-faint" />
                <input
                  autoFocus
                  value={query}
                  onChange={(event) => setQuery(event.target.value)}
                  placeholder="搜索版本，例如 1.8 / 1.21 / 26.3"
                  className="input input-icon-left h-9 text-[12px]"
                />
              </div>
              <div className="scroll-area max-h-[292px] overflow-y-auto pr-1">
                {list.map((target) => {
                  const selected = target.version === current?.version;
                  return (
                    <button
                      key={target.version}
                      type="button"
                      role="option"
                      aria-selected={selected}
                      onClick={() => {
                        onChange(target.version);
                        setOpen(false);
                      }}
                      className={clsx(
                        "flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left transition-colors",
                        selected ? "bg-accent/10" : "hover:bg-surface-2",
                      )}
                    >
                      <span className="min-w-0 flex-1">
                        <span className="flex items-center gap-1.5">
                          <span className="num text-[12.5px] font-semibold text-ink">{target.version}</span>
                          {target.useItemDefinitions && (
                            <span className="rounded border border-accent-2/25 bg-accent-2/10 px-1 py-px text-[9px] font-semibold leading-tight text-accent-2">
                              items
                            </span>
                          )}
                          {target.newShaderSystem && (
                            <span className="rounded border border-accent-3/25 bg-accent-3/10 px-1 py-px text-[9px] font-semibold leading-tight text-accent-3">
                              shaders
                            </span>
                          )}
                        </span>
                        <span className="mt-0.5 block truncate text-[10.5px] text-faint">
                          {target.versions.length > 1
                            ? `${target.versions[0]} – ${target.versions[target.versions.length - 1]} · ${target.versions.length} 个版本`
                            : "单一版本"}
                        </span>
                      </span>
                      <span className="num flex-none text-[10.5px] text-faint">fmt {target.packFormat}</span>
                      {selected && <Check size={13} className="flex-none text-accent" />}
                    </button>
                  );
                })}
                {list.length === 0 && (
                  <div className="px-3 py-7 text-center text-[12px] text-faint">没有匹配的版本</div>
                )}
              </div>
            </motion.div>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </div>
  );
}

