import { useEffect, useMemo, useRef, type PointerEvent } from "react";
import { CANVAS_SIZE, hexToRgb, pixelsToDataUrl } from "./model";

export type PaintMode = "draw" | "erase";

export function CrosshairCanvas({
  pixels,
  drawColor,
  onPaint,
  previewSize = 96,
}: {
  pixels: number[];
  drawColor: string;
  onPaint: (index: number, mode: PaintMode) => void;
  previewSize?: number;
}) {
  const modeRef = useRef<PaintMode | null>(null);
  const preview = useMemo(() => pixelsToDataUrl(pixels), [pixels]);
  const [r, g, b] = hexToRgb(drawColor);

  useEffect(() => {
    const stop = () => {
      modeRef.current = null;
    };
    window.addEventListener("pointerup", stop);
    window.addEventListener("pointercancel", stop);
    return () => {
      window.removeEventListener("pointerup", stop);
      window.removeEventListener("pointercancel", stop);
    };
  }, []);

  const begin = (index: number, event: PointerEvent<HTMLButtonElement>) => {
    event.preventDefault();
    const alpha = pixels[index * 4 + 3] ?? 0;
    const mode: PaintMode = event.button === 2 || alpha > 0 ? "erase" : "draw";
    modeRef.current = mode;
    onPaint(index, mode);
  };

  const enter = (index: number) => {
    const mode = modeRef.current;
    if (mode) onPaint(index, mode);
  };

  return (
    <div className="flex flex-wrap items-start gap-4">
      <div className="w-full max-w-[300px] flex-none">
        <div
          className="grid aspect-square w-full gap-px overflow-hidden rounded-xl border border-line-strong bg-[#101319] p-1"
          style={{ gridTemplateColumns: `repeat(${CANVAS_SIZE}, minmax(0, 1fr))` }}
          onContextMenu={(event) => event.preventDefault()}
        >
          {Array.from({ length: CANVAS_SIZE * CANVAS_SIZE }, (_, index) => {
            const off = index * 4;
            const a = pixels[off + 3] ?? 0;
            const pr = pixels[off] ?? 0;
            const pg = pixels[off + 1] ?? 0;
            const pb = pixels[off + 2] ?? 0;
            return (
              <button
                key={index}
                type="button"
                aria-label={`像素 ${(index % CANVAS_SIZE) + 1}, ${Math.floor(index / CANVAS_SIZE) + 1}`}
                className="aspect-square min-w-0 rounded-[1px] border border-white/[0.045] transition-colors duration-75 hover:border-white/30"
                style={{ background: a > 0 ? `rgba(${pr},${pg},${pb},${a / 255})` : "transparent" }}
                onPointerDown={(event) => begin(index, event)}
                onPointerEnter={() => enter(index)}
                onContextMenu={(event) => {
                  event.preventDefault();
                  onPaint(index, "erase");
                }}
              />
            );
          })}
        </div>
      </div>

      <div className="flex min-w-[120px] flex-1 flex-col items-center gap-3">
        <div className="flex flex-col items-center gap-2">
          <span className="eyebrow">实时预览</span>
          <div className="flex items-center justify-center rounded-xl border border-line bg-[#101319] p-2">
            <img src={preview} alt="准星预览" width={previewSize} height={previewSize} className="pixelated" />
          </div>
        </div>
        <div className="flex items-center gap-2 text-[11px] text-faint">
          <span
            className="h-3 w-3 flex-none rounded-[3px] border border-line-strong"
            style={{ background: `rgb(${r},${g},${b})` }}
          />
          左键绘制 · 拖动连续 · 右键擦除
        </div>
      </div>
    </div>
  );
}
