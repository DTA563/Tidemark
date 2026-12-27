import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { Waves } from "lucide-react";
import type { HistoryRange, SystemHistory } from "../bindings";
import { formatBytes, formatTimeLabel } from "../lib/format";
import { getSystemHistory } from "../lib/ipc";
import { EmptyState } from "./EmptyState";
import { Segmented, type SegmentedOption } from "./Segmented";

type WaterlineRange = Extract<HistoryRange, "1h" | "6h" | "24h">;

const RANGE_OPTIONS: readonly SegmentedOption<WaterlineRange>[] = [
  { value: "1h", label: "1h" },
  { value: "6h", label: "6h" },
  { value: "24h", label: "24h" },
];

interface WaterlineProps {
  highWaterCommit?: number;
  refreshToken?: string | number;
  paused?: boolean;
}

export function Waterline({ highWaterCommit = 0, refreshToken, paused = false }: WaterlineProps) {
  const [range, setRange] = useState<WaterlineRange>("1h");
  const [history, setHistory] = useState<SystemHistory | null>(null);
  const [loading, setLoading] = useState(true);
  const [activeIndex, setActiveIndex] = useState<number | null>(null);
  const gradientId = useId();
  const prevRangeRef = useRef<WaterlineRange>(range);

  useEffect(() => {
    setActiveIndex(null);
  }, [range]);

  useEffect(() => {
    let active = true;
    const rangeChanged = prevRangeRef.current !== range;
    prevRangeRef.current = range;
    if (history === null || rangeChanged) {
      setLoading(true);
    }
    void getSystemHistory(range)
      .then((res) => {
        if (active) {
          setHistory(res);
          setLoading(false);
        }
      })
      .catch(() => {
        if (active) {
          setHistory({ range, points: [] });
          setLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, [range, refreshToken]);

  const analysis = useMemo(() => {
    const points = history?.points ?? [];
    if (points.length === 0) {
      return {
        summary: "Collecting memory samples — the waterline will appear shortly.",
        peak: highWaterCommit,
        minVal: 0,
        maxVal: 1,
        linePath: "",
        areaPath: "",
        coords: [] as Array<{ x: number; y: number }>,
        lastCoord: null as { x: number; y: number } | null,
        hwmY: 20,
        startLabel: "",
        endLabel: "",
      };
    }

    const commits = points.map((p) => p.commitTotal);
    const first = commits[0];
    const last = commits[commits.length - 1];
    const avg = commits.reduce((sum, v) => sum + v, 0) / commits.length;
    const peakSeries = Math.max(...commits);
    const peak = Math.max(peakSeries, highWaterCommit);
    const minSeries = Math.min(...commits);

    const span = Math.max(peak - minSeries, 512 * 1024 * 1024);
    const minVal = Math.max(0, minSeries - span * 0.2);
    const maxVal = peak + span * 0.18;

    const width = 640;
    const height = 148;
    const padX = 12;
    const padY = 16;
    const plotW = width - padX * 2;
    const plotH = height - padY * 2;

    const coords = points.map((pt, idx) => {
      const x =
        points.length === 1
          ? padX + plotW / 2
          : padX + (idx / (points.length - 1)) * plotW;
      const norm = (pt.commitTotal - minVal) / Math.max(1, maxVal - minVal);
      const y = padY + (1 - Math.min(1, Math.max(0, norm))) * plotH;
      return { x, y };
    });

    const linePath = coords
      .map((c, idx) => `${idx === 0 ? "M" : "L"}${c.x.toFixed(1)},${c.y.toFixed(1)}`)
      .join(" ");
    const firstCoord = coords[0];
    const lastCoord = coords[coords.length - 1];
    const baselineY = padY + plotH;
    const areaPath = `${linePath} L${lastCoord.x.toFixed(1)},${baselineY.toFixed(1)} L${firstCoord.x.toFixed(1)},${baselineY.toFixed(1)} Z`;

    const hwmNorm = (peak - minVal) / Math.max(1, maxVal - minVal);
    const hwmY = padY + (1 - Math.min(1, Math.max(0, hwmNorm))) * plotH;

    const delta = last - first;
    const threshold = 256 * 1024 * 1024;
    let summary = `Commit is steady around ${formatBytes(avg)}; peak ${formatBytes(peak)}.`;
    if (delta > threshold) {
      summary = `Commit rose ${formatBytes(delta)} in the last ${range}; peak ${formatBytes(peak)}.`;
    } else if (delta < -threshold) {
      summary = `Commit eased ${formatBytes(-delta)} in the last ${range}; peak ${formatBytes(peak)}.`;
    }

    return {
      summary,
      peak,
      minVal,
      maxVal,
      linePath,
      areaPath,
      coords,
      lastCoord,
      hwmY,
      startLabel: formatTimeLabel(points[0].tsUnixS, range),
      endLabel: formatTimeLabel(points[points.length - 1].tsUnixS, range),
    };
  }, [history, highWaterCommit, range]);

  const points = history?.points ?? [];
  const activePoint =
    activeIndex !== null && activeIndex >= 0 && activeIndex < points.length
      ? points[activeIndex]
      : null;
  const activeCoord =
    activeIndex !== null && activeIndex >= 0 && activeIndex < analysis.coords.length
      ? analysis.coords[activeIndex]
      : null;

  const handlePointerMove = (event: PointerEvent<SVGSVGElement>) => {
    if (points.length === 0) return;
    const rect = event.currentTarget.getBoundingClientRect();
    if (rect.width <= 0) return;
    const svgX = ((event.clientX - rect.left) / rect.width) * 640;
    const norm = Math.min(1, Math.max(0, (svgX - 12) / (640 - 24)));
    const idx =
      points.length === 1 ? 0 : Math.round(norm * (points.length - 1));
    setActiveIndex(idx);
  };

  const handleChartKeyDown = (event: KeyboardEvent<SVGSVGElement>) => {
    if (points.length === 0) return;
    if (event.key === "ArrowLeft") {
      event.preventDefault();
      setActiveIndex((prev) =>
        prev === null ? points.length - 1 : Math.max(0, prev - 1),
      );
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      setActiveIndex((prev) =>
        prev === null ? 0 : Math.min(points.length - 1, prev + 1),
      );
    } else if (event.key === "Escape" && activeIndex !== null) {
      event.stopPropagation();
      setActiveIndex(null);
    }
  };

  return (
    <section className="surface-solid p-5" aria-label="System memory waterline">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-sm font-medium" style={{ color: "var(--text-2)" }}>
            Waterline
          </h2>
          <p className="mt-1 text-sm font-medium" style={{ color: "var(--text-1)" }}>
            {analysis.summary}
          </p>
        </div>

        <Segmented
          ariaLabel="Waterline time range"
          options={RANGE_OPTIONS}
          value={range}
          onChange={setRange}
        />
      </div>

      <div className="mt-4">
        {loading && points.length === 0 ? (
          <div
            className="skeleton-shimmer h-[148px] w-full rounded-xl"
            aria-hidden="true"
          />
        ) : points.length === 0 ? (
          <EmptyState
            icon={Waves}
            title="Waiting for baseline samples"
            description="Tidemark draws the waterline and high-water mark as soon as samples arrive."
          />
        ) : (
          <div className="w-full min-w-0">
            <svg
              viewBox="0 0 640 148"
              width="100%"
              height="148"
              role="img"
              tabIndex={0}
              aria-label={`System memory waterline over ${range}. ${analysis.summary}`}
              className="block h-[148px] w-full cursor-crosshair overflow-hidden rounded-lg"
              onPointerMove={handlePointerMove}
              onPointerLeave={() => setActiveIndex(null)}
              onBlur={() => setActiveIndex(null)}
              onKeyDown={handleChartKeyDown}
            >
              <defs>
                <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0%" stopColor="var(--tide)" stopOpacity="0.28" />
                  <stop offset="100%" stopColor="var(--tide)" stopOpacity="0.02" />
                </linearGradient>
              </defs>

              {/* Subtle reference lines */}
              <line
                x1="12"
                y1="74"
                x2="628"
                y2="74"
                stroke="var(--line)"
                strokeWidth="1"
              />
              <line
                x1="12"
                y1="132"
                x2="628"
                y2="132"
                stroke="var(--line)"
                strokeWidth="1"
              />

              {/* Dashed high-water mark */}
              <g
                style={{
                  transform: `translateY(${analysis.hwmY}px)`,
                  transition: "transform 240ms var(--ease-water)",
                }}
              >
                <line
                  x1="12"
                  y1={0}
                  x2="628"
                  y2={0}
                  stroke="var(--warn)"
                  strokeWidth="1.5"
                  strokeDasharray="6 5"
                />
                <text
                  x="624"
                  y={analysis.hwmY < 22 ? 14 : -6}
                  textAnchor="end"
                  fill="var(--warn)"
                  fontSize="11"
                  className="tabular-nums"
                >
                  High-water {formatBytes(analysis.peak)}
                </text>
              </g>

              {/* Waterline fill, trace, and live endpoint beacon */}
              <g key={range}>
                <path
                  d={analysis.areaPath}
                  fill={`url(#${gradientId})`}
                  className="waterline-area-enter"
                />
                <path
                  d={analysis.linePath}
                  pathLength={1}
                  fill="none"
                  stroke="var(--tide)"
                  strokeWidth="2.5"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  className="waterline-draw"
                />
                {!paused ? (
                  <path
                    key={`glint-${range}-${String(refreshToken ?? "")}`}
                    d={analysis.linePath}
                    pathLength={1}
                    fill="none"
                    stroke="var(--text-1)"
                    strokeWidth="2.5"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                    className="waterline-crest-glint"
                  />
                ) : null}
                {!paused && analysis.lastCoord ? (
                  <g className="tide-beacon-dot">
                    <circle
                      cx={analysis.lastCoord.x}
                      cy={analysis.lastCoord.y}
                      r="3.2"
                      fill="none"
                      stroke="var(--tide)"
                      strokeWidth="1.5"
                      className="tide-beacon-ring"
                    />
                    <circle
                      cx={analysis.lastCoord.x}
                      cy={analysis.lastCoord.y}
                      r="3.2"
                      fill="var(--tide)"
                    />
                  </g>
                ) : null}
              </g>
              {activeCoord ? (
                <g pointerEvents="none">
                  <line
                    x1={activeCoord.x}
                    y1="12"
                    x2={activeCoord.x}
                    y2="132"
                    stroke="var(--line-hi)"
                    strokeWidth="1.25"
                    strokeDasharray="3 3"
                  />
                  <circle
                    cx={activeCoord.x}
                    cy={activeCoord.y}
                    r="4.5"
                    fill="var(--ink-0)"
                    stroke="var(--tide)"
                    strokeWidth="2"
                  />
                </g>
              ) : null}
            </svg>

            {activePoint ? (
              <div
                className="tabular-nums mt-2 flex flex-wrap items-center justify-between gap-2 rounded-lg border px-3 py-1.5 text-xs"
                style={{
                  backgroundColor: "var(--ink-1)",
                  borderColor: "var(--line-hi)",
                  color: "var(--text-1)",
                }}
                aria-live="polite"
                data-testid="waterline-scrub-readout"
              >
                <span style={{ color: "var(--tide)" }}>
                  {formatTimeLabel(activePoint.tsUnixS, range)}
                </span>
                <span>
                  Commit {formatBytes(activePoint.commitTotal)} · Free RAM{" "}
                  {formatBytes(activePoint.physAvail)}
                </span>
              </div>
            ) : null}

            <div
              className="tabular-nums mt-1 flex items-center justify-between text-xs"
              style={{ color: "var(--text-3)" }}
            >
              <span>{analysis.startLabel}</span>
              <span>Now ({analysis.endLabel})</span>
            </div>
          </div>
        )}
      </div>
    </section>
  );
}
