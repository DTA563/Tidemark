import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Home,
  Layers,
  PanelBottom,
  Pause,
  Play,
  Settings as SettingsIcon,
  SlidersHorizontal,
} from "lucide-react";
import type { AppGroup, AppSettings, LeakAlert, Pulse, SnoozedApp } from "./bindings";
import { AdvicePanel } from "./components/AdvicePanel";
import { AlertToast } from "./components/AlertToast";
import { AppDetailView } from "./components/AppDetailView";
import { AppRow } from "./components/AppRow";
import { EmptyState } from "./components/EmptyState";
import { OnboardingModal } from "./components/OnboardingModal";
import { PulseSentence, pulseCopy } from "./components/PulseSentence";
import { SettingsView } from "./components/SettingsView";
import { TitleBar } from "./components/TitleBar";
import { TrayFlyout } from "./components/TrayFlyout";
import { Waterline } from "./components/Waterline";
import {
  clearSnooze,
  formatIpcError,
  getPulse,
  getSettings,
  ignoreApp,
  isPaused,
  listAlerts,
  listSnoozes,
  pauseFor,
  setPaused as setPausedIpc,
  setSettings as setSettingsIpc,
  snoozeApp,
  subscribeAlert,
  subscribePaused,
  subscribePulse,
  wipeData,
} from "./lib/ipc";

export { pulseCopy };

type ActiveView = "home" | "detail" | "settings";

const POLL_INTERVAL_MS = 5000;
const SNOOZE_24H_MINUTES = 24 * 60;

export default function App() {
  const [view, setView] = useState<ActiveView>("home");
  const [selectedAppKey, setSelectedAppKey] = useState<string | null>(null);
  const [pulse, setPulse] = useState<Pulse | null>(null);
  const [alerts, setAlerts] = useState<LeakAlert[]>([]);
  const [dismissedToastIds, setDismissedToastIds] = useState<Set<string>>(() => new Set());
  const [snoozes, setSnoozes] = useState<SnoozedApp[]>([]);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const settingsRef = useRef<AppSettings | null>(null);
  const settingsVersionRef = useRef(0);
  const settingsQueueRef = useRef<Promise<void>>(Promise.resolve());
  const [paused, setPaused] = useState(false);
  const [showAll, setShowAll] = useState(false);
  const [trayOpen, setTrayOpen] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const loadSnapshot = useCallback(async () => {
    try {
      const [nextPulse, nextAlerts, nextPaused] = await Promise.all([
        getPulse(50),
        listAlerts(),
        isPaused(),
      ]);
      setPulse(nextPulse);
      setAlerts(nextAlerts);
      setPaused(nextPaused);
      setError(null);
    } catch {
      setError("I couldn't read memory data just now. Trying again.");
    } finally {
      setLoading(false);
    }
  }, []);

  const loadSettingsAndSnoozes = useCallback(async () => {
    const startVersion = settingsVersionRef.current;
    try {
      const [nextSettings, nextSnoozes] = await Promise.all([getSettings(), listSnoozes()]);
      setSnoozes(nextSnoozes);
      if (settingsVersionRef.current === startVersion) {
        settingsRef.current = nextSettings;
        setSettings(nextSettings);
      }
    } catch {
      // Keep defaults if settings fail to load transiently.
    }
  }, []);

  useEffect(() => {
    void loadSnapshot();
    void loadSettingsAndSnoozes();
    const timer = window.setInterval(() => {
      if (document.visibilityState === "hidden") {
        return;
      }
      void loadSnapshot();
    }, POLL_INTERVAL_MS);

    const handleVisibilityRefresh = () => {
      if (document.visibilityState === "visible") {
        void loadSnapshot();
        void loadSettingsAndSnoozes();
      }
    };
    document.addEventListener("visibilitychange", handleVisibilityRefresh);

    let unsubPulse: (() => void) | undefined;
    let unsubAlert: (() => void) | undefined;
    let unsubPaused: (() => void) | undefined;
    let mounted = true;

    void subscribePulse((nextPulse) => {
      if (mounted) {
        setPulse(nextPulse);
        setError(null);
        setLoading(false);
      }
    }).then((unsub) => {
      if (mounted) unsubPulse = unsub;
      else unsub();
    });

    void subscribeAlert((newAlert) => {
      if (mounted) {
        setAlerts((prev) => {
          const withoutDup = prev.filter((item) => item.id !== newAlert.id);
          return [newAlert, ...withoutDup];
        });
        setDismissedToastIds((prev) => {
          if (!prev.has(newAlert.id)) return prev;
          const next = new Set(prev);
          next.delete(newAlert.id);
          return next;
        });
      }
    }).then((unsub) => {
      if (mounted) unsubAlert = unsub;
      else unsub();
    });

    void subscribePaused((nextPaused) => {
      if (mounted) {
        setPaused(nextPaused);
      }
    }).then((unsub) => {
      if (mounted) unsubPaused = unsub;
      else unsub();
    });

    return () => {
      mounted = false;
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", handleVisibilityRefresh);
      unsubPulse?.();
      unsubAlert?.();
      unsubPaused?.();
    };
  }, [loadSnapshot, loadSettingsAndSnoozes]);

  useEffect(() => {
    const root = document.documentElement;
    if (settings?.reduceTransparency) {
      root.setAttribute("data-reduce-transparency", "true");
    } else {
      root.removeAttribute("data-reduce-transparency");
    }
  }, [settings?.reduceTransparency]);

  useEffect(() => {
    const updateFocus = () => {
      const focused = document.visibilityState !== "hidden" && document.hasFocus();
      document.documentElement.setAttribute("data-window-focused", focused ? "true" : "false");
    };
    updateFocus();
    window.addEventListener("focus", updateFocus);
    window.addEventListener("blur", updateFocus);
    document.addEventListener("visibilitychange", updateFocus);
    return () => {
      window.removeEventListener("focus", updateFocus);
      window.removeEventListener("blur", updateFocus);
      document.removeEventListener("visibilitychange", updateFocus);
    };
  }, []);

  useEffect(() => {
    if (view === "settings") {
      void loadSettingsAndSnoozes();
    }
  }, [view, loadSettingsAndSnoozes]);

  useEffect(() => {
    settingsRef.current = settings;
  }, [settings]);

  const updateSettings = useCallback(
    async (patchOrNext: AppSettings | Partial<AppSettings>) => {
      const run = async () => {
        const previous = settingsRef.current;
        const base: AppSettings = previous ?? {
          onboardingCompleted: true,
          startWithWindows: false,
          reduceTransparency: false,
          expertMode: false,
          sensitivity: "balanced",
          retentionDays: 14,
        };
        const next: AppSettings = { ...base, ...patchOrNext };
        settingsVersionRef.current += 1;
        settingsRef.current = next;
        setSettings(next);
        try {
          await setSettingsIpc(next);
          setError(null);
          if (previous && previous.sensitivity !== next.sensitivity) {
            await loadSnapshot();
          }
        } catch (err) {
          settingsRef.current = previous;
          setSettings(previous);
          const msg = formatIpcError(err, "Couldn't save your settings just now.");
          setError(msg);
          throw new Error(msg);
        }
      };

      const queued = settingsQueueRef.current.then(run, run);
      settingsQueueRef.current = queued.catch(() => {});
      return queued;
    },
    [loadSnapshot],
  );

  const handleCompleteOnboarding = useCallback(
    async (startWithWindows: boolean) => {
      const base: AppSettings = settings ?? {
        onboardingCompleted: false,
        startWithWindows: false,
        reduceTransparency: false,
        expertMode: false,
        sensitivity: "balanced",
        retentionDays: 14,
      };
      await updateSettings({
        ...base,
        onboardingCompleted: true,
        startWithWindows,
      });
    },
    [settings, updateSettings],
  );

  const handleTogglePause = useCallback(async () => {
    const previous = paused;
    const next = !paused;
    setPaused(next);
    try {
      await setPausedIpc(next);
      await loadSnapshot();
    } catch {
      setPaused(previous);
      setError("Couldn't update monitoring state right now.");
    }
  }, [paused, loadSnapshot]);

  const handlePauseOneHourFromTray = useCallback(async () => {
    const previous = paused;
    const next = !paused;
    setPaused(next);
    try {
      if (next) {
        await pauseFor(60);
      } else {
        await setPausedIpc(false);
      }
      await loadSnapshot();
    } catch {
      setPaused(previous);
      setError("Couldn't update monitoring state right now.");
    }
  }, [paused, loadSnapshot]);

  const handleInspectApp = useCallback((appKey: string) => {
    setSelectedAppKey(appKey);
    setView("detail");
    setTrayOpen(false);
  }, []);

  const handleSelectRow = useCallback((app: AppGroup) => {
    setSelectedAppKey(app.key);
    setView("detail");
  }, []);

  const handleSnooze = useCallback(async (appKey: string) => {
    try {
      await snoozeApp(appKey, SNOOZE_24H_MINUTES);
      const [nextAlerts, nextSnoozes, nextPulse] = await Promise.all([
        listAlerts(),
        listSnoozes(),
        getPulse(50),
      ]);
      setAlerts(nextAlerts);
      setSnoozes(nextSnoozes);
      setPulse(nextPulse);
      setError(null);
    } catch (err) {
      setError("Couldn't snooze alerts for that app right now.");
      throw err;
    }
  }, []);

  const handleIgnore = useCallback(async (appKey: string) => {
    try {
      await ignoreApp(appKey);
      const [nextAlerts, nextSnoozes, nextPulse] = await Promise.all([
        listAlerts(),
        listSnoozes(),
        getPulse(50),
      ]);
      setAlerts(nextAlerts);
      setSnoozes(nextSnoozes);
      setPulse(nextPulse);
      setError(null);
    } catch (err) {
      setError("Couldn't ignore that app right now.");
      throw err;
    }
  }, []);

  const handleClearSnooze = useCallback(async (appKey: string) => {
    try {
      await clearSnooze(appKey);
      const [nextAlerts, nextSnoozes, nextPulse] = await Promise.all([
        listAlerts(),
        listSnoozes(),
        getPulse(50),
      ]);
      setAlerts(nextAlerts);
      setSnoozes(nextSnoozes);
      setPulse(nextPulse);
      setError(null);
    } catch {
      setError("Couldn't remove that rule right now.");
    }
  }, []);

  const handleWipeData = useCallback(async () => {
    try {
      await wipeData();
      settingsVersionRef.current += 1;
      setDismissedToastIds(new Set());
      await loadSnapshot();
      const [nextSnoozes, nextSettings] = await Promise.all([listSnoozes(), getSettings()]);
      setSnoozes(nextSnoozes);
      setSettings((prev) => {
        const merged =
          prev?.onboardingCompleted && !nextSettings.onboardingCompleted
            ? { ...nextSettings, onboardingCompleted: true }
            : nextSettings;
        settingsRef.current = merged;
        return merged;
      });
      setError(null);
    } catch (err) {
      setError("Couldn't wipe local history right now.");
      throw err;
    }
  }, [loadSnapshot]);

  const apps = pulse?.top ?? [];
  const expertMode = settings?.expertMode ?? false;
  const visibleApps = showAll ? apps : apps.slice(0, 5);

  const selectedApp = useMemo(() => {
    if (!selectedAppKey) return null;
    return apps.find((item) => item.key === selectedAppKey) ?? null;
  }, [apps, selectedAppKey]);

  useEffect(() => {
    if (view === "detail" && selectedAppKey && pulse && !selectedApp) {
      setView("home");
      setSelectedAppKey(null);
    }
  }, [view, selectedAppKey, pulse, selectedApp]);

  const selectedAlert = useMemo(() => {
    if (!selectedAppKey) return undefined;
    return alerts.find((item) => item.appKey === selectedAppKey);
  }, [alerts, selectedAppKey]);

  const activeToastAlert = useMemo(() => {
    if (view === "detail") {
      return null;
    }
    return alerts.find((item) => !dismissedToastIds.has(item.id)) ?? null;
  }, [alerts, dismissedToastIds, view]);

  const onboardingOpen = settings !== null && !settings.onboardingCompleted;
  const hasLeakAlert = pulse?.level === "attention" || alerts.length > 0;

  return (
    <div className="flex h-screen flex-col overflow-hidden">
      <TitleBar paused={paused} flagged={hasLeakAlert} />

      <div className="min-h-0 flex-1 overflow-y-auto" data-scroll-container="main">
        <div className="mx-auto flex w-full max-w-7xl flex-col gap-5 px-4 py-5 md:flex-row md:items-start md:px-6">
          {/* Narrow left instrument rail */}
          <nav
            aria-label="Primary navigation"
            className="surface-rail flex shrink-0 flex-row flex-wrap items-center justify-between gap-2 p-3 md:sticky md:top-5 md:w-52 md:flex-col md:items-stretch md:justify-start"
          >
          <div className="flex flex-row items-center gap-1.5 md:flex-col md:items-stretch">
            <button
              type="button"
              onClick={() => setView("home")}
              aria-current={view === "home" || view === "detail" ? "page" : undefined}
              className="btn-tactile instrument-transition inline-flex min-h-[36px] cursor-pointer items-center gap-2.5 rounded-xl px-3 py-2 text-left text-sm font-medium"
              style={{
                backgroundColor: view !== "settings" ? "var(--ink-2)" : "transparent",
                color: view !== "settings" ? "var(--tide)" : "var(--text-2)",
                border:
                  view !== "settings"
                    ? "1px solid var(--line-hi)"
                    : "1px solid transparent",
              }}
            >
              <Home className="h-4 w-4 shrink-0" aria-hidden="true" />
              <span>Home</span>
            </button>

            <button
              type="button"
              onClick={() => setView("settings")}
              aria-current={view === "settings" ? "page" : undefined}
              className="btn-tactile instrument-transition inline-flex min-h-[36px] cursor-pointer items-center gap-2.5 rounded-xl px-3 py-2 text-left text-sm font-medium"
              style={{
                backgroundColor: view === "settings" ? "var(--ink-2)" : "transparent",
                color: view === "settings" ? "var(--tide)" : "var(--text-2)",
                border:
                  view === "settings"
                    ? "1px solid var(--line-hi)"
                    : "1px solid transparent",
              }}
            >
              <SettingsIcon className="h-4 w-4 shrink-0" aria-hidden="true" />
              <span>Settings</span>
            </button>

            <button
              type="button"
              onClick={() => setTrayOpen((prev) => !prev)}
              aria-expanded={trayOpen}
              className="btn-tactile instrument-transition inline-flex min-h-[36px] cursor-pointer items-center gap-2.5 rounded-xl px-3 py-2 text-left text-sm font-medium hover:bg-white/[0.04]"
              style={{
                color: trayOpen ? "var(--tide)" : "var(--text-2)",
                border: trayOpen ? "1px solid var(--line-hi)" : "1px solid transparent",
              }}
            >
              <PanelBottom className="h-4 w-4 shrink-0" aria-hidden="true" />
              <span>Tray preview</span>
            </button>
          </div>

          <div className="md:mt-auto md:border-t md:pt-3" style={{ borderColor: "var(--line)" }}>
            <button
              type="button"
              onClick={() => void handleTogglePause()}
              className="btn-tactile surface-solid instrument-transition inline-flex min-h-[36px] w-full cursor-pointer items-center justify-center gap-2 px-3 py-2 text-xs font-medium hover:border-[var(--line-hi)]"
              style={{ color: paused ? "var(--warn)" : "var(--text-1)" }}
            >
              {paused ? (
                <>
                  <Play className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Resume</span>
                </>
              ) : (
                <>
                  <Pause className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Pause monitoring</span>
                </>
              )}
            </button>
          </div>
        </nav>

        {/* Wide main instrument canvas + optional right advice rail */}
        <div className="flex min-w-0 flex-1 flex-col gap-5 lg:flex-row">
          <main className="flex min-w-0 flex-1 flex-col gap-5">
            <div
              key={view === "detail" && selectedApp ? `detail-${selectedApp.key}` : view}
              className="view-enter flex flex-col gap-5"
            >
              {view === "detail" && selectedApp ? (
                <AppDetailView
                  key={selectedApp.key}
                  app={selectedApp}
                  alert={selectedAlert}
                  onBack={() => setView("home")}
                  onSnooze={handleSnooze}
                  onIgnore={handleIgnore}
                />
              ) : view === "settings" ? (
                <SettingsView
                  settings={
                    settings ?? {
                      onboardingCompleted: true,
                      startWithWindows: false,
                      reduceTransparency: false,
                      expertMode: false,
                      sensitivity: "balanced",
                      retentionDays: 14,
                    }
                  }
                  snoozes={snoozes}
                  onUpdateSettings={updateSettings}
                  onClearSnooze={handleClearSnooze}
                  onWipeData={handleWipeData}
                />
              ) : (
                <>
                  <PulseSentence
                    pulse={pulse}
                    loading={loading}
                    paused={paused}
                    error={error}
                    onRefresh={() => void loadSnapshot()}
                  />

                  <Waterline
                    highWaterCommit={pulse?.system.highWaterCommit ?? 0}
                    refreshToken={pulse?.ts}
                    paused={paused}
                  />

                  <section className="surface-solid p-5" aria-label="Grouped processes">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                      <div>
                        <h2 className="text-sm font-medium" style={{ color: "var(--text-2)" }}>
                          Using the most right now
                        </h2>
                        <span className="tabular-nums text-xs" style={{ color: "var(--text-3)" }}>
                          {apps.length} grouped app{apps.length === 1 ? "" : "s"}
                        </span>
                      </div>

                      <div className="flex items-center gap-2">
                        <button
                          type="button"
                          aria-pressed={expertMode}
                          onClick={() => {
                            const base: AppSettings = settings ?? {
                              onboardingCompleted: true,
                              startWithWindows: false,
                              reduceTransparency: false,
                              expertMode: false,
                              sensitivity: "balanced",
                              retentionDays: 14,
                            };
                            void updateSettings({ ...base, expertMode: !expertMode }).catch(() => {});
                          }}
                          className="btn-tactile surface-solid instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-1.5 px-3 py-1 text-xs font-medium hover:border-[var(--line-hi)]"
                          style={{
                            color: expertMode ? "var(--tide)" : "var(--text-2)",
                            backgroundColor: expertMode ? "var(--ink-1)" : "var(--ink-2)",
                          }}
                        >
                          <SlidersHorizontal className="h-3.5 w-3.5" aria-hidden="true" />
                          <span>{expertMode ? "Expert view" : "Simple view"}</span>
                        </button>

                        {apps.length > 5 ? (
                          <button
                            type="button"
                            onClick={() => setShowAll((prev) => !prev)}
                            className="btn-tactile surface-solid instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-1.5 px-3 py-1 text-xs font-medium hover:border-[var(--line-hi)]"
                            style={{ color: "var(--text-1)" }}
                          >
                            <Layers className="h-3.5 w-3.5" aria-hidden="true" />
                            <span>{showAll ? "Show top 5" : `Show all (${apps.length})`}</span>
                          </button>
                        ) : null}
                      </div>
                    </div>

                    {!loading && apps.length === 0 ? (
                      <div className="mt-4">
                        <EmptyState
                          icon={Layers}
                          title="No readable apps in this sample"
                          description="Tidemark will populate this list as soon as process metrics are available."
                        />
                      </div>
                    ) : null}

                    {apps.length > 0 ? (
                      <div className="mt-4 overflow-x-auto">
                        <table className="w-full border-collapse text-left text-sm">
                          <thead>
                            <tr
                              className="border-b text-xs"
                              style={{ borderColor: "var(--line)", color: "var(--text-3)" }}
                            >
                              <th className="py-2 pr-4 font-medium">App</th>
                              <th className="py-2 pr-4 font-medium">Trend</th>
                              {expertMode ? (
                                <th className="py-2 pr-4 text-right font-medium">Procs</th>
                              ) : null}
                              <th className="py-2 pr-4 text-right font-medium">Memory</th>
                              {expertMode ? (
                                <th className="py-2 text-right font-medium">Commit</th>
                              ) : null}
                            </tr>
                          </thead>
                          <tbody>
                            {visibleApps.map((app, idx) => (
                              <AppRow
                                key={app.key}
                                app={app}
                                index={idx}
                                expertMode={expertMode}
                                onSelect={handleSelectRow}
                              />
                            ))}
                          </tbody>
                        </table>
                      </div>
                    ) : null}
                  </section>
                </>
              )}
            </div>
          </main>

          {/* Optional right advice rail: rendered ONLY when an alert is active */}
          {view === "home" && alerts.length > 0 ? (
            <AdvicePanel
              alerts={alerts}
              apps={apps}
              onInspect={handleInspectApp}
              onSnooze={(key) => void handleSnooze(key).catch(() => {})}
              onIgnore={(key) => void handleIgnore(key).catch(() => {})}
            />
          ) : null}
        </div>
      </div>
      </div>

      <AlertToast
        alert={activeToastAlert}
        apps={apps}
        onInspect={handleInspectApp}
        onSnooze={(key) => void handleSnooze(key).catch(() => {})}
        onIgnore={(key) => void handleIgnore(key).catch(() => {})}
        onDismiss={() => {
          if (activeToastAlert) {
            setDismissedToastIds((prev) => {
              const next = new Set(prev);
              next.add(activeToastAlert.id);
              return next;
            });
          }
        }}
      />

      <TrayFlyout
        open={trayOpen}
        pulse={pulse}
        paused={paused}
        onClose={() => setTrayOpen(false)}
        onOpenHome={() => {
          setView("home");
          setTrayOpen(false);
        }}
        onTogglePause={() => void handlePauseOneHourFromTray()}
      />

      <OnboardingModal open={onboardingOpen} onComplete={handleCompleteOnboarding} />
    </div>
  );
}
