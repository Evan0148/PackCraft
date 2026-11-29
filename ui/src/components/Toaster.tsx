import { AnimatePresence, motion } from "motion/react";
import { AlertTriangle, CheckCircle2, Info, X } from "lucide-react";
import clsx from "clsx";
import { useApp } from "../store/app";

const TONE = {
  success: { icon: CheckCircle2, className: "text-accent", ring: "border-accent/25" },
  error: { icon: AlertTriangle, className: "text-danger", ring: "border-danger/30" },
  info: { icon: Info, className: "text-accent-2", ring: "border-accent-2/25" },
} as const;

export function Toaster() {
  const toasts = useApp((s) => s.toasts);
  const dismiss = useApp((s) => s.dismiss);

  return (
    <div className="pointer-events-none fixed bottom-4 right-4 z-[80] flex w-[340px] flex-col gap-2">
      <AnimatePresence initial={false}>
        {toasts.map((toast) => {
          const tone = TONE[toast.tone];
          const Icon = tone.icon;
          return (
            <motion.div
              key={toast.id}
              layout
              initial={{ opacity: 0, y: 16, scale: 0.97 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, x: 24, scale: 0.98 }}
              transition={{ type: "spring", stiffness: 420, damping: 32 }}
              className={clsx("panel-pop pointer-events-auto flex items-start gap-3 p-3.5", tone.ring)}
            >
              <Icon size={16} className={clsx("mt-0.5 flex-none", tone.className)} />
              <div className="min-w-0 flex-1">
                <div className="text-[12.5px] font-semibold text-ink">{toast.title}</div>
                {toast.description && (
                  <div className="mt-0.5 break-words text-[11.5px] leading-relaxed text-muted">{toast.description}</div>
                )}
              </div>
              <button
                type="button"
                aria-label="关闭通知"
                className="rounded-md p-0.5 text-faint transition-colors hover:text-ink"
                onClick={() => dismiss(toast.id)}
              >
                <X size={13} />
              </button>
            </motion.div>
          );
        })}
      </AnimatePresence>
    </div>
  );
}
