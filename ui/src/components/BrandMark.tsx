import { useId } from "react";

interface BrandMarkProps {
  className?: string;
  flagged?: boolean;
}

export function BrandMark({ className = "h-5 w-5", flagged = false }: BrandMarkProps) {
  const uid = useId().replace(/:/g, "");
  const clipId = `tidemark-porthole-${uid}`;
  const glowId = `tidemark-glow-${uid}`;

  return (
    <svg
      viewBox="0 0 32 32"
      fill="none"
      aria-hidden="true"
      data-flagged={flagged ? "true" : "false"}
      className={className}
    >
      <defs>
        <clipPath id={clipId}>
          <circle cx="16" cy="16" r="12" />
        </clipPath>
        <radialGradient id={glowId} cx="50%" cy="35%" r="55%">
          <stop offset="0%" stopColor="#FFE066" stopOpacity={flagged ? "0.52" : "0"} />
          <stop offset="100%" stopColor="#F2B14C" stopOpacity="0" />
        </radialGradient>
      </defs>

      <circle
        cx="16"
        cy="16"
        r="13.4"
        className="instrument-transition"
        fill={flagged ? "#181306" : "#070B10"}
        stroke={flagged ? "#FFE066" : "#2AA89E"}
        strokeWidth={flagged ? "2.4" : "2.1"}
      />

      <g clipPath={`url(#${clipId})`}>
        {flagged ? (
          <circle
            cx="16"
            cy="12"
            r="11"
            fill={`url(#${glowId})`}
            className="brand-alert-glow"
          />
        ) : null}
        <line
          x1="16"
          y1="5"
          x2="16"
          y2="27"
          stroke={flagged ? "#F2B14C" : "var(--text-3)"}
          strokeWidth="1.2"
          strokeDasharray="2 2"
          opacity="0.45"
        />
        <line
          x1="6.5"
          y1="10.8"
          x2="25.5"
          y2="10.8"
          stroke={flagged ? "#FFE066" : "var(--warn)"}
          strokeWidth="1.4"
          strokeDasharray="2.5 2"
          strokeLinecap="round"
          opacity={flagged ? "1" : "0.85"}
        />
        <polygon
          className="instrument-transition"
          points={
            flagged
              ? "16,5.4 21.4,10.8 16,16.2 10.6,10.8"
              : "16,6.6 20.2,10.8 16,15 11.8,10.8"
          }
          fill={flagged ? "#FFE066" : "var(--warn)"}
        />
        {flagged ? (
          <polygon points="16,8.2 18.6,10.8 16,13.4 13.4,10.8" fill="#FFF7CC" />
        ) : null}
        <g className={flagged ? "brand-wave-flow-flagged" : "brand-wave-flow"}>
          <path
            d={
              flagged
                ? "M0 19.6C4 17.8 8 17.8 12 19.6C16 21.4 20 21.4 24 19.6C28 17.8 32 17.8 36 19.6C40 21.4 44 21.4 48 19.6C52 17.8 56 17.8 60 19.6V30H0Z"
                : "M0 21C4 19.2 8 19.2 12 21C16 22.8 20 22.8 24 21C28 19.2 32 19.2 36 21C40 22.8 44 22.8 48 21C52 19.2 56 19.2 60 21V30H0Z"
            }
            fill={flagged ? "#3DD6C6" : "#1E8F86"}
            fillOpacity="0.34"
          />
          <path
            d={
              flagged
                ? "M0 19.6C4 17.8 8 17.8 12 19.6C16 21.4 20 21.4 24 19.6C28 17.8 32 17.8 36 19.6C40 21.4 44 21.4 48 19.6C52 17.8 56 17.8 60 19.6"
                : "M0 21C4 19.2 8 19.2 12 21C16 22.8 20 22.8 24 21C28 19.2 32 19.2 36 21C40 22.8 44 22.8 48 21C52 19.2 56 19.2 60 21"
            }
            stroke={flagged ? "#62E8D9" : "var(--tide)"}
            strokeWidth="2.4"
            strokeLinecap="round"
          />
        </g>
      </g>
    </svg>
  );
}
