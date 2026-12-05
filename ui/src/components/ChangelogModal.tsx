import { Sparkles } from "lucide-react";
import type { ChangelogEntry } from "../lib/changelog";
import { Badge, Button, Modal } from "./ui";

export function ChangelogModal({
  open,
  onClose,
  entries,
  currentVersion,
  mode = "update",
}: {
  open: boolean;
  onClose: () => void;
  entries: ChangelogEntry[];
  currentVersion?: string | null;
  mode?: "update" | "history";
}) {
  const latest = entries[0]?.version;
  const updating = mode === "update";

  return (
    <Modal
      open={open}
      onClose={onClose}
      width={620}
      title={
        <span className="flex items-center gap-2">
          <Sparkles size={16} className="text-accent" />
          {updating ? "本次更新" : "更新日志"}
        </span>
      }
      description={
        updating
          ? `PackCraft${currentVersion ? ` v${currentVersion}` : ""} 已更新，下面是这次带来的变化。`
          : "PackCraft 的版本更新记录。"
      }
      footer={
        <Button variant="primary" onClick={onClose}>
          {updating ? "开始使用" : "关闭"}
        </Button>
      }
    >
      {entries.length === 0 ? (
        <p className="py-4 text-[12px] text-muted">暂无更新记录。</p>
      ) : (
        <div className="flex flex-col gap-3">
          {entries.map((entry) => (
            <section
              key={entry.version}
              className="rounded-[12px] border border-line bg-surface-2/40 p-4"
            >
              <div className="flex flex-wrap items-center gap-2">
                <Badge tone="accent">v{entry.version}</Badge>
                {updating && entry.version === latest && <Badge tone="violet">NEW</Badge>}
                <span className="ml-auto text-[11px] text-faint">{entry.date}</span>
              </div>
              <h4 className="mt-2.5 text-[13px] font-semibold text-ink">{entry.title}</h4>
              <ul className="mt-2 flex flex-col gap-1.5">
                {entry.changes.map((change) => (
                  <li key={change} className="flex gap-2 text-[12px] leading-relaxed text-muted">
                    <span className="mt-[7px] h-1 w-1 flex-none rounded-full bg-accent" />
                    <span>{change}</span>
                  </li>
                ))}
              </ul>
            </section>
          ))}
        </div>
      )}
    </Modal>
  );
}
