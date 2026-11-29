import { useEffect, useState } from "react";
import { Button, Field, Input, Modal, Segmented, Select } from "../../components/ui";
import { basename } from "../../lib/format";
import type { TargetInfo } from "../../lib/types";
import type { QueueItem } from "../../store/queue";

export type OverridePatch = Partial<QueueItem>;

type KeepChoice = "follow" | "keep" | "remove";

interface Draft {
  target: string;
  prefix: string;
  outputPath: string;
  keepCit: KeepChoice;
}

const EMPTY_DRAFT: Draft = { target: "", prefix: "", outputPath: "", keepCit: "follow" };

function draftFrom(item: QueueItem | null): Draft {
  if (!item) return EMPTY_DRAFT;
  return {
    target: item.target ?? "",
    prefix: item.prefix ?? "",
    outputPath: item.outputPath ?? "",
    keepCit: item.keepCit === true ? "keep" : item.keepCit === false ? "remove" : "follow",
  };
}

export function OverrideModal({
  open,
  item,
  targets,
  onClose,
  onConfirm,
}: {
  open: boolean;
  item: QueueItem | null;
  targets: TargetInfo[];
  onClose: () => void;
  onConfirm: (patch: OverridePatch) => void;
}) {
  const [draft, setDraft] = useState<Draft>(EMPTY_DRAFT);

  useEffect(() => {
    if (item) setDraft(draftFrom(item));
  }, [item?.id]);

  const confirm = () => {
    onConfirm({
      target: draft.target.trim() || null,
      prefix: draft.prefix.trim() || null,
      outputPath: draft.outputPath.trim() || null,
      keepCit: draft.keepCit === "keep" ? true : draft.keepCit === "remove" ? false : null,
    });
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={`参数覆盖 · ${item ? basename(item.filePath) : ""}`}
      description="留空的字段将跟随批量默认参数；此设置仅对当前资源包生效。"
      width={520}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            取消
          </Button>
          <Button variant="primary" onClick={confirm}>
            确定
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <Field label="目标版本" hint="留空跟随批量默认">
          <Select value={draft.target} onChange={(event) => setDraft((prev) => ({ ...prev, target: event.target.value }))}>
            <option value="">跟随批量默认</option>
            {targets.map((target) => (
              <option key={target.version} value={target.version}>
                {target.version} · format {target.packFormat}
              </option>
            ))}
          </Select>
        </Field>

        <Field label="命名空间前缀" hint="留空跟随批量默认">
          <Input
            value={draft.prefix}
            placeholder="例如 custom"
            onChange={(event) => setDraft((prev) => ({ ...prev, prefix: event.target.value }))}
          />
        </Field>

        <Field label="输出路径" hint="留空自动推导">
          <Input
            value={draft.outputPath}
            placeholder="留空则输出到批量目录或源包同目录"
            onChange={(event) => setDraft((prev) => ({ ...prev, outputPath: event.target.value }))}
          />
        </Field>

        <Field label="保留 optifine/cit" hint="留空跟随批量默认">
          <Segmented<KeepChoice>
            value={draft.keepCit}
            onChange={(keepCit) => setDraft((prev) => ({ ...prev, keepCit }))}
            options={[
              { value: "follow", label: "跟随批量" },
              { value: "keep", label: "保留" },
              { value: "remove", label: "删除" },
            ]}
          />
        </Field>
      </div>
    </Modal>
  );
}
