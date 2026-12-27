import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  Check,
  Copy,
  Home,
  Layers,
  PanelBottom,
  Pause,
  Play,
  Search,
  Settings as SettingsIcon,
  SlidersHorizontal,
} from "lucide-react";
import type { AppGroup, AppSettings, LeakAlert, Pulse, SnoozedApp, StartupImpact } from "./bindings";
import { AdvicePanel } from "./components/AdvicePanel";
import { AlertToast } from "./components/AlertToast";
import { AppDetailView } from "./components/AppDetailView";
import { AppRow } from "./components/AppRow";
import { CommitSqueezeCard } from "./components/CommitSqueezeCard";
import { EmptyState } from "./components/EmptyState";
import { OnboardingModal } from "./components/OnboardingModal";
import { PulseSentence, pulseCopy } from "./components/PulseSentence";
import { SettingsView } from "./components/SettingsView";
import { StartupImpactPanel } from "./components/StartupImpactPanel";
import { TitleBar } from "./components/TitleBar";
import { TrayFlyout } from "./components/TrayFlyout";
import { Waterline } from "./components/Waterline";
import { buildHomeDiagnosticSummary, copyTextToClipboard } from "./lib/summary";
import {
  clearSnooze,
  formatIpcError,
  getPulse,
  getSettings,
  getStartupImpact,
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
type SortMode = "memory" | "commit" | "climbing";

const POLL_INTERVAL_MS = 5000;
const SNOOZE_24H_MINUTES = 24 * 60;

export default function App() {
  const [view, setView] = useState<ActiveView>("home");
  const [selectedAppKey, setSelectedAppKey] = useState<string | null>(null);
  const [pulse, setPulse] = useState<Pulse | null>(null);
  const [alerts, setAlerts] = useState<LeakAlert[]>([]);
  const [dismissedToastIds, setDismissedToastIds] = useState<Set<string>>(() => new Set());
  const [snoozes, setSnoozes] = useState<SnoozedApp[]>([]);
  const [startupImpact, setStartupImpact] = useState<StartupImpact | null>(null);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const settingsRef = useRef<AppSettings | null>(null);
  const settingsVersionRef = useRef(0);
  const settingsQueueRef = useRef<Promise<void>>(Promise.resolve());
  const [paused, setPaused] = useState(false);
  const [showAll, setShowAll] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [sortMode, setSortMode] = useState<SortMode>("memory");
  const [summaryCopied, setSummaryCopied] = useState(false);
  const [trayOpen, setTrayOpen] = useState(false);
  const navGroupRef = useRef<HTMLDivElement | null>(null);
  const homeNavRef = useRef<HTMLButtonElement | null>(null);
  const settingsNavRef = useRef<HTMLButtonElement | null>(null);
  const [navPill, setNavPill] = useState<{ top: number; height: number }>({ top: 0, height: 0 });
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const measureNavPill = useCallback(() => {
    const activeBtn = view === "settings" ? settingsNavRef.current : homeNavRef.current;
    if (!activeBtn) {
      setNavPill({ top: 0, height: 0 });
      return;
    }
    const top = activeBtn.offsetTop;
    const height = activeBtn.offsetHeight;
    setNavPill((prev) => (prev.top === top && prev.height === height ? prev : { top, height }));
  }, [view]);

  useLayoutEffect(() => {
    measureNavPill();
    if (typeof ResizeObserver === "undefined" || !navGroupRef.current) {
      return;
    }
    const ro = new ResizeObserver(() => measureNavPill());
    ro.observe(navGroupRef.current);
    return () => ro.disconnect();
  }, [measureNavPill]);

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
      const [nextSettings, nextSnoozes, nextStartup] = await Promise.all([
        getSettings(),
        listSnoozes(),
        getStartupImpact(),
      ]);
      setSnoozes(nextSnoozes);
      setStartupImpact(nextStartup);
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
          alertSound: false,
          weeklyDigest: false,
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
        alertSound: false,
        weeklyDigest: false,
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

  const filteredAndSortedApps = useMemo(() => {
    const query = searchQuery.trim().toLowerCase();
    const filtered = query
      ? apps.filter((item) => item.name.toLowerCase().includes(query))
      : apps;
    if (sortMode === "memory") {
      return filtered;
    }
    const trendRank: Record<AppGroup["trend"], number> = {
      rising: 0,
      steady: 1,
      learning: 2,
      falling: 3,
    };
    return [...filtered].sort((a, b) => {
      if (sortMode === "commit") {
        return b.commitBytes - a.commitBytes;
      }
      const rankDiff = trendRank[a.trend] - trendRank[b.trend];
      if (rankDiff !== 0) return rankDiff;
      return b.commitBytes - a.commitBytes;
    });
  }, [apps, searchQuery, sortMode]);

  const visibleApps =
    showAll || searchQuery.trim().length > 0
      ? filteredAndSortedApps
      : filteredAndSortedApps.slice(0, 5);

  const handleCopyHomeSummary = useCallback(async () => {
    if (!pulse) return;
    const ok = await copyTextToClipboard(buildHomeDiagnosticSummary(pulse, alerts));
    if (ok) {
      setSummaryCopied(true);
      window.setTimeout(() => setSummaryCopied(false), 2000);
    } else {
      setError("Couldn't copy summary to the clipboard right now.");
    }
  }, [pulse, alerts]);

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
          <div ref={navGroupRef} className="relative flex flex-row items-center gap-1.5 md:flex-col md:items-stretch">
            {navPill.height > 0 ? (
              <span
                aria-hidden="true"
                className="pointer-events-none absolute right-0 left-0 z-0 hidden rounded-xl md:block"
                style={{
                  backgroundColor: "var(--ink-2)",
                  border: "1px solid var(--line-hi)",
                  height: `${navPill.height}px`,
                  transform: `translateY(${navPill.top}px)`,
                  transition: "transform 200ms var(--ease-water), height 200ms var(--ease-water)",
                }}
              />
            ) : null}
            <button
              ref={homeNavRef}
              type="button"
              onClick={() => setView("home")}
              aria-current={view === "home" || view === "detail" ? "page" : undefined}
              className={`btn-tactile instrument-transition relative z-10 inline-flex min-h-[36px] cursor-pointer items-center gap-2.5 rounded-xl border px-3 py-2 text-left text-sm font-medium ${
                view !== "settings"
                  ? navPill.height > 0
                    ? "border-[var(--line-hi)] bg-[var(--ink-2)] md:border-transparent md:bg-transparent"
                    : "border-[var(--line-hi)] bg-[var(--ink-2)]"
                  : "border-transparent bg-transparent"
              }`}
              style={{
                color: view !== "settings" ? "var(--tide)" : "var(--text-2)",
              }}
            >
              <Home className="h-4 w-4 shrink-0" aria-hidden="true" />
              <span>Home</span>
            </button>

            <button
              ref={settingsNavRef}
              type="button"
              onClick={() => setView("settings")}
              aria-current={view === "settings" ? "page" : undefined}
              className={`group btn-tactile instrument-transition relative z-10 inline-flex min-h-[36px] cursor-pointer items-center gap-2.5 rounded-xl border px-3 py-2 text-left text-sm font-medium ${
                view === "settings"
                  ? navPill.height > 0
                    ? "border-[var(--line-hi)] bg-[var(--ink-2)] md:border-transparent md:bg-transparent"
                    : "border-[var(--line-hi)] bg-[var(--ink-2)]"
                  : "border-transparent bg-transparent"
              }`}
              style={{
                color: view === "settings" ? "var(--tide)" : "var(--text-2)",
              }}
            >
              <SettingsIcon className="nav-gear-icon h-4 w-4 shrink-0" aria-hidden="true" />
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
                      alertSound: false,
                      weeklyDigest: false,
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

                  {pulse ? <CommitSqueezeCard system={pulse.system} /> : null}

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
                          {filteredAndSortedApps.length} grouped app
                          {filteredAndSortedApps.length === 1 ? "" : "s"}
                          {searchQuery.trim() ? ` matching "${searchQuery.trim()}"` : ""}
                        </span>
                      </div>

                      <div className="flex flex-wrap items-center gap-2">
                        {pulse ? (
                          <button
                            type="button"
                            onClick={() => void handleCopyHomeSummary()}
                            className="btn-tactile surface-solid instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-1.5 px-3 py-1 text-xs font-medium hover:border-[var(--line-hi)]"
                            style={{ color: summaryCopied ? "var(--ok)" : "var(--text-2)" }}
                          >
                            {summaryCopied ? (
                              <Check className="h-3.5 w-3.5" aria-hidden="true" />
                            ) : (
                              <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                            )}
                            <span>{summaryCopied ? "Copied" : "Copy summary"}</span>
                          </button>
                        ) : null}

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
                              alertSound: false,
                              weeklyDigest: false,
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

                        {filteredAndSortedApps.length > 5 && searchQuery.trim().length === 0 ? (
                          <button
                            type="button"
                            onClick={() => setShowAll((prev) => !prev)}
                            className="btn-tactile surface-solid instrument-transition inline-flex min-h-[32px] cursor-pointer items-center gap-1.5 px-3 py-1 text-xs font-medium hover:border-[var(--line-hi)]"
                            style={{ color: "var(--text-1)" }}
                          >
                            <Layers className="h-3.5 w-3.5" aria-hidden="true" />
                            <span>
                              {showAll
                                ? "Show top 5"
                                : `Show all (${filteredAndSortedApps.length})`}
                            </span>
                          </button>
                        ) : null}
                      </div>
                    </div>

                    {apps.length > 0 ? (
                      <div className="mt-3 flex flex-wrap items-center gap-2">
                        <div className="relative min-w-0 flex-1 sm:max-w-xs">
                          <Search
                            className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2"
                            style={{ color: "var(--text-3)" }}
                            aria-hidden="true"
                          />
                          <input
                            type="search"
                            value={searchQuery}
                            onChange={(e) => setSearchQuery(e.target.value)}
                            placeholder="Filter apps..."
                            aria-label="Filter apps"
                            className="min-h-[32px] w-full rounded-lg border py-1 pr-3 pl-8 text-xs"
                            style={{
                              backgroundColor: "var(--ink-1)",
                              borderColor: "var(--line)",
                              color: "var(--text-1)",
                            }}
                          />
                        </div>

                        <label className="sr-only" htmlFor="app-sort-mode">
                          Sort apps by
                        </label>
                        <select
                          id="app-sort-mode"
                          value={sortMode}
                          onChange={(e) => setSortMode(e.target.value as SortMode)}
                          className="min-h-[32px] cursor-pointer rounded-lg border px-2.5 py-1 text-xs font-medium"
                          style={{
                            backgroundColor: "var(--ink-1)",
                            borderColor: "var(--line)",
                            color: "var(--text-2)",
                          }}
                        >
                          <option value="memory">Sort: Memory</option>
                          <option value="commit">Sort: Commit</option>
                          <option value="climbing">Sort: Climbing</option>
                        </select>
                      </div>
                    ) : null}

                    {!loading && apps.length === 0 ? (
                      <div className="mt-4">
                        <EmptyState
                          icon={Layers}
                          title="No readable apps in this sample"
                          description="Tidemark will populate this list as soon as process metrics are available."
                        />
                      </div>
                    ) : !loading && visibleApps.length === 0 ? (
                      <div className="mt-4">
                        <EmptyState
                          icon={Search}
                          title="No matching apps"
                          description={`No running apps match "${searchQuery.trim()}". Clear the filter to see all apps.`}
                        />
                      </div>
                    ) : null}

                    {visibleApps.length > 0 ? (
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

                  <StartupImpactPanel
                    impact={startupImpact}
                    onInspectApp={handleInspectApp}
                  />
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
