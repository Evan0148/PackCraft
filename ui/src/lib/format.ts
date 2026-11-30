export function basename(path: string): string {
  const trimmed = path.replace(/[\\/]+$/, "");
  const idx = Math.max(trimmed.lastIndexOf("\\"), trimmed.lastIndexOf("/"));
  return idx >= 0 ? trimmed.slice(idx + 1) : trimmed;
}

export function dirname(path: string): string {
  const trimmed = path.replace(/[\\/]+$/, "");
  const idx = Math.max(trimmed.lastIndexOf("\\"), trimmed.lastIndexOf("/"));
  return idx > 0 ? trimmed.slice(0, idx) : "";
}

export function stripExtension(name: string): string {
  const base = basename(name);
  const dot = base.lastIndexOf(".");
  return dot > 0 ? base.slice(0, dot) : base;
}

export function normalizePath(input: string): string {
  const value = input.trim();
  if (!value) return value;
  const unc = value.startsWith("\\\\") || value.startsWith("//");
  let result = "";
  let index = 0;
  while (index < value.length) {
    const char = value[index];
    if (char === "\\" || char === "/") {
      const start = index;
      while (index < value.length && (value[index] === "\\" || value[index] === "/")) index += 1;
      result += unc && start === 0 ? value.slice(0, 2) : char;
      continue;
    }
    result += char;
    index += 1;
  }
  return result;
}

export function joinPath(dir: string, name: string): string {
  if (!dir) return name;
  const cleanDir = normalizePath(dir);
  const sep = cleanDir.includes("\\") ? "\\" : "/";
  return cleanDir.replace(/[\\/]+$/, "") + sep + name;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 KB";
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function isArchivePath(path: string): boolean {
  return /\.(zip|rar)$/i.test(path.trim());
}

export function normalizeHex(input: string, fallback = "#FFFFFF"): string {
  const value = input.trim();
  if (/^#[0-9a-f]{6}$/i.test(value)) return value.toUpperCase();
  if (/^#[0-9a-f]{3}$/i.test(value)) {
    return `#${value[1]}${value[1]}${value[2]}${value[2]}${value[3]}${value[3]}`.toUpperCase();
  }
  return fallback;
}

export function isHexColor(input: string): boolean {
  return /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.test(input.trim());
}

export function uid(): string {
  if (typeof crypto !== "undefined" && "randomUUID" in crypto) return crypto.randomUUID();
  return `job-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

export function pct(value: number | null | undefined): number {
  if (value == null || Number.isNaN(value)) return 0;
  return Math.max(0, Math.min(100, value));
}

export function relativeTo(path: string, dir: string): string {
  if (!dir) return path;
  const normalizedDir = dir.replace(/[\\/]+$/, "");
  if (path.toLowerCase().startsWith(normalizedDir.toLowerCase())) {
    return path.slice(normalizedDir.length).replace(/^[\\/]+/, "");
  }
  return path;
}

export function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}
