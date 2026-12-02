import { useCallback, useEffect, useState } from "react";
import type { Pulse } from "./bindings";
import { formatBytes } from "./lib/format";
import { getPulse, isTauriRuntime } from "./lib/ipc";

export type PulseState = "learning" | "ok" | "watch" | "attention";

export function pulseCopy(state: PulseState): string {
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

const POLL_INTERVAL_MS = 5000;

export default function App() {
  const [pulse, setPulse] = useState<Pulse | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const loadPulse = useCallback(async () => {
    try {
      const next = await getPulse(50);
      setPulse(next);
      setError(null);
    } catch {
      setError("I couldn't read memory data just now. Trying again.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadPulse();
    const timer = window.setInterval(() => {
      void loadPulse();
    }, POLL_INTERVAL_MS);
    return () => window.clearInterval(timer);
  }, [loadPulse]);

  const physUsed = pulse
    ? Math.max(0, pulse.system.physTotal - pulse.system.physAvail)
    : 0;

  return (
    <main className="mx-auto flex min-h-screen max-w-5xl flex-col gap-6 px-6 py-8">
      <header className="flex items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          <span
            aria-hidden="true"
            className="inline-block h-3 w-3 rounded-full"
            style={{ backgroundColor: "var(--tide)" }}
          />
          <span className="text-sm font-medium tracking-wide" style={{ color: "var(--text-2)" }}>
            Tidemark
          </span>
        </div>

        <div className="flex items-center gap-3">
          <span
            className="surface-solid px-3 py-1.5 text-xs font-medium"
            style={{ color: "var(--tide)" }}
          >
            {isTauriRuntime() ? "Local · Live Windows" : "Local · Preview"}
          </span>
          <button
            type="button"
            onClick={() => void loadPulse()}
            className="surface-solid min-h-[34px] cursor-pointer px-3.5 py-1.5 text-xs font-medium transition-colors"
            style={{ color: "var(--text-1)" }}
          >
            Refresh
          </button>
        </div>
      </header>

      <section className="glass p-6" aria-label="Memory status summary" aria-live="polite">
        <h1 className="text-3xl font-semibold tracking-tight" style={{ color: "var(--text-1)" }}>
          {pulse ? pulse.sentence : pulseCopy("learning")}
        </h1>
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
            <span aria-hidden="true">▲</span>
            <span>{error}</span>
          </p>
        ) : null}
      </section>

      <section className="surface-solid p-5" aria-label="System memory summary">
        <div className="flex flex-wrap items-baseline justify-between gap-2">
          <h2 className="text-sm font-medium" style={{ color: "var(--text-2)" }}>
            System memory
          </h2>
          <span className="tabular-nums text-xs" style={{ color: "var(--text-3)" }}>
            {pulse ? `Updated ${pulse.ts}` : "Sampling…"}
          </span>
        </div>

        {loading && !pulse ? (
          <div className="mt-4 grid grid-cols-2 gap-4 sm:grid-cols-4" aria-hidden="true">
            {[0, 1, 2, 3].map((slot) => (
              <div
                key={slot}
                className="h-12 rounded-lg"
                style={{ backgroundColor: "var(--ink-1)" }}
              />
            ))}
          </div>
        ) : pulse ? (
          <dl className="mt-4 grid grid-cols-2 gap-4 sm:grid-cols-4">
            <div>
              <dt className="text-xs" style={{ color: "var(--text-3)" }}>
                Physical in use
              </dt>
              <dd className="tabular-nums mt-1 text-base font-semibold" style={{ color: "var(--text-1)" }}>
                {formatBytes(physUsed)} / {formatBytes(pulse.system.physTotal)}
              </dd>
            </div>
            <div>
              <dt className="text-xs" style={{ color: "var(--text-3)" }}>
                Available
              </dt>
              <dd className="tabular-nums mt-1 text-base font-semibold" style={{ color: "var(--ok)" }}>
                {formatBytes(pulse.system.physAvail)}
              </dd>
            </div>
            <div>
              <dt className="text-xs" style={{ color: "var(--text-3)" }}>
                Commit / Limit
              </dt>
              <dd className="tabular-nums mt-1 text-base font-semibold" style={{ color: "var(--text-1)" }}>
                {formatBytes(pulse.system.commitTotal)} / {formatBytes(pulse.system.commitLimit)}
              </dd>
            </div>
            <div>
              <dt className="text-xs" style={{ color: "var(--text-3)" }}>
                High-water mark
              </dt>
              <dd className="tabular-nums mt-1 text-base font-semibold" style={{ color: "var(--tide)" }}>
                {formatBytes(pulse.system.highWaterCommit)}
              </dd>
            </div>
          </dl>
        ) : null}
      </section>

      <section className="surface-solid p-5" aria-label="Grouped processes">
        <div className="flex items-baseline justify-between gap-2">
          <h2 className="text-sm font-medium" style={{ color: "var(--text-2)" }}>
            Using the most right now
          </h2>
          <span className="tabular-nums text-xs" style={{ color: "var(--text-3)" }}>
            {pulse ? `${pulse.top.length} apps` : "0 apps"}
          </span>
        </div>

        {!loading && pulse && pulse.top.length === 0 ? (
          <p className="mt-4 text-sm" style={{ color: "var(--text-3)" }}>
            No readable apps found in this sample.
          </p>
        ) : null}

        {pulse && pulse.top.length > 0 ? (
          <div className="mt-4 overflow-x-auto">
            <table className="w-full border-collapse text-left text-sm">
              <thead>
                <tr className="border-b" style={{ borderColor: "var(--line)", color: "var(--text-3)" }}>
                  <th className="py-2 pr-4 font-medium">App</th>
                  <th className="py-2 pr-4 text-right font-medium">Procs</th>
                  <th className="py-2 pr-4 text-right font-medium">Memory</th>
                  <th className="py-2 pr-4 text-right font-medium">Commit</th>
                  <th className="py-2 font-medium">Notes</th>
                </tr>
              </thead>
              <tbody>
                {pulse.top.map((app) => (
                  <tr
                    key={app.key}
                    className="border-b last:border-b-0"
                    style={{ borderColor: "var(--line)" }}
                  >
                    <td className="py-2.5 pr-4 font-medium" style={{ color: "var(--text-1)" }}>
                      {app.name}
                    </td>
                    <td className="tabular-nums py-2.5 pr-4 text-right" style={{ color: "var(--text-2)" }}>
                      {app.procCount}
                    </td>
                    <td className="tabular-nums py-2.5 pr-4 text-right" style={{ color: "var(--text-1)" }}>
                      {formatBytes(app.privateWsBytes)}
                    </td>
                    <td className="tabular-nums py-2.5 pr-4 text-right" style={{ color: "var(--text-2)" }}>
                      {formatBytes(app.commitBytes)}
                    </td>
                    <td className="py-2.5 text-xs" style={{ color: "var(--text-3)" }}>
                      <span className="inline-flex flex-wrap items-center gap-2">
                        {app.isForeground ? (
                          <span style={{ color: "var(--tide)" }}>Active</span>
                        ) : null}
                        {app.protected ? <span>System</span> : null}
                        {app.access === "limited" ? (
                          <span title="Windows doesn't let us read this one.">
                            🔒 Limited
                          </span>
                        ) : null}
                        {!app.protected && app.access === "full" && !app.isForeground ? (
                          <span>Watching</span>
                        ) : null}
                      </span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : null}
      </section>
    </main>
  );
}
