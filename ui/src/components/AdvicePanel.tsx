import { AlertTriangle, BellOff, Eye, EyeOff } from "lucide-react";
import type { AppGroup, LeakAlert } from "../bindings";
import { formatBytes, formatDurationMinutes } from "../lib/format";

interface AdvicePanelProps {
  alerts: LeakAlert[];
  apps: AppGroup[];
  onInspect: (appKey: string) => void;
  onSnooze: (appKey: string) => void;
  onIgnore: (appKey: string) => void;
}

export function AdvicePanel({
  alerts,
  apps,
  onInspect,
  onSnooze,
  onIgnore,
}: AdvicePanelProps) {
  if (alerts.length === 0) {
    return null;
  }

  return (
    <aside
      className="advice-enter glass-popover flex w-full shrink-0 flex-col gap-4 p-5 lg:w-80"
      aria-label="Memory advice"
    >
      <div className="flex items-center gap-2">
        <AlertTriangle className="h-4 w-4 shrink-0" style={{ color: "var(--warn)" }} aria-hidden="true" />
        <h2 className="text-sm font-semibold" style={{ color: "var(--text-1)" }}>
          Needs a look
        </h2>
      </div>

      <div className="flex flex-col gap-3">
        {alerts.map((alert) => {
          const matchedApp = apps.find((a) => a.key === alert.appKey);
          const name = matchedApp?.name ?? alert.appKey;
          return (
            <div
              key={alert.id}
              className="surface-solid flex flex-col gap-3 p-4"
              style={{ borderColor: "var(--line-hi)" }}
            >
              <div className="min-w-0">
                <p className="break-words text-sm font-semibold" style={{ color: "var(--text-1)" }}>
                  {name} keeps growing in the background
                </p>
                <p className="mt-1 text-xs" style={{ color: "var(--text-2)" }}>
                  +{formatBytes(alert.growthBytes)} in {formatDurationMinutes(alert.windowMinutes)}{" "}
                  · {alert.confidence} confidence.
                </p>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  onClick={() => onInspect(alert.appKey)}
                  className="btn-tactile instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold"
                  style={{
                    backgroundColor: "var(--tide)",
                    color: "var(--ink-0)",
                  }}
                >
                  <Eye className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Inspect</span>
                </button>
                <button
                  type="button"
                  onClick={() => onSnooze(alert.appKey)}
                  className="btn-tactile surface-solid instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-1.5 px-2.5 py-1.5 text-xs font-medium hover:border-[var(--line-hi)]"
                  style={{ color: "var(--text-1)" }}
                >
                  <BellOff className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Snooze 24 h</span>
                </button>
                <button
                  type="button"
                  onClick={() => onIgnore(alert.appKey)}
                  className="btn-tactile surface-solid instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-1.5 px-2.5 py-1.5 text-xs font-medium hover:border-[var(--line-hi)]"
                  style={{ color: "var(--text-2)" }}
                >
                  <EyeOff className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Ignore</span>
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </aside>
  );
}
