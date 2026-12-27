import { useState } from "react";
import { ChevronDown, ChevronRight, Power } from "lucide-react";
import type { StartupImpact } from "../bindings";
import { formatBytes } from "../lib/format";

interface StartupImpactPanelProps {
  impact: StartupImpact | null;
  onInspectApp: (appKey: string) => void;
}

export function StartupImpactPanel({ impact, onInspectApp }: StartupImpactPanelProps) {
  const [expanded, setExpanded] = useState(false);

  if (!impact || impact.entries.length === 0) {
    return null;
  }

  const running = impact.runningCount;
  const total = impact.entries.length;

  return (
    <section className="surface-solid p-5" aria-label="Startup impact">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2.5">
          <Power
            className="h-4 w-4 shrink-0"
            style={{ color: "var(--tide)" }}
            aria-hidden="true"
          />
          <div>
            <h2 className="text-sm font-medium" style={{ color: "var(--text-1)" }}>
              Startup impact
            </h2>
            <p className="tabular-nums text-xs" style={{ color: "var(--text-2)" }}>
              {running > 0
                ? `${running} of ${total} startup apps running · holding ${formatBytes(impact.totalPrivateWsBytes)}`
                : `${total} startup entr${total === 1 ? "y" : "ies"} detected · none currently running`}
            </p>
          </div>
        </div>

        <button
          type="button"
          aria-expanded={expanded}
          onClick={() => setExpanded((prev) => !prev)}
          className="btn-tactile surface-solid instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-1.5 px-3 py-1 text-xs font-medium hover:border-[var(--line-hi)]"
          style={{ color: "var(--text-1)" }}
        >
          {expanded ? (
            <ChevronDown className="h-3.5 w-3.5" aria-hidden="true" />
          ) : (
            <ChevronRight className="h-3.5 w-3.5" aria-hidden="true" />
          )}
          <span>{expanded ? "Hide" : "Show"}</span>
        </button>
      </div>

      {expanded ? (
        <ul className="mt-4 divide-y divide-[var(--line)] border-t border-[var(--line)]">
          {impact.entries.map((entry) => (
            <li
              key={`${entry.source}-${entry.exeName}-${entry.name}`}
              className="flex flex-wrap items-center justify-between gap-2 py-2.5 text-sm"
            >
              <div className="min-w-0 flex-1">
                {entry.running && entry.appKey ? (
                  <button
                    type="button"
                    onClick={() => onInspectApp(entry.appKey!)}
                    className="btn-tactile inline-flex min-h-[32px] cursor-pointer items-center rounded-lg px-1.5 text-left font-medium hover:bg-white/[0.04]"
                    style={{ color: "var(--tide)" }}
                  >
                    {entry.name}
                  </button>
                ) : (
                  <span className="px-1.5 font-medium" style={{ color: "var(--text-1)" }}>
                    {entry.name}
                  </span>
                )}
                <span className="ml-2 text-xs" style={{ color: "var(--text-3)" }}>
                  {entry.source}
                </span>
              </div>

              <span
                className="tabular-nums text-xs font-medium"
                style={{ color: entry.running ? "var(--text-1)" : "var(--text-3)" }}
              >
                {entry.running ? formatBytes(entry.privateWsBytes) : "Not running"}
              </span>
            </li>
          ))}
        </ul>
      ) : null}
    </section>
  );
}
