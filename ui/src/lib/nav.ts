export type PageKey = "convert" | "studio" | "queue" | "verify" | "report" | "settings" | "split" | "sound";

export const PAGES: Array<{ key: PageKey; label: string; hint: string; shortcut: string }> = [
  { key: "convert", label: "转换", hint: "迁移单个资源包", shortcut: "1" },
  { key: "studio", label: "覆盖包工坊", hint: "PVP 准星与 HUD", shortcut: "2" },
  { key: "queue", label: "批量转换", hint: "可并行处理多个包", shortcut: "3" },
  { key: "verify", label: "校验", hint: "按目标规范检查", shortcut: "4" },
  { key: "report", label: "报告", hint: "最近一次结果", shortcut: "5" },
  { key: "settings", label: "设置", hint: "外观与默认值", shortcut: "6" },
  { key: "split", label: "分离覆盖包", hint: "多合一 → 单一覆盖包", shortcut: "7" },
  { key: "sound", label: "音效包工坊", hint: "OGG 音效包生成", shortcut: "8" },
];

export function navigate(page: PageKey): void {
  window.dispatchEvent(new CustomEvent<PageKey>("rpc-navigate", { detail: page }));
}


