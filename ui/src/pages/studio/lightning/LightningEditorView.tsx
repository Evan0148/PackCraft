import { useEffect, useRef, useState } from "react";
import clsx from "clsx";
import {
  Check,
  ChevronDown,
  Download,
  RotateCcw,
  Sparkles,
  Zap,
} from "lucide-react";
import { ColorField } from "../../../components/ColorField";
import {
  Badge,
  Button,
  Collapsible,
  Panel,
  Slider,
  Spinner,
  Switch,
} from "../../../components/ui";
import type { LightningCustomOptions } from "../../../lib/types";
import { LightningPreview } from "./LightningPreview";
import {
  LIGHTNING_PRESETS,
  LIGHTNING_SCHEMES,
  defaultLightningOptions,
  lightningPresetLabel,
  lightningSchemeLabel,
} from "./model";

function DropdownField<T extends string>({
  label,
  value,
  options,
  onChange,
  zClass = "z-20",
}: {
  label: string;
  value: T;
  options: Array<{ value: T; label: string; hint?: string; swatch?: string }>;
  onChange: (next: T) => void;
  zClass?: string;
}) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return undefined;
    const onPointerDown = (event: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(event.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        setOpen(false);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open]);

  const current = options.find((item) => item.value === value) ?? options[0];

  return (
    <div ref={rootRef} className={clsx("relative flex items-center justify-between gap-3", open && zClass)}>
      <span className="flex-none text-[12.5px] text-muted">{label}</span>
      <div className="relative w-[190px] max-w-[62%]">
        <button
          type="button"
          aria-haspopup="listbox"
          aria-expanded={open}
          onClick={() => setOpen((prev) => !prev)}
          className={clsx(
            "flex h-[34px] w-full items-center justify-between gap-2 rounded-[10px] border px-2.5 text-left text-[12px] font-medium transition-colors",
            open
              ? "border-accent/55 bg-surface text-ink shadow-[0_0_0_3px_var(--accent-ring)]"
              : "border-line bg-surface-2/70 text-ink hover:border-line-strong hover:bg-surface-2",
          )}
        >
          <span className="flex min-w-0 items-center gap-2">
            {current?.swatch && (
              <span
                className="h-3.5 w-3.5 flex-none rounded border border-white/20"
                style={{ background: current.swatch }}
              />
            )}
            <span className="truncate">{current?.label}</span>
          </span>
          <ChevronDown
            size={13}
            className={clsx(
              "flex-none text-muted transition-transform duration-200",
              open && "rotate-180 text-accent",
            )}
          />
        </button>

        {open && (
          <div
            role="listbox"
            className="panel-pop absolute right-0 top-[calc(100%+6px)] z-50 max-h-[260px] w-[220px] overflow-y-auto p-1"
          >
            {options.map((opt) => {
              const active = opt.value === value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  role="option"
                  aria-selected={active}
                  onClick={() => {
                    onChange(opt.value);
                    setOpen(false);
                  }}
                  className={clsx(
                    "flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left transition-colors",
                    active ? "bg-accent/12 text-ink" : "text-ink hover:bg-surface-2",
                  )}
                >
                  <span className="flex min-w-0 items-center gap-2">
                    {opt.swatch && (
                      <span
                        className="h-4 w-4 flex-none rounded border border-white/20"
                        style={{ background: opt.swatch }}
                      />
                    )}
                    <span className="min-w-0">
                      <span className="block truncate text-[12px] font-medium">{opt.label}</span>
                      {opt.hint && <span className="block truncate text-[10px] text-faint">{opt.hint}</span>}
                    </span>
                  </span>
                  {active && <Check size={12} className="flex-none text-accent" />}
                </button>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}

function GroupHeading({ children }: { children: string }) {
  return (
    <div className="mb-2.5 flex items-center gap-2 border-b border-line pb-1.5 text-[11px] font-semibold tracking-[0.12em] text-faint">
      {children}
    </div>
  );
}

export function LightningEditorView({
  options,
  onChange,
  enabled,
  onEnabledChange,
  target,
  busy,
  onExportStandalone,
  onBack,
}: {
  options: LightningCustomOptions;
  onChange: (next: LightningCustomOptions) => void;
  enabled: boolean;
  onEnabledChange: (next: boolean) => void;
  target: string;
  busy: boolean;
  onExportStandalone: () => void;
  onBack: () => void;
}) {
  const [advancedOpen, setAdvancedOpen] = useState(false);

  const patch = (partial: Partial<LightningCustomOptions>) => {
    onChange({ ...options, ...partial });
  };

  const applyPreset = (presetId: string) => {
    const preset = LIGHTNING_PRESETS.find((item) => item.id === presetId);
    if (!preset) return;
    patch({
      preset_id: preset.id,
      base_color_hex: preset.baseColor,
      star_color_hex: preset.starColor,
      ...(preset.patch ?? {}),
    });
  };

  const resetDefaults = () => {
    onChange(defaultLightningOptions());
  };

  const versionPre117 = /^1\.(?:[6-9]|1[0-6])(?:\.|$)/.test(target.trim());

  return (
    <div className="flex flex-col gap-4">
      {/* Top action summary bar */}
      <Panel glow className="flex flex-wrap items-center justify-between gap-4 px-5 py-3.5">
        <div className="flex min-w-0 items-center gap-3.5">
          <div className="flex h-10 w-10 flex-none items-center justify-center rounded-xl border border-accent/25 bg-accent/10 text-accent">
            <Zap size={18} />
          </div>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-[14.5px] font-semibold text-ink">
                {lightningSchemeLabel(options.scheme)}
              </span>
              <Badge tone={enabled ? "accent" : "neutral"}>
                {enabled ? "已加入覆盖包" : "未启用"}
              </Badge>
              <Badge tone="neutral">{lightningPresetLabel(options.preset_id)}</Badge>
            </div>
            <p className="mt-0.5 text-[11.5px] text-muted">
              生成原版 <code className="text-ink">rendertype_lightning</code> 核心着色器（1.17–26.4），无需额外模组。
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2.5">
          <Switch checked={enabled} onChange={onEnabledChange} label="启用" />
          <Button size="sm" variant="ghost" onClick={resetDefaults}>
            <RotateCcw size={13} />
            重置
          </Button>
          <Button size="sm" variant="secondary" disabled={busy} onClick={onExportStandalone}>
            {busy ? <Spinner size={13} /> : <Download size={13} />}
            单独导出
          </Button>
          <Button size="sm" variant="primary" onClick={onBack}>
            完成并返回
          </Button>
        </div>
      </Panel>

      {versionPre117 && (
        <div className="rounded-xl border border-warn/25 bg-warn/10 px-4 py-2.5 text-[12px] leading-relaxed text-warn">
          当前目标版本 <b>{target}</b> 早于 1.17，原版资源包不支持自定义闪电核心着色器；导出时仅保存参数至{" "}
          <code>rpc/lightning.json</code> 供后续升级使用。
        </div>
      )}

      {/* Main split workbench: Live Preview + Reference Control Inspector */}
      <div className="grid grid-cols-1 gap-5 @min-[960px]:grid-cols-[minmax(0,1.25fr)_minmax(340px,410px)]">
        <div className="flex min-w-0 flex-col gap-3 @min-[960px]:sticky @min-[960px]:top-4 @min-[960px]:self-start">
          <LightningPreview options={options} target={target} />
          <div className="flex flex-wrap items-center justify-between gap-2 px-1 text-[11.5px] text-faint">
            <span>左键拖拽自由旋转 3D 视角 · 滚轮缩放 · 点击「闪一下」重新触发落雷</span>
            <span className="inline-flex items-center gap-1">
              <Sparkles size={11} className="text-accent" />
              目标管线 {target}
            </span>
          </div>
        </div>

        <Panel className="flex min-w-0 flex-col gap-5 p-5">
          <div>
            <div className="text-[15px] font-semibold tracking-[-0.01em] text-ink">
              无尽贪婪 · 星空闪电调参器
            </div>
            <div className="mt-0.5 text-[11.5px] text-faint">
              JAVA 1.17–26.4 本地出包（参数实时同步着色器）
            </div>
          </div>

          {/* 模板 */}
          <section className="relative z-30 flex flex-col gap-2.5">
            <GroupHeading>模板</GroupHeading>
            <DropdownField
              label="特效方案"
              value={options.scheme}
              options={LIGHTNING_SCHEMES.map((item) => ({
                value: item.value,
                label: item.label,
                hint: item.hint,
              }))}
              onChange={(scheme) => patch({ scheme })}
              zClass="z-40"
            />
            <DropdownField
              label="配色预设"
              value={options.preset_id ?? "avaritia"}
              options={LIGHTNING_PRESETS.map((item) => ({
                value: item.id,
                label: item.label,
                swatch: item.swatch,
              }))}
              onChange={applyPreset}
              zClass="z-30"
            />
            <div className="pt-1">
              <div className="mb-1.5 flex items-center justify-between text-[11px] text-faint">
                <span>快捷色卡</span>
                <span>{LIGHTNING_PRESETS.length} 款预设</span>
              </div>
              <div className="grid grid-cols-6 gap-1.5">
                {LIGHTNING_PRESETS.map((preset) => {
                  const active = options.preset_id === preset.id;
                  return (
                    <button
                      key={preset.id}
                      type="button"
                      title={preset.label}
                      aria-label={preset.label}
                      onClick={() => applyPreset(preset.id)}
                      className={clsx(
                        "h-6 w-full rounded-md border transition-transform hover:scale-105 active:scale-95",
                        active
                          ? "border-accent ring-2 ring-accent/35"
                          : "border-white/15 hover:border-line-strong",
                      )}
                      style={{ background: preset.swatch }}
                    />
                  );
                })}
              </div>
            </div>
          </section>

          {/* 基础 */}
          <section className="relative z-10 flex flex-col gap-3">
            <GroupHeading>基础</GroupHeading>
            <Slider
              label="亮度"
              value={options.brightness}
              onChange={(brightness) => patch({ brightness })}
              min={0.2}
              max={2.5}
              step={0.05}
              format={(v) => v.toFixed(2)}
            />
            <Slider
              label="底色亮度"
              value={options.base_brightness}
              onChange={(base_brightness) => patch({ base_brightness })}
              min={0}
              max={1.5}
              step={0.05}
              format={(v) => v.toFixed(2)}
            />
            <Slider
              label="星点稀疏度"
              value={options.star_sparsity}
              onChange={(star_sparsity) => patch({ star_sparsity })}
              min={40}
              max={500}
              step={10}
              format={(v) => String(Math.round(v))}
            />
            <Slider
              label="星点尺度"
              value={options.star_scale}
              onChange={(star_scale) => patch({ star_scale })}
              min={0.4}
              max={2.5}
              step={0.1}
              format={(v) => v.toFixed(1)}
            />
            <div className="flex items-center justify-between gap-3 pt-0.5">
              <span className="text-[12px] text-muted">底色色调</span>
              <ColorField
                value={options.base_color_hex}
                onChange={(base_color_hex) => patch({ base_color_hex, preset_id: null })}
              />
            </div>
            <div className="flex items-center justify-between gap-3">
              <span className="text-[12px] text-muted">星星颜色</span>
              <ColorField
                value={options.star_color_hex}
                onChange={(star_color_hex) => patch({ star_color_hex, preset_id: null })}
              />
            </div>
            <Switch
              checked={options.brighten_day_stars}
              onChange={(brighten_day_stars) => patch({ brighten_day_stars })}
              label="改善白天星点偏暗"
            />
          </section>

          {/* 背景呼吸变色 */}
          <section className="relative z-10 flex flex-col gap-3">
            <GroupHeading>背景呼吸变色</GroupHeading>
            <Switch
              checked={options.breathing_enabled}
              onChange={(breathing_enabled) => patch({ breathing_enabled })}
              label="呼吸开关"
            />
            <Slider
              label="呼吸速度"
              value={options.breathing_speed}
              onChange={(breathing_speed) => patch({ breathing_speed })}
              min={0.2}
              max={6}
              step={0.1}
              disabled={!options.breathing_enabled}
              format={(v) => v.toFixed(2)}
            />
            <Slider
              label="呼吸幅度"
              value={options.breathing_amplitude}
              onChange={(breathing_amplitude) => patch({ breathing_amplitude })}
              min={0}
              max={1}
              step={0.05}
              disabled={!options.breathing_enabled}
              format={(v) => v.toFixed(2)}
            />
          </section>

          {/* 透明度 */}
          <section className="relative z-10 flex flex-col gap-3">
            <GroupHeading>透明度</GroupHeading>
            <Switch
              checked={options.translucent}
              onChange={(translucent) => patch({ translucent })}
              label="半透明模式"
            />
            <Slider
              label="底色保留"
              value={options.base_opacity}
              onChange={(base_opacity) => patch({ base_opacity })}
              min={0}
              max={1}
              step={0.05}
              disabled={!options.translucent}
              format={(v) => v.toFixed(2)}
            />
            <Slider
              label="整体强度"
              value={options.overall_intensity}
              onChange={(overall_intensity) => patch({ overall_intensity })}
              min={0.5}
              max={5}
              step={0.1}
              format={(v) => v.toFixed(1)}
            />
          </section>

          {/* 视差 */}
          <section className="relative z-10 flex flex-col gap-3">
            <GroupHeading>视差</GroupHeading>
            <Switch
              checked={options.parallax_enabled}
              onChange={(parallax_enabled) => patch({ parallax_enabled })}
              label="开启视差"
            />
            <Slider
              label="视差强度"
              value={options.parallax_strength}
              onChange={(parallax_strength) => patch({ parallax_strength })}
              min={0}
              max={1}
              step={0.05}
              disabled={!options.parallax_enabled}
              format={(v) => v.toFixed(2)}
            />
            <Slider
              label="俯仰阻尼"
              value={options.pitch_damping}
              onChange={(pitch_damping) => patch({ pitch_damping })}
              min={0}
              max={1}
              step={0.05}
              disabled={!options.parallax_enabled}
              format={(v) => v.toFixed(2)}
            />
          </section>

          {/* 高级 */}
          <section className="relative z-10">
            <button
              type="button"
              onClick={() => setAdvancedOpen((prev) => !prev)}
              className="flex w-full items-center justify-between border-b border-line pb-1.5 text-[11px] font-semibold tracking-[0.12em] text-faint transition-colors hover:text-ink"
            >
              <span>高级（着色器扩展）</span>
              <ChevronDown
                size={14}
                className={clsx("transition-transform duration-200", advancedOpen && "rotate-180")}
              />
            </button>
            <Collapsible open={advancedOpen}>
              <div className="flex flex-col gap-3 pt-3">
                <Slider
                  label="星层数量"
                  value={options.layers}
                  onChange={(layers) => patch({ layers: Math.round(layers) })}
                  min={1}
                  max={4}
                  step={1}
                  format={(v) => `${Math.round(v)} 层`}
                />
                <Slider
                  label="时间流速倍率"
                  value={options.time_scale}
                  onChange={(time_scale) => patch({ time_scale })}
                  min={0.1}
                  max={3}
                  step={0.05}
                  format={(v) => `${v.toFixed(2)}×`}
                />
                <Slider
                  label="边缘光晕"
                  value={options.edge_glow}
                  onChange={(edge_glow) => patch({ edge_glow })}
                  min={0}
                  max={1.5}
                  step={0.05}
                  format={(v) => v.toFixed(2)}
                />
                <Slider
                  label="闪烁强度"
                  value={options.twinkle_strength}
                  onChange={(twinkle_strength) => patch({ twinkle_strength })}
                  min={0}
                  max={1}
                  step={0.05}
                  format={(v) => v.toFixed(2)}
                />
                <Slider
                  label="雾效衰减保留"
                  value={options.fog_influence}
                  onChange={(fog_influence) => patch({ fog_influence })}
                  min={0}
                  max={1}
                  step={0.05}
                  format={(v) => v.toFixed(2)}
                />
              </div>
            </Collapsible>
          </section>
        </Panel>
      </div>
    </div>
  );
}
