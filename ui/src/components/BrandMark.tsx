interface BrandMarkProps {
  className?: string;
}

export function BrandMark({ className = "h-5 w-5" }: BrandMarkProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      aria-hidden="true"
      className={className}
    >
      <rect
        x="2.5"
        y="3.5"
        width="19"
        height="17"
        rx="5"
        stroke="var(--line-hi)"
        strokeWidth="1.5"
      />
      <line
        x1="5"
        y1="8.5"
        x2="19"
        y2="8.5"
        stroke="var(--warn)"
        strokeWidth="1.4"
        strokeDasharray="2.5 2.5"
        strokeLinecap="round"
      />
      <path
        d="M4.5 14.5C7.2 12.2 9.4 12.2 12 14.5C14.6 16.8 16.8 16.8 19.5 14.5"
        stroke="var(--tide)"
        strokeWidth="2"
        strokeLinecap="round"
      />
    </svg>
  );
}
