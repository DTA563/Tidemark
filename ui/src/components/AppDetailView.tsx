import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  ArrowLeft,
  BellOff,
  CheckCircle2,
  EyeOff,
  Lock,
  ShieldAlert,
} from "lucide-react";
import type {
  AppGroup,
  AppHistory,
  Confidence,
  HistoryRange,
  LeakAlert,
} from "../bindings";
import { formatBytes, formatDurationMinutes, formatSlopePerHour, formatTimeLabel } from "../lib/format";
import { getHistory } from "../lib/ipc";
import { EmptyState } from "./EmptyState";
import { Segmented, type SegmentedOption } from "./Segmented";

type DetailRange = Extract<HistoryRange, "1h" | "6h" | "24h">;

const RANGE_OPTIONS: readonly SegmentedOption<DetailRange>[] = [
  { value: "1h", label: "1h" },
  { value: "6h", label: "6h" },
  { value: "24h", label: "24h" },
];

interface AppDetailViewProps {
  app: AppGroup;
  alert?: LeakAlert;
  onBack: () => void;
  onSnooze: (appKey: string, appName: string) => Promise<void>;
  onIgnore: (appKey: string, appName: string) => Promise<void>;
}

function confidenceMeta(confidence: Confidence) {
  switch (confidence) {
    case "high":
      return { icon: AlertTriangle, label: "High confidence", color: "var(--alert)" };
    case "medium":
      return { icon: ShieldAlert, label: "Medium confidence", color: "var(--warn)" };
    case "low":
    default:
      return { icon: CheckCircle2, label: "Low confidence", color: "var(--tide)" };
  }
}

export function AppDetailView({
  app,
  alert,
  onBack,
  onSnooze,
  onIgnore,
}: AppDetailViewProps) {
  const [range, setRange] = useState<DetailRange>("6h");
  const [history, setHistory] = useState<AppHistory | null>(null);
  const [loading, setLoading] = useState(true);
  const [actionMessage, setActionMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onBack();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [onBack]);

  useEffect(() => {
    let active = true;
    setLoading(true);
    void getHistory(app.key, range)
      .then((res) => {
        if (active) {
          setHistory(res);
          setLoading(false);
        }
      })
      .catch(() => {
        if (active) {
          setHistory({ appKey: app.key, range, points: [] });
          setLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, [app.key, range]);

  const chart = useMemo(() => {
    const points = history?.points ?? [];
    if (points.length === 0) {
      return {
        summary: `No historical trace recorded for ${app.name} in the last ${range} yet.`,
        commitPath: "",
        wsPath: "",
        startLabel: "",
        endLabel: "",
      };
    }

    const values = points.flatMap((p) => [p.commitBytes, p.privateWsBytes]);
    const minRaw = Math.min(...values);
    const maxRaw = Math.max(...values);
    const span = Math.max(maxRaw - minRaw, 64 * 1024 * 1024);
    const minVal = Math.max(0, minRaw - span * 0.15);
    const maxVal = maxRaw + span * 0.15;

    const width = 620;
    const height = 160;
    const padX = 12;
    const padY = 16;
    const plotW = width - padX * 2;
    const plotH = height - padY * 2;

    const toPath = (pick: (p: (typeof points)[number]) => number) =>
      points
        .map((pt, idx) => {
          const x =
            points.length === 1
              ? padX + plotW / 2
              : padX + (idx / (points.length - 1)) * plotW;
          const norm = (pick(pt) - minVal) / Math.max(1, maxVal - minVal);
          const y = padY + (1 - Math.min(1, Math.max(0, norm))) * plotH;
          return `${idx === 0 ? "M" : "L"}${x.toFixed(1)},${y.toFixed(1)}`;
        })
        .join(" ");

    const firstCommit = points[0].commitBytes;
    const lastCommit = points[points.length - 1].commitBytes;
    const delta = lastCommit - firstCommit;
    const direction =
      delta > 64 * 1024 * 1024
        ? `climbed ${formatBytes(delta)}`
        : delta < -64 * 1024 * 1024
          ? `eased ${formatBytes(-delta)}`
          : "stayed steady";

    return {
      summary: `${app.name} commit ${direction} over the last ${range}, now at ${formatBytes(lastCommit)} commit and ${formatBytes(points[points.length - 1].privateWsBytes)} working set.`,
      commitPath: toPath((p) => p.commitBytes),
      wsPath: toPath((p) => p.privateWsBytes),
      startLabel: formatTimeLabel(points[0].tsUnixS, range),
      endLabel: formatTimeLabel(points[points.length - 1].tsUnixS, range),
    };
  }, [history, app.name, range]);

  const confidence: Confidence = alert
    ? alert.confidence
    : app.trend === "rising"
      ? "medium"
      : "low";
  const badge = confidenceMeta(confidence);
  const BadgeIcon = badge.icon;

  const handleSnooze = async () => {
    setBusy(true);
    try {
      await onSnooze(app.key, app.name);
      setActionMessage(`Okay, I'll stay quiet about ${app.name} for 24 h.`);
    } catch {
      setActionMessage(`Could not snooze alerts for ${app.name} right now.`);
    } finally {
      setBusy(false);
    }
  };

  const handleIgnore = async () => {
    setBusy(true);
    try {
      await onIgnore(app.key, app.name);
      setActionMessage(`Got it — ${app.name} is now ignored and won't trigger alerts.`);
    } catch {
      setActionMessage(`Could not ignore ${app.name} right now.`);
    } finally {
      setBusy(false);
    }
  };

  const points = history?.points ?? [];

  return (
    <div className="flex flex-col gap-5" aria-label={`${app.name} memory details`}>
      <div className="surface-solid flex flex-wrap items-center justify-between gap-3 p-4">
        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={onBack}
            className="btn-tactile instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-2 rounded-xl border px-3 py-1.5 text-xs font-medium hover:border-[var(--line-hi)]"
            style={{ backgroundColor: "var(--ink-1)", borderColor: "var(--line)", color: "var(--text-1)" }}
          >
            <ArrowLeft className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Back</span>
          </button>
          <div className="min-w-0">
            <h1 className="break-words text-xl font-semibold tracking-tight" style={{ color: "var(--text-1)" }}>
              {app.name}
            </h1>
            <p className="tabular-nums text-xs" style={{ color: "var(--text-2)" }}>
              {app.procCount} process{app.procCount === 1 ? "" : "es"} · Press Esc to return
            </p>
          </div>
        </div>

        <span
          className="inline-flex items-center gap-1.5 rounded-xl border px-3 py-1 text-xs font-medium"
          style={{ backgroundColor: "var(--ink-1)", borderColor: "var(--line)", color: badge.color }}
        >
          <BadgeIcon className="h-3.5 w-3.5" aria-hidden="true" />
          <span>{badge.label}</span>
        </span>
      </div>

      {app.access === "limited" ? (
        <div className="surface-solid flex items-center gap-2.5 p-4 text-sm" style={{ color: "var(--text-2)" }}>
          <Lock className="h-4 w-4 shrink-0" style={{ color: "var(--tide)" }} aria-hidden="true" />
          <span>Windows doesn&apos;t let us read this one.</span>
        </div>
      ) : null}

      <section className="surface-solid p-5" aria-label="App memory trace">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-sm font-medium" style={{ color: "var(--text-2)" }}>
              Commit &amp; working-set trace
            </h2>
            <p className="mt-1 text-sm" style={{ color: "var(--text-1)" }}>
              {chart.summary}
            </p>
          </div>
          <Segmented
            ariaLabel="App trace time range"
            options={RANGE_OPTIONS}
            value={range}
            onChange={setRange}
          />
        </div>

        <div className="mt-4">
          {loading && points.length === 0 ? (
            <div
              className="skeleton-shimmer h-[160px] w-full rounded-xl"
              aria-hidden="true"
            />
          ) : points.length === 0 ? (
            <EmptyState
              icon={ShieldAlert}
              title="No samples in this window yet"
              description="Keep Tidemark running and samples for this app will appear here."
            />
          ) : (
            <div>
              <svg
                viewBox="0 0 620 160"
                role="img"
                aria-label={chart.summary}
                className="h-[160px] w-full overflow-hidden"
              >
                <line x1="12" y1="80" x2="608" y2="80" stroke="var(--line)" strokeWidth="1" />
                <line x1="12" y1="144" x2="608" y2="144" stroke="var(--line)" strokeWidth="1" />
                <g key={range}>
                  <path
                    d={chart.commitPath}
                    pathLength={1}
                    fill="none"
                    stroke={alert ? "var(--warn)" : "var(--tide)"}
                    strokeWidth="2.5"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                    className="waterline-draw"
                  />
                  <path
                    d={chart.wsPath}
                    fill="none"
                    stroke="var(--ok)"
                    strokeWidth="1.75"
                    strokeDasharray="4 4"
                    strokeLinecap="round"
                  />
                </g>
              </svg>
              <div className="mt-2 flex flex-wrap items-center justify-between gap-2 text-xs">
                <span className="tabular-nums" style={{ color: "var(--text-3)" }}>
                  {chart.startLabel} — {chart.endLabel}
                </span>
                <div className="flex items-center gap-4" style={{ color: "var(--text-2)" }}>
                  <span className="inline-flex items-center gap-1.5">
                    <span
                      className="inline-block h-0.5 w-4"
                      style={{ backgroundColor: alert ? "var(--warn)" : "var(--tide)" }}
                      aria-hidden="true"
                    />
                    Commit ({formatBytes(app.commitBytes)})
                  </span>
                  <span className="inline-flex items-center gap-1.5">
                    <span
                      className="inline-block h-0.5 w-4 border-t border-dashed"
                      style={{ borderColor: "var(--ok)" }}
                      aria-hidden="true"
                    />
                    Working set ({formatBytes(app.privateWsBytes)})
                  </span>
                </div>
              </div>
            </div>
          )}
        </div>
      </section>

      <section className="glass p-5" aria-label="What we saw">
        <h2 className="text-sm font-medium" style={{ color: "var(--text-2)" }}>
          What we saw
        </h2>
        <p className="mt-2 text-base font-medium" style={{ color: "var(--text-1)" }}>
          {alert
            ? `${app.name} added ${formatBytes(alert.growthBytes)} over ${formatDurationMinutes(alert.windowMinutes)} (${formatSlopePerHour(alert.slopeBytesPerHour)}).`
            : app.trend === "rising"
              ? `${app.name} is climbing gradually while we gather enough points to confirm.`
              : `This might be normal usage. ${app.name} is holding steady at ${formatBytes(app.privateWsBytes)}.`}
        </p>
        <p className="mt-1.5 text-sm" style={{ color: "var(--text-2)" }}>
          {alert
            ? "Steady private memory growth without releasing can eventually squeeze other open apps."
            : "Tidemark watches memory in the background and never closes apps on its own."}
        </p>

        {actionMessage ? (
          <p
            role="status"
            className="mt-3 text-sm font-medium"
            style={{ color: "var(--tide)" }}
          >
            {actionMessage}
          </p>
        ) : null}

        <div className="mt-4 flex flex-wrap items-center gap-3">
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleSnooze()}
            className="btn-tactile surface-solid instrument-transition inline-flex min-h-[36px] cursor-pointer items-center gap-2 px-4 py-2 text-xs font-medium hover:border-[var(--line-hi)] disabled:opacity-50"
            style={{ color: "var(--text-1)" }}
          >
            <BellOff className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Remind me later</span>
          </button>

          <button
            type="button"
            disabled={busy}
            onClick={() => void handleIgnore()}
            className="btn-tactile surface-solid instrument-transition inline-flex min-h-[36px] cursor-pointer items-center gap-2 px-4 py-2 text-xs font-medium hover:border-[var(--line-hi)] disabled:opacity-50"
            style={{ color: "var(--text-2)" }}
          >
            <EyeOff className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Ignore this app</span>
          </button>
        </div>
      </section>
    </div>
  );
}
