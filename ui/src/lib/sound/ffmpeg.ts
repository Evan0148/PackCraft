import { FFmpeg } from "@ffmpeg/ffmpeg";
import { fetchFile, toBlobURL } from "@ffmpeg/util";

const CDN_BASES = [
  "https://unpkg.com/@ffmpeg/core@0.12.10/dist/esm",
  "https://cdn.jsdelivr.net/npm/@ffmpeg/core@0.12.10/dist/esm",
];

export type FfmpegStatus = "idle" | "loading" | "ready" | "error";

class SoundFfmpeg {
  private instance: FFmpeg | null = null;
  private loading: Promise<FFmpeg> | null = null;
  private status: FfmpegStatus = "idle";
  private listeners = new Set<(status: FfmpegStatus) => void>();

  getStatus(): FfmpegStatus {
    return this.status;
  }

  onStatus(listener: (status: FfmpegStatus) => void): () => void {
    this.listeners.add(listener);
    listener(this.status);
    return () => this.listeners.delete(listener);
  }

  private setStatus(status: FfmpegStatus): void {
    this.status = status;
    for (const listener of this.listeners) listener(status);
  }

  async ensure(): Promise<FFmpeg> {
    if (this.instance) return this.instance;
    if (this.loading) return this.loading;
    this.setStatus("loading");
    this.loading = (async () => {
      let lastError: unknown = null;
      for (const base of CDN_BASES) {
        try {
          const ffmpeg = new FFmpeg();
          const coreURL = await toBlobURL(`${base}/ffmpeg-core.js`, "text/javascript");
          const wasmURL = `${base}/ffmpeg-core.wasm`;
          await ffmpeg.load({ coreURL, wasmURL });
          this.instance = ffmpeg;
          this.setStatus("ready");
          return ffmpeg;
        } catch (error) {
          lastError = error;
        }
      }
      this.setStatus("error");
      throw new Error(
        `FFmpeg 核心加载失败：${lastError instanceof Error ? lastError.message : String(lastError ?? "未知错误")}`,
      );
    })();
    try {
      return await this.loading;
    } finally {
      this.loading = null;
    }
  }

  async toOgg(file: Blob): Promise<Blob> {
    const ffmpeg = await this.ensure();
    const stamp = `${Date.now()}_${Math.random().toString(16).slice(2)}`;
    const input = `in_${stamp}`;
    const output = `${input}.ogg`;
    await ffmpeg.writeFile(input, await fetchFile(file));
    try {
      await ffmpeg.exec([
        "-i",
        input,
        "-vn",
        "-acodec",
        "libvorbis",
        "-ar",
        "44100",
        "-ac",
        "2",
        output,
      ]);
      const data = await ffmpeg.readFile(output);
      const bytes = typeof data === "string" ? new TextEncoder().encode(data) : new Uint8Array(data);
      return new Blob([bytes.slice().buffer], { type: "audio/ogg" });
    } finally {
      await ffmpeg.deleteFile(input).catch(() => {});
      await ffmpeg.deleteFile(output).catch(() => {});
    }
  }
}

export const soundFfmpeg = new SoundFfmpeg();

export async function isMinecraftOgg(file: File): Promise<boolean> {
  if (!file.name.toLowerCase().endsWith(".ogg") && file.type !== "audio/ogg") {
    return false;
  }
  const head = new Uint8Array(await file.slice(0, 256).arrayBuffer());
  const text = new TextDecoder("latin1").decode(head);
  return text.includes("OggS") && text.includes("vorbis");
}

