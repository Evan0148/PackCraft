import { useMemo } from "react";

const MC_COLORS: Record<string, string> = {
  "0": "#000000",
  "1": "#0000aa",
  "2": "#00aa00",
  "3": "#00aaaa",
  "4": "#aa0000",
  "5": "#aa00aa",
  "6": "#ffaa00",
  "7": "#aaaaaa",
  "8": "#555555",
  "9": "#5555ff",
  a: "#55ff55",
  b: "#55ffff",
  c: "#ff5555",
  d: "#ff55ff",
  e: "#ffff55",
  f: "#ffffff",
};

export interface TextSegment {
  text: string;
  color?: string;
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
}

export function parseMinecraftText(input: string): TextSegment[] {
  const segments: TextSegment[] = [];
  let text = "";
  let color: string | undefined;
  let bold = false;
  let italic = false;
  let underline = false;

  const flush = () => {
    if (text.length > 0) {
      segments.push({ text, color, bold, italic, underline });
      text = "";
    }
  };

  let i = 0;
  while (i < input.length) {
    const hex = /^&#([0-9a-fA-F]{6})/.exec(input.slice(i));
    if (hex) {
      flush();
      color = `#${hex[1]}`;
      i += 8;
      continue;
    }
    if (input[i] === "§" && i + 1 < input.length) {
      const code = input[i + 1].toLowerCase();
      flush();
      if (MC_COLORS[code]) color = MC_COLORS[code];
      else if (code === "l") bold = true;
      else if (code === "o") italic = true;
      else if (code === "n") underline = true;
      else if (code === "r") {
        color = undefined;
        bold = false;
        italic = false;
        underline = false;
      }
      i += 2;
      continue;
    }
    text += input[i];
    i += 1;
  }
  flush();
  return segments;
}

export function MinecraftText({ value, className }: { value: string; className?: string }) {
  const segments = useMemo(() => parseMinecraftText(value), [value]);
  return (
    <span className={className}>
      {segments.map((segment, index) => (
        <span
          key={index}
          style={{
            color: segment.color,
            fontWeight: segment.bold ? 700 : undefined,
            fontStyle: segment.italic ? "italic" : undefined,
            textDecoration: segment.underline ? "underline" : undefined,
          }}
        >
          {segment.text}
        </span>
      ))}
    </span>
  );
}

export function contrastText(hex: string): string {
  const match = /^#?([0-9a-f]{6})$/i.exec(hex);
  const safe = match ? match[1] : "ffffff";
  const r = parseInt(safe.slice(0, 2), 16) / 255;
  const g = parseInt(safe.slice(2, 4), 16) / 255;
  const b = parseInt(safe.slice(4, 6), 16) / 255;
  const luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  return luminance > 0.55 ? "#0b0b0f" : "#ffffff";
}
