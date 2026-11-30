import { motion, useReducedMotion } from "motion/react";
import { EASE } from "../model";
import { Scene } from "./Scene";
import type { PreviewTab, StudioPreviewState } from "./types";

export function FeaturePreview({
  state,
  tab,
  title,
  detail,
}: {
  state: StudioPreviewState;
  tab: PreviewTab;
  title: string;
  detail?: string;
}) {
  const reduce = Boolean(useReducedMotion());
  return (
    <motion.div
      key={tab}
      initial={reduce ? false : { opacity: 0, y: 5 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: reduce ? 0 : 0.18, ease: EASE }}
      className="mt-4 grid min-w-0 grid-cols-1 items-center gap-3 sm:grid-cols-[minmax(0,1.15fr)_minmax(120px,0.85fr)]"
    >
      <Scene state={state} tab={tab} compact />
      <div className="min-w-0 sm:px-2">
        <div className="text-[12px] font-medium text-ink">{title}</div>
        <p className="mt-1 break-words text-[11px] leading-relaxed text-muted">
          {detail ?? "预览随当前设置更新"}
        </p>
      </div>
    </motion.div>
  );
}
