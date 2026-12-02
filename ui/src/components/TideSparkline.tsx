import { useId } from "react";
import type { AccessLevel, AppTrend } from "../bindings";

interface TideSparklineProps {
  appKey: string;
  trend: AppTrend;
  access: AccessLevel;
}

function buildValues(appKey: string, trend: AppTrend): number[] {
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

export function TideSparkline({ appKey, trend, access }: TideSparklineProps) {
  const glowId = useId();
  const values = buildValues(appKey, trend);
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
      />
    </svg>
  );
}
