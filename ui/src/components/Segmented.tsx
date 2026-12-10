import { useCallback, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
}

interface SegmentedProps<T extends string> {
  ariaLabel: string;
  options: readonly SegmentedOption<T>[];
  value: T;
  onChange: (value: T) => void;
  disabled?: boolean;
}

export function Segmented<T extends string>({
  ariaLabel,
  options,
  value,
  onChange,
  disabled = false,
}: SegmentedProps<T>) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const buttonRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const [pill, setPill] = useState<{ left: number; width: number }>({ left: 0, width: 0 });

  const measurePill = useCallback(() => {
    const selectedIdx = options.findIndex((opt) => opt.value === value);
    const activeBtn = selectedIdx >= 0 ? buttonRefs.current[selectedIdx] : null;
    if (!activeBtn) {
      setPill({ left: 0, width: 0 });
      return;
    }
    const width = activeBtn.offsetWidth;
    const left = activeBtn.offsetLeft;
    setPill((prev) => (prev.left === left && prev.width === width ? prev : { left, width }));
  }, [options, value]);

  useLayoutEffect(() => {
    measurePill();
    if (typeof ResizeObserver === "undefined" || !containerRef.current) {
      return;
    }
    const ro = new ResizeObserver(() => measurePill());
    ro.observe(containerRef.current);
    return () => ro.disconnect();
  }, [measurePill]);

  const handleKeyDown = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    if (disabled) return;
    let nextIndex = -1;
    if (event.key === "ArrowRight" || event.key === "ArrowDown") {
      nextIndex = (index + 1) % options.length;
    } else if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
      nextIndex = (index - 1 + options.length) % options.length;
    }
    if (nextIndex >= 0) {
      event.preventDefault();
      onChange(options[nextIndex].value);
      buttonRefs.current[nextIndex]?.focus();
    }
  };

  const hasMeasuredPill = pill.width > 0;

  return (
    <div
      ref={containerRef}
      role="radiogroup"
      aria-label={ariaLabel}
      className="relative inline-flex items-center gap-1 rounded-xl border p-1"
      style={{
        backgroundColor: "var(--ink-1)",
        borderColor: "var(--line)",
      }}
    >
      {hasMeasuredPill ? (
        <span
          aria-hidden="true"
          className="pointer-events-none absolute top-1 bottom-1 left-0 z-0 rounded-lg"
          style={{
            backgroundColor: "var(--ink-2)",
            border: "1px solid var(--line-hi)",
            width: `${pill.width}px`,
            transform: `translateX(${pill.left}px)`,
            transition: "transform 180ms var(--ease), width 180ms var(--ease)",
          }}
        />
      ) : null}
      {options.map((opt, idx) => {
        const selected = opt.value === value;
        return (
          <button
            key={opt.value}
            ref={(el) => {
              buttonRefs.current[idx] = el;
            }}
            type="button"
            role="radio"
            aria-checked={selected}
            tabIndex={selected ? 0 : -1}
            disabled={disabled}
            onClick={() => onChange(opt.value)}
            onKeyDown={(e) => handleKeyDown(e, idx)}
            className="btn-tactile instrument-transition relative z-10 min-h-[32px] min-w-[36px] cursor-pointer rounded-lg px-3 py-1 text-xs font-medium disabled:cursor-not-allowed disabled:opacity-50"
            style={{
              backgroundColor: !hasMeasuredPill && selected ? "var(--ink-2)" : "transparent",
              color: selected ? "var(--tide)" : "var(--text-2)",
              border: !hasMeasuredPill && selected ? "1px solid var(--line-hi)" : "1px solid transparent",
            }}
          >
            {opt.label}
          </button>
        );
      })}
    </div>
  );
}
