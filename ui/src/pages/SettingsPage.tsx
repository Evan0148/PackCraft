import { useEffect, useState } from "react";
import clsx from "clsx";
import { Check, Copy, FolderOpen, History, Save, Sparkles } from "lucide-react";
import { PageHeader } from "../components/PageHeader";
import { VersionPicker } from "../components/VersionPicker";
import { ChangelogModal } from "../components/ChangelogModal";
import {
  Badge,
  Button,
  Field,
  IconButton,
  Input,
  Panel,
  SectionHeader,
  Segmented,
  Spinner,
  Switch,
} from "../components/ui";
import { invoke, toJobFailure } from "../lib/bridge";
import { CHANGELOG } from "../lib/changelog";
import { normalizePath } from "../lib/format";
import type { AppInfo, Settings } from "../lib/types";
import { useApp } from "../store/app";
import { UpdateControls } from "./UpdateControls";

const THEME_OPTIONS: Array<{ value: Settings["theme"]; label: string }> = [
  { value: "", label: "跟随系统" },
  { value: "Light", label: "浅色" },
  { value: "Dark", label: "深色" },
];

const LOG_OPTIONS: Array<{ value: string; label: string }> = [
  { value: "Quiet", label: "Quiet" },
  { value: "Info", label: "Info" },
  { value: "Verbose", label: "Verbose" },
];

function MiniWindow({ bg, bar, line }: { bg: string; bar: string; line: string }) {
  return (
    <div className="flex h-full flex-col" style={{ background: bg }}>
      <div className="flex h-[13px] flex-none items-center gap-[3px] px-[5px]" style={{ background: bar }}>
        <span className="h-[3px] w-[3px] rounded-full" style={{ background: line }} />
        <span className="h-[3px] w-[3px] rounded-full" style={{ background: line }} />
      </div>
      <div className="flex flex-col gap-[4px] p-[6px]">
        <div className="h-[4px] w-[70%] rounded-full" style={{ background: line }} />
        <div className="h-[4px] w-[90%] rounded-full" style={{ background: line, opacity: 0.6 }} />
        <div className="h-[4px] w-[55%] rounded-full" style={{ background: line, opacity: 0.6 }} />
      </div>
    </div>
  );
}

function ThemeSwatch({ kind }: { kind: Settings["theme"] }) {
  return (
    <div className="relative h-[52px] w-[76px] overflow-hidden rounded-[7px] border border-line">
      {kind === "" ? (
        <div className="grid h-full grid-cols-2">
          <MiniWindow bg="#0b0d12" bar="#1a1e28" line="#2a3040" />
          <MiniWindow bg="#f4f6fa" bar="#e3e6ed" line="#c9d0dc" />
        </div>
      ) : kind === "Dark" ? (
        <MiniWindow bg="#0b0d12" bar="#1a1e28" line="#2a3040" />
      ) : (
        <MiniWindow bg="#f4f6fa" bar="#e3e6ed" line="#c9d0dc" />
      )}
    </div>
  );
}

export function SettingsPage({ onOpenOobe }: { onOpenOobe?: () => void }) {
  const settings = useApp((s) => s.settings);
  const targets = useApp((s) => s.targets);
  const patchSettings = useApp((s) => s.patchSettings);
  const persistSettings = useApp((s) => s.persistSettings);
  const applyTheme = useApp((s) => s.applyTheme);
  const toast = useApp((s) => s.toast);

  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [settingsPath, setSettingsPath] = useState("设置路径不可用");
  const [saving, setSaving] = useState(false);
  const [changelogOpen, setChangelogOpen] = useState(false);

  useEffect(() => {
    let alive = true;
    void (async () => {
      try {
        const info = await invoke<AppInfo>("get_app_info");
        if (!alive) return;
        setAppInfo(info);
        if (info.settingsPath) setSettingsPath(info.settingsPath);
      } catch {
        // Keep the fallback path text.
      }
    })();
    return () => {
      alive = false;
    };
  }, []);

  const browse = async () => {
    try {
      const path = await invoke<string>("pick_directory");
      if (path) patchSettings({ defaultOutputDirectory: path });
    } catch (err) {
      toast("error", "选择目录失败", toJobFailure(err).message);
    }
  };

  const save = async () => {
    setSaving(true);
    try {
      await persistSettings();
      toast("success", "设置已保存");
    } finally {
      setSaving(false);
    }
  };

  const copyPath = async () => {
    try {
      await navigator.clipboard.writeText(settingsPath);
      toast("success", "设置路径已复制");
    } catch (err) {
      toast("error", "复制失败", toJobFailure(err).message);
    }
  };

  return (
    <div className="flex flex-col gap-6">
      <PageHeader eyebrow="PREFERENCES" title="设置" description="外观、转换默认值与本地存储位置。" />

      <Panel className="p-5">
        <SectionHeader eyebrow="APPEARANCE" title="外观" description="主题切换会立即生效并写入本地配置。" />
        <div className="mt-4 grid gap-3 sm:grid-cols-3">
          {THEME_OPTIONS.map((option) => {
            const selected = settings.theme === option.value;
            return (
              <button
                key={option.label}
                type="button"
                onClick={() => applyTheme(option.value)}
                aria-pressed={selected}
                className={clsx(
                  "flex flex-col items-start gap-3 rounded-[14px] border p-3.5 text-left transition-all",
                  selected
                    ? "border-accent/50 bg-accent/5 ring-1 ring-accent/40"
                    : "border-line bg-surface hover:border-line-strong hover:bg-surface-2",
                )}
              >
                <ThemeSwatch kind={option.value} />
                <div className="flex w-full items-center justify-between gap-2">
                  <span className="text-[12.5px] font-medium text-ink">{option.label}</span>
                  {selected && <Check size={14} className="text-accent" />}
                </div>
              </button>
            );
          })}
        </div>
      </Panel>

      <Panel className="p-5">
        <SectionHeader eyebrow="DEFAULTS" title="转换默认值" description="作为转换与校验页的初始参数。" />
        <div className="mt-5 flex flex-col gap-5">
          <Field label="默认输出目录" hint="留空则输出到源包同目录">
            <div className="flex flex-wrap gap-2">
              <Input
                className="mono min-w-[240px] flex-1"
                value={settings.defaultOutputDirectory}
                onChange={(event) => patchSettings({ defaultOutputDirectory: event.target.value })}
                onBlur={() => patchSettings({ defaultOutputDirectory: normalizePath(settings.defaultOutputDirectory) })}
                placeholder="留空则输出到源包同目录"
              />
              <Button onClick={() => void browse()} className="flex-none">
                <FolderOpen size={14} />
                浏览…
              </Button>
            </div>
          </Field>

          <Field label="默认目标版本" hint="决定 pack_format 与 items / 着色器规则">
            <VersionPicker
              className="max-w-[340px]"
              value={settings.target}
              onChange={(target) => patchSettings({ target })}
              targets={targets}
            />
          </Field>

          <div className="rounded-[12px] border border-line bg-surface-2/40 p-3.5">
            <Switch
              checked={settings.keepOptifineCit}
              onChange={(keepOptifineCit) => patchSettings({ keepOptifineCit })}
              label="保留 optifine/cit 目录"
              description="关闭时会在转换后清理 OptiFine CIT 残留文件。"
            />
          </div>

          <Field label="日志级别" hint="Quiet 仅输出错误，Verbose 输出全部诊断">
            <Segmented
              options={LOG_OPTIONS}
              value={settings.logLevel}
              onChange={(logLevel) => patchSettings({ logLevel })}
            />
          </Field>

          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-line pt-4">
            <span className="text-[11.5px] text-faint">修改即时生效，点击保存写入本地配置。</span>
            <Button variant="primary" onClick={() => void save()} disabled={saving}>
              {saving ? <Spinner /> : <Save size={14} />}
              保存设置
            </Button>
          </div>
        </div>
      </Panel>

      <Panel className="p-5">
        <SectionHeader eyebrow="ABOUT" title="关于" />
        <div className="mt-4 flex flex-col gap-3">
          <div className="grid gap-2 sm:grid-cols-2">
            <div className="panel-flat flex items-center justify-between gap-3 px-3.5 py-2.5">
              <span className="text-[11.5px] text-muted">应用版本</span>
              <span className="num mono text-[12px] text-ink">{appInfo?.version ?? "—"}</span>
            </div>
            <div className="panel-flat flex items-center justify-between gap-3 px-3.5 py-2.5">
              <span className="text-[11.5px] text-muted">引擎版本</span>
              <span className="num mono text-[12px] text-ink">{appInfo?.version ?? "—"}</span>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Button onClick={() => setChangelogOpen(true)}>
              <History size={14} />
              更新日志
            </Button>
            {onOpenOobe && (
              <Button onClick={onOpenOobe}>
                <Sparkles size={14} />
                欢迎引导 (OOBE)
              </Button>
            )}
          </div>
          <UpdateControls />
          <div className="panel-flat flex items-center gap-2 px-3.5 py-2.5">
            <span className="flex-none text-[11.5px] text-muted">设置路径</span>
            <code className="mono min-w-0 flex-1 truncate text-[11.5px] text-ink" title={settingsPath}>
              {settingsPath}
            </code>
            <IconButton label="复制设置路径" onClick={() => void copyPath()}>
              <Copy size={13} />
            </IconButton>
          </div>
          <p className="text-[11.5px] leading-relaxed text-faint">
            同一输入与参数下，GUI 与 CLI 产出的 zip 字节一致。
          </p>
          <div className="flex flex-wrap gap-2">
            <Badge tone="neutral">Tauri 2</Badge>
            <Badge tone="accent">rpc-core</Badge>
            <Badge tone="violet">Rust</Badge>
          </div>
        </div>
      </Panel>

      <ChangelogModal
        open={changelogOpen}
        onClose={() => setChangelogOpen(false)}
        entries={CHANGELOG}
        currentVersion={appInfo?.version ?? null}
        mode="history"
      />
    </div>
  );
}
