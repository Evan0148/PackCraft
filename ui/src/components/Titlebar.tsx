import { Maximize2, Minus, Moon, Sun, X } from "lucide-react";
import { windowControl } from "../lib/bridge";
import { useApp } from "../store/app";
import { IconButton } from "./ui";

function Logo() {
  return (
    <div className="relative flex h-7 w-7 items-center justify-center rounded-[9px] border border-accent/30 bg-gradient-to-br from-accent/25 to-accent-2/10 shadow-[0_6px_16px_-8px_rgba(61,232,168,0.6)]">
      <svg width="15" height="15" viewBox="0 0 15 15" aria-hidden>
        <rect x="6" y="1" width="3" height="3" fill="var(--accent)" />
        <rect x="4" y="4" width="7" height="3" fill="var(--accent)" opacity="0.85" />
        <rect x="6" y="7" width="3" height="4" fill="var(--accent)" opacity="0.7" />
        <rect x="6" y="11" width="3" height="3" fill="var(--accent)" opacity="0.5" />
        <rect x="9" y="4" width="2" height="2" fill="var(--accent-2)" />
      </svg>
    </div>
  );
}

export function Titlebar({ pageTitle }: { pageTitle: string }) {
  const resolvedTheme = useApp((s) => s.resolvedTheme);
  const toggleTheme = useApp((s) => s.toggleTheme);

  return (
    <header
      data-tauri-drag-region
      className="relative z-30 flex h-11 flex-none items-center gap-3 border-b border-line bg-canvas/55 px-3 backdrop-blur-xl"
    >
      <div className="flex items-center gap-2.5 pl-1">
        <Logo />
        <div className="leading-none">
          <div className="text-[12.5px] font-semibold tracking-[-0.01em] text-ink">PackCraft</div>
          <div className="mt-1 text-[10px] font-medium uppercase tracking-[0.16em] text-faint">
            Migration Workbench
          </div>
        </div>
      </div>

      <div className="mx-2 h-4 w-px bg-line" />

      <div data-tauri-drag-region className="min-w-0 flex-1 select-none">
        <span className="text-[11.5px] text-faint">{pageTitle}</span>
      </div>

      <div className="no-drag flex items-center gap-0.5">
        <IconButton label={resolvedTheme === "dark" ? "切换到浅色" : "切换到深色"} onClick={toggleTheme} className="mr-1">
          {resolvedTheme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
        </IconButton>
        <button
          type="button"
          aria-label="最小化"
          className="flex h-7 w-9 items-center justify-center rounded-md text-muted transition-colors hover:bg-surface-2 hover:text-ink"
          onClick={() => void windowControl("minimize")}
        >
          <Minus size={14} />
        </button>
        <button
          type="button"
          aria-label="最大化"
          className="flex h-7 w-9 items-center justify-center rounded-md text-muted transition-colors hover:bg-surface-2 hover:text-ink"
          onClick={() => void windowControl("toggle-maximize")}
        >
          <Maximize2 size={12.5} />
        </button>
        <button
          type="button"
          aria-label="关闭"
          className="flex h-7 w-9 items-center justify-center rounded-md text-muted transition-colors hover:bg-danger hover:text-white"
          onClick={() => void windowControl("close")}
        >
          <X size={15} />
        </button>
      </div>
    </header>
  );
}
