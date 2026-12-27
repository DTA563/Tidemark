import { ArrowDownRight, ArrowUpRight, ChevronRight, Lock, Minus, Waves } from "lucide-react";
import type { AppGroup } from "../bindings";
import { formatBytes, formatSignedBytes } from "../lib/format";
import { TideSparkline } from "./TideSparkline";

interface AppRowProps {
  app: AppGroup;
  index?: number;
  expertMode: boolean;
  onSelect: (app: AppGroup) => void;
}

function trendMeta(trend: AppGroup["trend"]) {
  switch (trend) {
    case "rising":
      return { icon: ArrowUpRight, label: "Rising", color: "var(--warn)" };
    case "falling":
      return { icon: ArrowDownRight, label: "Easing", color: "var(--ok)" };
    case "learning":
      return { icon: Waves, label: "Learning", color: "var(--text-3)" };
    case "steady":
    default:
      return { icon: Minus, label: "Steady", color: "var(--tide)" };
  }
}

export function AppRow({ app, index = 0, expertMode, onSelect }: AppRowProps) {
  const trend = trendMeta(app.trend);
  const TrendIcon = trend.icon;

  return (
    <tr
      className="row-enter instrument-transition border-b last:border-b-0 hover:bg-white/[0.03]"
      style={{
        borderColor: "var(--line)",
        animationDelay: `${Math.min(index * 18, 100)}ms`,
      }}
    >
      <td className="py-2 pr-4">
        <button
          type="button"
          onClick={() => onSelect(app)}
          className="group btn-tactile instrument-transition flex min-h-[36px] w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2 py-1 text-left hover:bg-white/[0.04]"
        >
          <span className="min-w-0">
            <span className="block truncate font-medium" style={{ color: "var(--text-1)" }}>
              {app.name}
            </span>
            <span className="mt-0.5 flex flex-wrap items-center gap-2 text-xs" style={{ color: "var(--text-3)" }}>
              {app.isForeground ? <span style={{ color: "var(--tide)" }}>Active</span> : null}
              {app.protected ? <span>System</span> : null}
              {app.access === "limited" ? (
                <span className="inline-flex items-center gap-1" style={{ color: "var(--text-2)" }}>
                  <Lock className="h-3 w-3 shrink-0" aria-hidden="true" />
                  <span>Windows doesn&apos;t let us read this one.</span>
                </span>
              ) : null}
            </span>
          </span>
          <ChevronRight
            aria-hidden="true"
            className="instrument-transition h-4 w-4 shrink-0 -translate-x-1 opacity-0 group-focus-within:translate-x-0 group-focus-within:opacity-70 group-hover:translate-x-0 group-hover:opacity-70"
            style={{ color: "var(--text-3)" }}
          />
        </button>
      </td>

      <td className="py-2 pr-4">
        <div className="flex items-center gap-2.5">
          <TideSparkline
            appKey={app.key}
            trend={app.trend}
            access={app.access}
            points={app.sparkline}
          />
          <span
            className="inline-flex items-center gap-1 text-xs font-medium"
            style={{ color: trend.color }}
          >
            <TrendIcon className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{trend.label}</span>
            {app.access === "full" &&
            app.delta1hBytes !== null &&
            Math.abs(app.delta1hBytes) >= 32 * 1024 * 1024 ? (
              <span className="tabular-nums" style={{ color: "var(--text-2)" }}>
                · {formatSignedBytes(app.delta1hBytes)}
              </span>
            ) : null}
          </span>
        </div>
      </td>

      {expertMode ? (
        <td className="tabular-nums py-2 pr-4 text-right text-sm" style={{ color: "var(--text-2)" }}>
          {app.procCount}
        </td>
      ) : null}

      <td className="tabular-nums py-2 pr-4 text-right font-medium" style={{ color: "var(--text-1)" }}>
        {formatBytes(app.privateWsBytes)}
      </td>

      {expertMode ? (
        <td className="tabular-nums py-2 text-right text-sm" style={{ color: "var(--text-2)" }}>
          {formatBytes(app.commitBytes)}
        </td>
      ) : null}
    </tr>
  );
}
