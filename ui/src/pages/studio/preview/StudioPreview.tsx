import { useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { Info } from "lucide-react";
import { Badge, Dot, Panel, SectionHeader, Segmented } from "../../../components/ui";
import { EASE, HUD_TILES } from "../model";
import { Scene } from "./Scene";
import { PREVIEW_TABS, type PreviewTab, type StudioPreviewState } from "./types";

function summarize(state: StudioPreviewState, tab: PreviewTab): string {
  const s = state;
  const hudCount = HUD_TILES.filter((tile) => s.hud[tile.key]).length;
  switch (tab) {
    case "all":
      return `准星${s.crosshair.enabled ? "开" : "关"} · 附魔${s.glint.enabled ? "开" : "关"} · 鱼竿线${s.fishing.enabled ? "开" : "关"} · 选框${s.outline.enabled || s.hud.rainbowOutline ? "开" : "关"} · HUD ${hudCount}/7`;
    case "crosshair":
      return `像素准星 · ${s.crosshair.rainbow ? "动态彩虹" : "单色"} · 攻击指示器${s.crosshair.hideAttackIndicator ? "隐藏" : "显示"}`;
    case "glint":
      return `附魔流光 · ${s.glint.rainbow ? "动态彩虹" : s.glint.color}${s.glint.enabled ? "" : " · 未启用"}`;
    case "fishing":
      return `鱼竿线 · ${s.fishing.rainbow ? "动态彩虹" : s.fishing.color} · ${s.fishing.width.toFixed(1)}×${s.fishing.enabled ? "" : " · 未启用"}`;
    case "outline": {
      const enabled = s.outline.enabled || s.hud.rainbowOutline;
      const rainbow = s.outline.rainbow || s.hud.rainbowOutline;
      return `方块选框 · ${rainbow ? "动态彩虹" : s.outline.color} · ${s.outline.width.toFixed(1)}×${enabled ? "" : " · 未启用"}`;
    }
    case "hud":
      return `已启用 ${hudCount}/7 项 · 昵称底色 ${s.hudNameBg}`;
    case "item":
      return `${s.item.item?.chinese ?? "未选择物品"} · GUI ${s.item.guiScale.toFixed(2)}× · 手持 ${s.item.handScale.toFixed(2)}×${s.item.rename.trim() ? ` · 改名「${s.item.rename.trim()}」` : ""}`;
    case "cover":
      return `目标 ${s.cover.target} · ${s.cover.description.trim() || "无简介"}`;
  }
}

export function StudioPreview({ state }: { state: StudioPreviewState }) {
  const [tab, setTab] = useState<PreviewTab>("all");
  const reduce = Boolean(useReducedMotion());
  const activeLabel = PREVIEW_TABS.find((option) => option.value === tab)?.label ?? "全部";

  return (
    <Panel className="p-4 sm:p-5">
      <SectionHeader
        eyebrow="LIVE PREVIEW"
        title="实时游戏内预览"
        description="所有覆盖项在同一游戏视口中叠加显示；切换标签聚焦单项。"
        actions={
          <Badge tone="accent">
            <Dot tone="accent" pulse={!reduce} />
            实时
          </Badge>
        }
      />
      <div className="scroll-area mt-4 -mx-1 overflow-x-auto px-1 pb-1">
        <Segmented options={PREVIEW_TABS} value={tab} onChange={setTab} size="sm" className="w-max whitespace-nowrap" />
      </div>
      <div className="mt-3">
        <Scene state={state} tab={tab} />
      </div>
      <AnimatePresence mode="wait" initial={false}>
        <motion.div
          key={tab}
          initial={reduce ? false : { opacity: 0, y: 4 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: -4 }}
          transition={{ duration: reduce ? 0 : 0.18, ease: EASE }}
          className="mt-3 flex flex-wrap items-center justify-between gap-x-3 gap-y-1"
        >
          <div className="flex min-w-0 items-center gap-2">
            <Badge tone="accent">{activeLabel}</Badge>
            <span className="truncate text-[12px] text-muted">{summarize(state, tab)}</span>
          </div>
          <span className="flex flex-none items-center gap-1 text-[11px] text-faint">
            <Info size={11} />
            游戏内近似预览
          </span>
        </motion.div>
      </AnimatePresence>
    </Panel>
  );
}
