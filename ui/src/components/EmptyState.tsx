import type { LucideIcon } from "lucide-react";

interface EmptyStateProps {
  icon: LucideIcon;
  title: string;
  description: string;
}

export function EmptyState({ icon: Icon, title, description }: EmptyStateProps) {
  return (
    <div
      className="surface-solid flex items-start gap-3 p-4"
      style={{ borderStyle: "dashed" }}
    >
      <Icon className="mt-0.5 h-4 w-4 shrink-0" style={{ color: "var(--tide)" }} aria-hidden="true" />
      <div>
        <p className="text-sm font-medium" style={{ color: "var(--text-1)" }}>
          {title}
        </p>
        <p className="mt-0.5 text-xs" style={{ color: "var(--text-2)" }}>
          {description}
        </p>
      </div>
    </div>
  );
}
