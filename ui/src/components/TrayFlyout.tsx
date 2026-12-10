import { useEffect, useRef } from "react";
import { ExternalLink, Pause, Play, X } from "lucide-react";
import type { Pulse } from "../bindings";
import { formatBytes } from "../lib/format";
import { pulseCopy } from "./PulseSentence";

interface TrayFlyoutProps {
  open: boolean;
  pulse: Pulse | null;
  paused: boolean;
  onClose: () => void;
  onOpenHome: () => void;
  onTogglePause: () => void;
}

export function TrayFlyout({
  open,
  pulse,
  paused,
  onClose,
  onOpenHome,
  onTogglePause,
}: TrayFlyoutProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const previousFocusRef = useRef<HTMLElement | null>(null);
  const wasOpenRef = useRef(false);

  useEffect(() => {
    if (open && !wasOpenRef.current) {
      previousFocusRef.current = document.activeElement as HTMLElement | null;
    } else if (!open && wasOpenRef.current) {
      const prev = previousFocusRef.current;
      previousFocusRef.current = null;
      if (prev && prev.isConnected && prev !== document.body) {
        window.setTimeout(() => prev.focus(), 0);
      }
    }
    wasOpenRef.current = open;
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !document.querySelector('[aria-modal="true"]')) {
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    const focusTimer = window.setTimeout(() => {
      containerRef.current?.querySelector<HTMLElement>("button")?.focus();
    }, 0);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
      window.clearTimeout(focusTimer);
    };
  }, [open, onClose]);

  if (!open) {
    return null;
  }

  const topThree = pulse?.top.slice(0, 3) ?? [];

  return (
    <div
      ref={containerRef}
      role="dialog"
      aria-modal="false"
      aria-label="Tray flyout preview"
      className="flyout-enter glass-popover fixed bottom-5 left-5 z-40 w-[min(360px,calc(100vw-2.5rem))] p-5"
    >
      <div className="flex items-start justify-between gap-3">
        <div>
          <span className="text-xs font-medium" style={{ color: "var(--tide)" }}>
            Tray flyout preview
          </span>
          <h2 className="mt-1 text-base font-semibold" style={{ color: "var(--text-1)" }}>
            {pulse ? pulse.sentence : pulseCopy("learning")}
          </h2>
        </div>

        <button
          type="button"
          onClick={onClose}
          aria-label="Close tray preview"
          className="btn-tactile instrument-transition inline-flex h-8 min-h-[32px] w-8 min-w-[32px] shrink-0 cursor-pointer items-center justify-center rounded-lg hover:bg-white/10"
          style={{ color: "var(--text-2)" }}
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>

      <ul className="mt-4 flex flex-col gap-2" aria-label="Top 3 memory consumers">
        {topThree.map((app) => (
          <li
            key={app.key}
            className="surface-solid flex items-center justify-between px-3 py-2 text-xs"
          >
            <span className="truncate font-medium" style={{ color: "var(--text-1)" }}>
              {app.name}
            </span>
            <span className="tabular-nums shrink-0" style={{ color: "var(--text-2)" }}>
              {formatBytes(app.privateWsBytes)}
            </span>
          </li>
        ))}
      </ul>

      <div className="mt-4 flex flex-wrap items-center justify-between gap-2">
        <button
          type="button"
          onClick={onOpenHome}
          className="btn-tactile instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold"
          style={{ backgroundColor: "var(--tide)", color: "var(--ink-0)" }}
        >
          <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Open</span>
        </button>

        <button
          type="button"
          onClick={onTogglePause}
          className="btn-tactile surface-solid instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-1.5 px-3 py-1.5 text-xs font-medium hover:border-[var(--line-hi)]"
          style={{ color: "var(--text-1)" }}
        >
          {paused ? (
            <>
              <Play className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Resume</span>
            </>
          ) : (
            <>
              <Pause className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Pause 1 h</span>
            </>
          )}
        </button>
      </div>
    </div>
  );
}
