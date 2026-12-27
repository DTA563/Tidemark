import { Info } from "lucide-react";
import type { SystemMemory } from "../bindings";
import { formatBytes } from "../lib/format";

export function isCommitSqueeze(system: SystemMemory): boolean {
  if (system.commitLimit <= 0 || system.physTotal <= 0) {
    return false;
  }
  const commitRatio = system.commitTotal / system.commitLimit;
  const freePhysRatio = system.physAvail / system.physTotal;
  return commitRatio >= 0.85 && freePhysRatio >= 0.15;
}

interface CommitSqueezeCardProps {
  system: SystemMemory;
}

export function CommitSqueezeCard({ system }: CommitSqueezeCardProps) {
  if (!isCommitSqueeze(system)) {
    return null;
  }

  const commitPct = Math.min(100, Math.round((system.commitTotal / system.commitLimit) * 100));
  const freePhysPct = Math.round((system.physAvail / system.physTotal) * 100);

  return (
    <section
      className="surface-solid p-5"
      aria-label="Commit limit advisor"
      style={{ borderColor: "var(--warn)" }}
    >
      <div className="flex items-start gap-3">
        <Info
          className="mt-0.5 h-5 w-5 shrink-0"
          style={{ color: "var(--warn)" }}
          aria-hidden="true"
        />
        <div className="min-w-0 flex-1">
          <h2 className="text-sm font-semibold" style={{ color: "var(--text-1)" }}>
            Commit limit is tight even though RAM is free
          </h2>
          <p className="mt-1 text-sm leading-relaxed" style={{ color: "var(--text-2)" }}>
            Windows has committed{" "}
            <span className="tabular-nums font-medium" style={{ color: "var(--warn)" }}>
              {commitPct}%
            </span>{" "}
            of its limit ({formatBytes(system.commitTotal)} / {formatBytes(system.commitLimit)})
            while{" "}
            <span className="tabular-nums font-medium" style={{ color: "var(--ok)" }}>
              {formatBytes(system.physAvail)} ({freePhysPct}%)
            </span>{" "}
            of physical RAM is still free. Apps can show &ldquo;Out of memory&rdquo; errors when
            virtual reservations fill a small or fixed pagefile.
          </p>
          <p className="mt-2 text-xs leading-relaxed" style={{ color: "var(--text-3)" }}>
            What to check: restart high-commit apps you don&apos;t need, or verify System →
            Advanced system settings → Performance → Virtual memory is set to &ldquo;Automatically
            manage paging file size&rdquo;.
          </p>
        </div>
      </div>
    </section>
  );
}
