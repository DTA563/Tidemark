import { useId } from "react";
import type { AccessLevel, AppTrend } from "../bindings";

interface TideSparklineProps {
  appKey: string;
  trend: AppTrend;
  access: AccessLevel;
  points?: number[];
}

function buildFallbackValues(appKey: string, trend: AppTrend): number[] {
  let seed = 0;
  for (let i = 0; i < appKey.length; i += 1) {
    seed = (seed * 31 + appKey.charCodeAt(i)) % 997;
  }

  const count = 10;
  return Array.from({ length: count }, (_, idx) => {
    const t = idx / (count - 1);
    const jitter = Math.sin(seed * 0.1 + idx * 1.1) * 1.4;
    switch (trend) {
      case "rising":
        return Math.min(18, Math.max(2, 15 - t * 11 + jitter * 0.6));
      case "falling":
        return Math.min(18, Math.max(2, 5 + t * 10 + jitter * 0.6));
      case "learning":
        return 11 + Math.sin(idx * 0.9) * 1.1;
      case "steady":
      default:
        return 10 + jitter * 0.85;
    }
  });
}

function normalizeRealPoints(points: number[]): number[] {
  const minRaw = Math.min(...points);
  const maxRaw = Math.max(...points);
  const minSpan = 32 * 1024 * 1024;
  const span = Math.max(maxRaw - minRaw, minSpan);
  const mid = (minRaw + maxRaw) / 2;
  const low = mid - span / 2;
  return points.map((value) => {
    const norm = Math.min(1, Math.max(0, (value - low) / span));
    return 17 - norm * 14;
  });
}

export function TideSparkline({ appKey, trend, access, points }: TideSparklineProps) {
  const glowId = useId();
  const hasRealSeries =
    Array.isArray(points) && points.length >= 2 && access === "full" && trend !== "learning";
  const values = hasRealSeries ? normalizeRealPoints(points) : buildFallbackValues(appKey, trend);
  const width = 72;
  const height = 20;
  const step = (width - 4) / (values.length - 1);

  const linePath = values
    .map((y, idx) => `${idx === 0 ? "M" : "L"}${(2 + idx * step).toFixed(1)},${y.toFixed(1)}`)
    .join(" ");

  const areaPath = `${linePath} L${(width - 2).toFixed(1)},${height} L2,${height} Z`;
  const isRising = trend === "rising" && access === "full";
  const stroke = isRising
    ? "var(--warn)"
    : access === "limited"
      ? "var(--text-3)"
      : "var(--tide)";

  return (
    <svg
      width={72}
      height={20}
      viewBox="0 0 72 20"
      aria-hidden="true"
      className="shrink-0 overflow-visible"
      style={
        isRising
          ? { filter: "drop-shadow(0 2px 6px rgba(242, 177, 76, 0.45))" }
          : undefined
      }
    >
      {isRising ? (
        <defs>
          <linearGradient id={glowId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="var(--warn)" stopOpacity="0.32" />
            <stop offset="100%" stopColor="var(--warn)" stopOpacity="0.02" />
          </linearGradient>
        </defs>
      ) : null}
      {isRising ? <path d={areaPath} fill={`url(#${glowId})`} /> : null}
      <path
        d={linePath}
        fill="none"
        stroke={stroke}
        strokeWidth="1.75"
        strokeLinecap="round"
        strokeLinejoin="round"
        strokeDasharray={trend === "learning" ? "3 2" : undefined}
        className={trend === "learning" ? "sparkline-learning-march" : undefined}
      />
      {isRising ? (
        <g>
          <circle
            cx={width - 2}
            cy={values[values.length - 1]}
            r="2.4"
            fill="none"
            stroke="var(--warn)"
            strokeWidth="1"
            className="tide-beacon-ring"
          />
          <circle cx={width - 2} cy={values[values.length - 1]} r="2.2" fill="var(--warn)" />
        </g>
      ) : null}
    </svg>
  );
}
