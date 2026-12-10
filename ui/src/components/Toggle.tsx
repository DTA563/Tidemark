import { useId } from "react";

interface ToggleProps {
  label: string;
  description?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
}

export function Toggle({
  label,
  description,
  checked,
  onChange,
  disabled = false,
}: ToggleProps) {
  const labelId = useId();
  const descId = useId();

  return (
    <div className="flex items-center justify-between gap-4 py-2">
      <div className="min-w-0 flex-1">
        <span id={labelId} className="block text-sm font-medium" style={{ color: "var(--text-1)" }}>
          {label}
        </span>
        {description ? (
          <span id={descId} className="mt-0.5 block text-xs" style={{ color: "var(--text-3)" }}>
            {description}
          </span>
        ) : null}
      </div>

      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-labelledby={labelId}
        aria-describedby={description ? descId : undefined}
        disabled={disabled}
        onClick={() => onChange(!checked)}
        className="instrument-transition relative inline-flex h-8 min-h-[32px] w-14 shrink-0 cursor-pointer items-center rounded-full border p-1 disabled:cursor-not-allowed disabled:opacity-50"
        style={{
          backgroundColor: checked ? "var(--tide-dim)" : "var(--ink-1)",
          borderColor: checked ? "var(--tide)" : "var(--line-hi)",
        }}
      >
        <span className="sr-only">{checked ? "Enabled" : "Disabled"}</span>
        <span
          aria-hidden="true"
          className="toggle-thumb instrument-transition inline-block h-5 w-5 rounded-full border-2"
          style={{
            backgroundColor: checked ? "var(--text-1)" : "var(--text-2)",
            borderColor: checked ? "var(--ink-0)" : "transparent",
            transform: checked ? "translateX(24px)" : "translateX(0px)",
          }}
        />
      </button>
    </div>
  );
}
