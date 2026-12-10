import { useEffect } from "react";
import { AlertTriangle, BellOff, Eye, EyeOff, X } from "lucide-react";
import type { AppGroup, LeakAlert } from "../bindings";
import { formatBytes, formatDurationMinutes } from "../lib/format";

interface AlertToastProps {
  alert: LeakAlert | null;
  apps: AppGroup[];
  onInspect: (appKey: string) => void;
  onSnooze: (appKey: string) => void;
  onIgnore: (appKey: string) => void;
  onDismiss: () => void;
}

export function AlertToast({
  alert,
  apps,
  onInspect,
  onSnooze,
  onIgnore,
  onDismiss,
}: AlertToastProps) {
  useEffect(() => {
    if (!alert) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !document.querySelector('[role="dialog"]')) {
        onDismiss();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [alert, onDismiss]);

  if (!alert) {
    return null;
  }

  const matchedApp = apps.find((a) => a.key === alert.appKey);
  const name = matchedApp?.name ?? alert.appKey;

  return (
    <div
      role="status"
      aria-live="polite"
      aria-label="Memory alert notification"
      className="toast-enter glass-popover fixed right-5 bottom-5 z-40 w-[min(380px,calc(100vw-2.5rem))] p-4"
    >
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 flex-1 items-start gap-2.5">
          <AlertTriangle
            className="mt-0.5 h-4 w-4 shrink-0"
            style={{ color: "var(--alert)" }}
            aria-hidden="true"
          />
          <div className="min-w-0 flex-1">
            <p className="break-words text-sm font-semibold" style={{ color: "var(--text-1)" }}>
              {name} keeps growing
            </p>
            <p className="mt-0.5 text-xs" style={{ color: "var(--text-2)" }}>
              +{formatBytes(alert.growthBytes)} in {formatDurationMinutes(alert.windowMinutes)}.
              Want to take a look?
            </p>
          </div>
        </div>

        <button
          type="button"
          onClick={onDismiss}
          aria-label="Dismiss alert notification"
          className="btn-tactile instrument-transition inline-flex h-8 min-h-[32px] w-8 min-w-[32px] shrink-0 cursor-pointer items-center justify-center rounded-lg hover:bg-white/10"
          style={{ color: "var(--text-2)" }}
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>

      <div className="mt-3 flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={() => onInspect(alert.appKey)}
          className="btn-tactile instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-1.5 rounded-lg px-3 py-1 text-xs font-semibold"
          style={{ backgroundColor: "var(--tide)", color: "var(--ink-0)" }}
        >
          <Eye className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Inspect</span>
        </button>
        <button
          type="button"
          onClick={() => onSnooze(alert.appKey)}
          className="btn-tactile surface-solid instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-1.5 px-2.5 py-1 text-xs font-medium hover:border-[var(--line-hi)]"
          style={{ color: "var(--text-1)" }}
        >
          <BellOff className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Snooze 24 h</span>
        </button>
        <button
          type="button"
          onClick={() => onIgnore(alert.appKey)}
          className="btn-tactile surface-solid instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-1.5 px-2.5 py-1 text-xs font-medium hover:border-[var(--line-hi)]"
          style={{ color: "var(--text-2)" }}
        >
          <EyeOff className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Ignore</span>
        </button>
      </div>
    </div>
  );
}
