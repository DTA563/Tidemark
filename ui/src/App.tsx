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

export default function App() {
  const status: PulseState = "learning";

  return (
    <main className="mx-auto flex min-h-screen max-w-5xl flex-col gap-6 px-6 py-8">
      <header className="flex items-center justify-between">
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
        <span
          className="surface-solid px-3 py-1 text-xs font-medium"
          style={{ color: "var(--tide)" }}
        >
          Local only · v0.1.0
        </span>
      </header>

      <section className="glass p-6" aria-label="Memory status summary">
        <h1 className="text-3xl font-semibold tracking-tight" style={{ color: "var(--text-1)" }}>
          {pulseCopy(status)}
        </h1>
        <p className="mt-2 text-sm" style={{ color: "var(--text-2)" }}>
          Reads process names and memory only. Never closes anything by itself. No account, no
          internet.
        </p>
      </section>

      <section className="surface-solid p-5" aria-label="Baseline metrics">
        <div className="flex items-baseline justify-between">
          <h2 className="text-sm font-medium" style={{ color: "var(--text-2)" }}>
            Waterline baseline
          </h2>
          <span className="tabular-nums text-xs" style={{ color: "var(--text-3)" }}>
            0.0 GB / 0.0 GB
          </span>
        </div>
        <p className="mt-3 text-sm" style={{ color: "var(--text-3)" }}>
          Waiting for initial Windows memory telemetry (M1).
        </p>
      </section>
    </main>
  );
}
