import { useEffect, useMemo, useRef, useState } from "react";
import JSZip from "jszip";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { FileAudio, FolderOpen, Music2, Trash2, Upload } from "lucide-react";
import { PageHeader } from "../components/PageHeader";
import { VersionPicker } from "../components/VersionPicker";
import {
  Badge,
  Button,
  EmptyState,
  Field,
  Input,
  Panel,
  SectionHeader,
  Spinner,
} from "../components/ui";
import { invoke, toJobFailure } from "../lib/bridge";
import { formatBytes, stripExtension, uid } from "../lib/format";
import { SOUND_EVENTS } from "../lib/sound/events";
import { isMinecraftOgg, soundFfmpeg, type FfmpegStatus } from "../lib/sound/ffmpeg";
import { translateSoundEventKeyZh } from "../lib/sound/translate";
import { useApp } from "../store/app";

type FileState = "pending" | "converting" | "ready" | "error";

interface SoundFile {
  id: string;
  file: File;
  name: string;
  event: string;
  state: FileState;
  ogg?: Blob;
  error?: string;
}

function sanitizeName(value: string): string {
  return (
    value
      .toLowerCase()
      .replace(/[^a-z0-9_-]+/g, "_")
      .replace(/^_+|_+$/g, "")
      .slice(0, 64) || "sound"
  );
}

function sanitizeKey(value: string): string {
  return value
    .toLowerCase()
    .replace(/[^a-z0-9_/.-]+/g, "_")
    .replace(/^_+|_+$/g, "")
    .slice(0, 64);
}

function blobToBase64(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const result = String(reader.result ?? "");
      resolve(result.includes(",") ? result.split(",")[1] : result);
    };
    reader.onerror = () => reject(reader.error ?? new Error("读取文件失败"));
    reader.readAsDataURL(blob);
  });
}

export function SoundPackPage() {
  const targets = useApp((s) => s.targets);
  const settings = useApp((s) => s.settings);
  const toast = useApp((s) => s.toast);

  const [files, setFiles] = useState<SoundFile[]>([]);
  const [mainKey, setMainKey] = useState("custom");
  const [packName, setPackName] = useState("我的音效包");
  const [description, setDescription] = useState("");
  const [target, setTarget] = useState(settings.target || "1.21.11");
  const [outputPath, setOutputPath] = useState("");
  const [busy, setBusy] = useState(false);
  const [overall, setOverall] = useState(0);
  const [statusText, setStatusText] = useState("");
  const [result, setResult] = useState<string | null>(null);
  const [ffmpegStatus, setFfmpegStatus] = useState<FfmpegStatus>(soundFfmpeg.getStatus());
  const inputRef = useRef<HTMLInputElement>(null);
  const reduce = Boolean(useReducedMotion());

  useEffect(() => soundFfmpeg.onStatus(setFfmpegStatus), []);

  const eventOptions = useMemo(
    () => SOUND_EVENTS.map((key) => ({ key, label: translateSoundEventKeyZh(key) })),
    [],
  );
  const vanillaEvents = useMemo(() => new Set(SOUND_EVENTS), []);

  const addFiles = (incoming: FileList | File[]) => {
    const list = Array.from(incoming);
    const audio = list.filter(
      (file) =>
        file.type.startsWith("audio/") ||
        /\.(ogg|mp3|wav|flac|m4a|aac|opus|wma)$/i.test(file.name),
    );
    if (!audio.length) {
      toast("error", "没有音频文件", "支持 mp3 / wav / flac / m4a / ogg 等格式。");
      return;
    }
    setFiles((prev) => {
      const used = new Set(prev.map((item) => item.name));
      const added = audio.map((file) => {
        let name = sanitizeName(stripExtension(file.name));
        if (used.has(name)) {
          let index = 2;
          while (used.has(`${name}_${index}`)) index += 1;
          name = `${name}_${index}`;
        }
        used.add(name);
        return {
          id: uid(),
          file,
          name,
          event: `custom.${name}`,
          state: "pending" as FileState,
        };
      });
      return [...prev, ...added];
    });
    setResult(null);
  };

  const update = (id: string, patch: Partial<SoundFile>) => {
    setFiles((prev) => prev.map((item) => (item.id === id ? { ...item, ...patch } : item)));
  };

  const remove = (id: string) => {
    setFiles((prev) => prev.filter((item) => item.id !== id));
  };

  const pickOutput = async () => {
    try {
      const path = await invoke<string | null>("pick_save_path", {
        defaultName: `${sanitizeName(packName) || "sound-pack"}.zip`,
        extension: "zip",
      });
      if (path) setOutputPath(path);
    } catch {
      // 用户取消保存时保持原值
    }
  };

  const generate = async () => {
    if (!files.length) {
      toast("error", "没有音频文件", "先导入至少一个音频文件。");
      return;
    }
    const missing = files.find((item) => !item.event.trim());
    if (missing) {
      toast("error", "未分配声音事件", `${missing.file.name} 还没有声音事件。`);
      return;
    }
    const key = sanitizeKey(mainKey) || "custom";
    setBusy(true);
    setResult(null);
    setOverall(0);
    setStatusText("准备处理…");
    try {
      const ready: Array<{ item: SoundFile; ogg: Blob }> = [];
      for (let index = 0; index < files.length; index += 1) {
        const item = files[index];
        setStatusText(`处理 ${index + 1}/${files.length}：${item.file.name}`);
        setOverall(Math.round((index / files.length) * 92));
        try {
          if (await isMinecraftOgg(item.file)) {
            update(item.id, { state: "ready", ogg: item.file, error: undefined });
            ready.push({ item, ogg: item.file });
          } else {
            update(item.id, { state: "converting", error: undefined });
            const ogg = await soundFfmpeg.toOgg(item.file);
            update(item.id, { state: "ready", ogg });
            ready.push({ item, ogg });
          }
        } catch (err) {
          const message = toJobFailure(err).message;
          update(item.id, { state: "error", error: message });
          throw new Error(`${item.file.name}：${message}`);
        }
      }

      setOverall(95);
      setStatusText("生成 sounds.json 与 pack.mcmeta…");
      const soundsJson: Record<string, unknown> = {};
      for (const { item } of ready) {
        const eventKey = item.event.trim();
        const entry =
          (soundsJson[eventKey] as
            | { replace?: boolean; sounds?: Array<{ name: string; stream?: boolean }> }
            | undefined) ?? {};
        const sounds = Array.isArray(entry.sounds) ? entry.sounds : [];
        sounds.push({ name: `${key}/${item.name}`, stream: true });
        soundsJson[eventKey] = {
          ...(vanillaEvents.has(eventKey) ? { replace: true } : {}),
          sounds,
        };
      }

      const targetInfo = targets.find((info) => info.version === target);
      const format = targetInfo?.packFormat ?? 15;
      const desc = description.trim() || packName.trim() || "Sound Pack";
      const pack =
        format >= 65
          ? { pack_format: format, min_format: [format, 0], max_format: [format, 0], description: desc }
          : { pack_format: format, description: desc };

      const zip = new JSZip();
      zip.file("pack.mcmeta", JSON.stringify({ pack }, null, 2));
      zip.file("assets/minecraft/sounds.json", JSON.stringify(soundsJson, null, 2));
      for (const { item, ogg } of ready) {
        zip.file(`assets/minecraft/sounds/${key}/${item.name}.ogg`, ogg);
      }
      const blob = await zip.generateAsync({ type: "blob" });

      let path = outputPath.trim();
      if (!path) {
        const picked = await invoke<string | null>("pick_save_path", {
          defaultName: `${sanitizeName(packName) || "sound-pack"}.zip`,
          extension: "zip",
        });
        if (!picked) {
          setBusy(false);
          setStatusText("");
          setOverall(0);
          return;
        }
        path = picked;
        setOutputPath(path);
      }
      if (!path.toLowerCase().endsWith(".zip")) path = `${path}.zip`;
      const dataBase64 = await blobToBase64(blob);
      await invoke("save_binary_file", { path, dataBase64 });
      setOverall(100);
      setStatusText("完成");
      setResult(path);
      toast("success", "音效包已生成", path);
    } catch (err) {
      toast("error", "生成失败", toJobFailure(err).message);
      setStatusText("");
    } finally {
      setBusy(false);
    }
  };

  const readyCount = files.filter((item) => item.state === "ready").length;

  return (
    <div className="flex flex-col gap-5">
      <PageHeader
        eyebrow="SOUND PACK"
        title="音效包工坊"
        description="导入音频，自动转成 Minecraft 可用的 OGG Vorbis，分配原版声音事件或自定义事件，打包成 Java 音效资源包。"
        meta={
          <>
            <Badge tone="accent">OGG Vorbis · 44.1kHz</Badge>
            {files.length > 0 && (
              <Badge tone="neutral">
                {files.length} 个文件 · {readyCount} 个就绪
              </Badge>
            )}
          </>
        }
        actions={
          <Button variant="primary" onClick={() => void generate()} disabled={busy || !files.length}>
            {busy ? <Spinner size={15} /> : <Music2 size={15} />}
            {busy ? "生成中…" : "生成音效包"}
          </Button>
        }
      />

      <div className="grid gap-5 @min-[980px]:grid-cols-[minmax(0,1fr)_minmax(0,360px)]">
        <div className="flex min-w-0 flex-col gap-5">
          <Panel className="p-5">
            <SectionHeader
              eyebrow="AUDIO"
              title="音频文件"
              description="拖入 mp3 / wav / flac / m4a，或直接放 OGG（已符合规格会跳过转码）。"
              actions={
                <Button size="sm" variant="secondary" onClick={() => inputRef.current?.click()}>
                  <Upload size={13} />
                  选择文件
                </Button>
              }
            />
            <input
              ref={inputRef}
              type="file"
              accept="audio/*,.ogg,.mp3,.wav,.flac,.m4a,.aac,.opus"
              multiple
              className="hidden"
              onChange={(event) => {
                if (event.target.files) addFiles(event.target.files);
                event.target.value = "";
              }}
            />
            <div
              role="button"
              tabIndex={0}
              onClick={() => inputRef.current?.click()}
              onKeyDown={(event) => {
                if (event.key === "Enter" || event.key === " ") inputRef.current?.click();
              }}
              onDragOver={(event) => event.preventDefault()}
              onDrop={(event) => {
                event.preventDefault();
                if (event.dataTransfer.files) addFiles(event.dataTransfer.files);
              }}
              className="mt-4 flex cursor-pointer flex-col items-center justify-center gap-2 rounded-2xl border border-dashed border-line bg-surface-2/20 px-6 py-9 text-center transition-colors hover:border-accent/40 hover:bg-surface-2/40"
            >
              <Upload size={22} className="text-faint" />
              <span className="text-[12.5px] font-medium text-ink">拖入音频文件，或点击选择</span>
              <span className="text-[11px] text-faint">多个文件可一次导入；转码在本地完成</span>
            </div>

            <div className={`flex flex-col gap-2${files.length > 0 ? " mt-4" : ""}`}>
              <AnimatePresence initial={false}>
                  {files.map((item) => (
                    <motion.div
                      key={item.id}
                      layout
                      initial={reduce ? false : { opacity: 0, y: 6 }}
                      animate={{ opacity: 1, y: 0 }}
                      exit={reduce ? { opacity: 0 } : { opacity: 0, x: 8 }}
                      transition={{ duration: reduce ? 0.12 : 0.18, ease: [0.22, 1, 0.36, 1] }}
                      className="flex flex-wrap items-center gap-3 rounded-xl border border-line bg-surface-2/25 px-3 py-2.5"
                    >
                    <FileAudio size={15} className="flex-none text-accent" />
                    <div className="min-w-[140px] flex-1">
                      <div className="truncate text-[12.5px] font-medium text-ink">{item.file.name}</div>
                      <div className="text-[10.5px] text-faint">
                        {formatBytes(item.file.size)} ·{" "}
                        {item.state === "ready"
                          ? "就绪"
                          : item.state === "converting"
                            ? "转换中…"
                            : item.state === "error"
                              ? item.error ?? "失败"
                              : "待处理"}
                      </div>
                    </div>
                    <Input
                      list="sound-event-list"
                      value={item.event}
                      onChange={(event) => update(item.id, { event: event.target.value })}
                      placeholder="声音事件，如 block.stone.break"
                      className="w-[260px] text-[12px]"
                    />
                    <motion.span
                      key={item.state}
                      initial={reduce ? false : { opacity: 0, scale: 0.96 }}
                      animate={{ opacity: 1, scale: 1 }}
                      transition={{ duration: 0.14, ease: [0.22, 1, 0.36, 1] }}
                      className="inline-flex"
                    >
                      <Badge
                        tone={
                          item.state === "ready"
                            ? "success"
                            : item.state === "error"
                              ? "danger"
                              : item.state === "converting"
                                ? "accent"
                                : "neutral"
                        }
                      >
                        {item.state === "ready"
                          ? "OGG"
                          : item.state === "error"
                            ? "失败"
                            : item.state === "converting"
                              ? "转码"
                              : "待处理"}
                      </Badge>
                    </motion.span>
                    <button
                      type="button"
                      onClick={() => remove(item.id)}
                      disabled={busy}
                      className="pressable flex h-7 w-7 flex-none items-center justify-center rounded-lg text-faint hover:bg-danger/10 hover:text-danger disabled:opacity-40"
                      aria-label="移除"
                    >
                      <Trash2 size={14} />
                    </button>
                  </motion.div>
                ))}
              </AnimatePresence>
            </div>

            {files.length === 0 && (
              <EmptyState
                icon={<FileAudio size={22} />}
                title="还没有音频"
                description="导入音频后，每一行可以搜索并分配原版声音事件，或保留默认的 custom.<文件名> 自定义事件。"
                className="mt-4"
              />
            )}
          </Panel>
        </div>

        <div className="flex min-w-0 flex-col gap-5">
          <Panel className="p-5">
            <SectionHeader
              eyebrow="PACK"
              title="包设置"
              description="生成 pack.mcmeta、sounds.json 与 OGG 文件。"
            />
            <div className="mt-4 flex flex-col gap-4">
              <Field label="主 Key" hint="assets/minecraft/sounds/<key>/">
                <Input
                  value={mainKey}
                  onChange={(event) => setMainKey(event.target.value)}
                  placeholder="custom"
                />
              </Field>
              <Field label="包名">
                <Input value={packName} onChange={(event) => setPackName(event.target.value)} />
              </Field>
              <Field label="简介" hint="支持 § 颜色码">
                <Input
                  value={description}
                  onChange={(event) => setDescription(event.target.value)}
                  placeholder="留空使用包名"
                />
              </Field>
              <Field label="目标版本" hint="决定 pack_format">
                <VersionPicker value={target} onChange={setTarget} targets={targets} />
              </Field>
              <Field label="输出 zip" hint="留空则在生成时选择">
                <div className="flex gap-2">
                  <Input
                    value={outputPath}
                    onChange={(event) => setOutputPath(event.target.value)}
                    placeholder="选择输出路径"
                    className="mono text-[11.5px]"
                  />
                  <Button variant="secondary" className="flex-none" onClick={() => void pickOutput()}>
                    <FolderOpen size={13} />
                  </Button>
                </div>
              </Field>

              <Button
                variant="primary"
                onClick={() => void generate()}
                disabled={busy || files.length === 0}
              >
                {busy ? <Spinner size={14} /> : <Music2 size={14} />}
                {busy ? "生成中…" : "生成音效包"}
              </Button>

              {busy && (
                <div className="flex flex-col gap-1.5">
                  <div className="h-1.5 overflow-hidden rounded-full bg-surface-2">
                    <div
                      className="h-full rounded-full bg-accent transition-[width] duration-300"
                      style={{ width: `${overall}%` }}
                    />
                  </div>
                  <span className="text-[11px] text-faint">{statusText}</span>
                </div>
              )}

              {ffmpegStatus === "loading" && (
                <div className="rounded-lg border border-line bg-surface-2/30 px-3 py-2 text-[11px] leading-relaxed text-muted">
                  正在从 CDN 加载 FFmpeg 核心（约 31MB），首次转换需要联网，之后会使用浏览器缓存。已符合规格的 OGG 会跳过转码。
                </div>
              )}
              {ffmpegStatus === "error" && (
                <div className="rounded-lg border border-danger/25 bg-danger/10 px-3 py-2 text-[11px] text-danger">
                  FFmpeg 核心加载失败，请检查网络后重试；也可以直接导入 OGG 文件跳过转码。
                </div>
              )}

              {result && (
                <button
                  type="button"
                  onClick={() => void invoke("reveal_path", { path: result })}
                  className="rounded-xl border border-ok/25 bg-ok/10 px-3 py-2.5 text-left transition-colors hover:bg-ok/15"
                >
                  <div className="text-[12px] font-medium text-ok">音效包已生成</div>
                  <div className="mt-0.5 truncate text-[11px] text-muted">{result}</div>
                </button>
              )}

              <p className="text-[10.5px] leading-relaxed text-faint">
                音效包流程参考 MC SoundsGen（MIT）；音频转码在本地完成，不会上传。
              </p>
            </div>
          </Panel>
        </div>
      </div>

      <datalist id="sound-event-list">
        {eventOptions.map((option) => (
          <option key={option.key} value={option.key}>
            {option.label}
          </option>
        ))}
      </datalist>
    </div>
  );
}
