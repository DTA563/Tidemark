import { useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Eye,
  PauseCircle,
  RefreshCw,
  Waves,
} from "lucide-react";
import type { Pulse } from "../bindings";
import { formatBytes } from "../lib/format";
import { useAnimatedNumber } from "../lib/useAnimatedNumber";

export type PulseState = "learning" | "ok" | "watch" | "attention" | "paused";

export function pulseCopy(state: Exclude<PulseState, "paused">): string {
  switch (state) {
    case "learning":
      return "Learning your PC — check back in a few hours.";
    case "ok":
      return "Plenty of room. Nothing is climbing.";
    case "watch":
      return "Keeping an eye on steady memory growth.";
    case "attention":
      return "One app is steadily climbing in the background.";
  }
}

interface PulseSentenceProps {
  pulse: Pulse | null;
  loading: boolean;
  paused: boolean;
  error: string | null;
  onRefresh: () => void;
}

function resolveVisualState(pulse: Pulse | null, paused: boolean): PulseState {
  if (paused) return "paused";
  if (!pulse) return "learning";
  if (pulse.sentence.toLowerCase().includes("learning")) return "learning";
  return pulse.level;
}

export function PulseSentence({
  pulse,
  loading,
  paused,
  error,
  onRefresh,
}: PulseSentenceProps) {
  const [spinCount, setSpinCount] = useState(0);
  const state = resolveVisualState(pulse, paused);

  const badge = (() => {
    switch (state) {
      case "paused":
        return { icon: PauseCircle, label: "Paused", color: "var(--warn)" };
      case "attention":
        return { icon: AlertTriangle, label: "Needs attention", color: "var(--alert)" };
      case "watch":
        return { icon: Eye, label: "Watching", color: "var(--warn)" };
      case "learning":
        return { icon: Waves, label: "Learning", color: "var(--tide)" };
      case "ok":
      default:
        return { icon: CheckCircle2, label: "Steady", color: "var(--ok)" };
    }
  })();

  const BadgeIcon = badge.icon;
  const physUsed = pulse ? Math.max(0, pulse.system.physTotal - pulse.system.physAvail) : 0;
  const animPhysUsed = useAnimatedNumber(physUsed);
  const animPhysAvail = useAnimatedNumber(pulse?.system.physAvail ?? 0);
  const animCommitTotal = useAnimatedNumber(pulse?.system.commitTotal ?? 0);
  const animHighWater = useAnimatedNumber(pulse?.system.highWaterCommit ?? 0);

  return (
    <section className="glass p-6" aria-label="Memory status summary">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <span
          className="surface-solid inline-flex items-center gap-2 px-3 py-1 text-xs font-medium"
          style={{ color: badge.color }}
        >
          <BadgeIcon className="h-3.5 w-3.5" aria-hidden="true" />
          <span>{badge.label}</span>
        </span>

        <div className="flex items-center gap-3">
          <span className="tabular-nums text-xs" style={{ color: "var(--text-2)" }}>
            {pulse ? `Updated ${new Date(pulse.ts).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" })}` : "Sampling…"}
          </span>
          <button
            type="button"
            onClick={() => {
              setSpinCount((c) => c + 1);
              onRefresh();
            }}
            className="btn-tactile surface-solid instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-1.5 px-3 py-1.5 text-xs font-medium hover:border-[var(--line-hi)]"
            style={{ color: "var(--text-1)" }}
          >
            <RefreshCw
              key={spinCount}
              className={spinCount > 0 ? "h-3.5 w-3.5 spin-once" : "h-3.5 w-3.5"}
              aria-hidden="true"
            />
            <span>Refresh</span>
          </button>
        </div>
      </div>

      <div aria-live="polite" aria-atomic="true">
        <h1
          className="mt-4 text-[28px] leading-[1.18] font-semibold tracking-tight sm:text-[36px]"
          style={{ color: "var(--text-1)" }}
        >
          {pulse ? pulse.sentence : pulseCopy("learning")}
        </h1>
      </div>

      <p className="mt-2 text-sm" style={{ color: "var(--text-2)" }}>
        Reads process names and memory only. Never closes anything by itself. No account, no
        internet.
      </p>

      {error ? (
        <p
          role="status"
          className="mt-3 flex items-center gap-2 text-sm font-medium"
          style={{ color: "var(--warn)" }}
        >
          <AlertTriangle className="h-4 w-4 shrink-0" aria-hidden="true" />
          <span>{error}</span>
        </p>
      ) : null}

      {loading && !pulse ? (
        <div className="mt-5 grid grid-cols-2 gap-4 sm:grid-cols-4" aria-hidden="true">
          {[0, 1, 2, 3].map((slot) => (
            <div
              key={slot}
              className="skeleton-shimmer h-12 rounded-lg"
            />
          ))}
        </div>
      ) : pulse ? (
        <dl
          className="mt-5 grid grid-cols-2 gap-4 border-t pt-4 sm:grid-cols-4"
          style={{ borderColor: "var(--line)" }}
        >
          <div>
            <dt className="text-xs" style={{ color: "var(--text-2)" }}>
              Physical in use
            </dt>
            <dd className="tabular-nums mt-1 text-base font-semibold" style={{ color: "var(--text-1)" }}>
              {formatBytes(animPhysUsed)} / {formatBytes(pulse.system.physTotal)}
            </dd>
          </div>
          <div>
            <dt className="text-xs" style={{ color: "var(--text-2)" }}>
              Available
            </dt>
            <dd className="tabular-nums mt-1 text-base font-semibold" style={{ color: "var(--ok)" }}>
              {formatBytes(animPhysAvail)}
            </dd>
          </div>
          <div>
            <dt className="text-xs" style={{ color: "var(--text-2)" }}>
              Commit / Limit
            </dt>
            <dd className="tabular-nums mt-1 text-base font-semibold" style={{ color: "var(--text-1)" }}>
              {formatBytes(animCommitTotal)} / {formatBytes(pulse.system.commitLimit)}
            </dd>
          </div>
          <div>
            <dt className="text-xs" style={{ color: "var(--text-2)" }}>
              High-water mark
            </dt>
            <dd className="tabular-nums mt-1 text-base font-semibold" style={{ color: "var(--tide)" }}>
              {formatBytes(animHighWater)}
            </dd>
          </div>
        </dl>
      ) : null}
    </section>
  );
}
