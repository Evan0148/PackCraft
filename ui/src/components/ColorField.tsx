import clsx from "clsx";
import { normalizeHex } from "../lib/format";
import { Input } from "./ui";

export function ColorField({
  value,
  onChange,
  className,
  disabled,
  label,
}: {
  value: string;
  onChange: (value: string) => void;
  className?: string;
  disabled?: boolean;
  label?: string;
}) {
  const safe = normalizeHex(value);
  return (
    <div className={clsx("flex items-center gap-2", className)}>
      <div
        className={clsx(
          "relative h-9 w-9 flex-none overflow-hidden rounded-[9px] border border-line-strong",
          disabled && "opacity-50",
        )}
        style={{ background: safe }}
        title={label ?? safe}
      >
        <input
          type="color"
          aria-label={label ?? "选择颜色"}
          disabled={disabled}
          value={safe}
          onChange={(event) => onChange(event.target.value.toUpperCase())}
          className="absolute -left-2 -top-2 h-[200%] w-[200%] cursor-pointer opacity-0"
        />
      </div>
      <Input
        value={value}
        disabled={disabled}
        maxLength={7}
        spellCheck={false}
        className="mono w-[104px] text-center text-[12px] uppercase"
        onChange={(event) => onChange(event.target.value)}
        onBlur={() => {
          if (value.trim() && value !== normalizeHex(value, value)) onChange(safe);
        }}
      />
    </div>
  );
}
