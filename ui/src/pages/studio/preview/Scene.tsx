import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { EASE } from "../model";
import { GameScene } from "./GameScene";
import { CoverView } from "./parts";
import type { PreviewTab, StudioPreviewState } from "./types";

export function Scene({ state, tab, compact = false }: { state: StudioPreviewState; tab: PreviewTab; compact?: boolean }) {
  const reduce = Boolean(useReducedMotion());
  return (
    <div className={compact ? "relative aspect-video w-full overflow-hidden rounded-xl border border-white/10 bg-[#080b12] shadow-[inset_0_0_50px_rgba(0,0,0,0.55)]" : "relative mx-auto aspect-video w-full max-w-[860px] overflow-hidden rounded-2xl border border-white/10 bg-[#080b12] shadow-[inset_0_0_90px_rgba(0,0,0,0.65)]"}>
      <AnimatePresence mode="sync" initial={false}>
        <motion.div
          key={tab}
          className="absolute inset-0"
          initial={reduce ? false : { opacity: 0, y: 6 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: -6 }}
          transition={{ duration: reduce ? 0 : 0.2, ease: EASE }}
        >
          {tab === "cover" ? <CoverView state={state} compact={compact} /> : <GameScene state={state} tab={tab} compact={compact} />}
        </motion.div>
      </AnimatePresence>
    </div>
  );
}
