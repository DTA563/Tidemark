import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppBaseline,
  AppGroup,
  AppHistory,
  AppSettings,
  HistoryRange,
  LeakAlert,
  Pulse,
  SnoozedApp,
  StartupImpact,
  SystemHistory,
} from "../bindings";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && typeof window.__TAURI_INTERNALS__ !== "undefined";
}

function isMockMode(): boolean {
  return import.meta.env.VITE_MOCK_IPC === "1" || !isTauriRuntime();
}

export function getUrlFlag(name: string): boolean {
  if (typeof window === "undefined") {
    return false;
  }
  const params = new URLSearchParams(window.location.search);
  const val = params.get(name);
  return val === "1" || val === "true";
}

const GB = 1024 * 1024 * 1024;
const MB = 1024 * 1024;

const DEFAULT_SETTINGS: AppSettings = {
  onboardingCompleted: false,
  startWithWindows: false,
  reduceTransparency: false,
  expertMode: false,
  sensitivity: "balanced",
  retentionDays: 14,
  alertSound: false,
  weeklyDigest: false,
};

const SETTINGS_STORAGE_KEY = "tidemark.mock.settings.v1";

interface MockState {
  settings: AppSettings;
  snoozes: SnoozedApp[];
  paused: boolean;
  wiped: boolean;
}

function loadPersistedMockSettings(): AppSettings {
  if (typeof window === "undefined" || !window.localStorage) {
    return { ...DEFAULT_SETTINGS };
  }
  try {
    const raw = window.localStorage.getItem(SETTINGS_STORAGE_KEY);
    if (!raw) {
      return { ...DEFAULT_SETTINGS };
    }
    const parsed = JSON.parse(raw) as Partial<AppSettings>;
    return { ...DEFAULT_SETTINGS, ...parsed };
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

function savePersistedMockSettings(settings: AppSettings): void {
  if (typeof window === "undefined" || !window.localStorage) {
    return;
  }
  try {
    window.localStorage.setItem(SETTINGS_STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // Ignore storage quota or private mode failures.
  }
}

let mockState: MockState = {
  settings: loadPersistedMockSettings(),
  snoozes: [],
  paused: false,
  wiped: false,
};

export function resetMockIpcState(): void {
  if (typeof window !== "undefined" && window.localStorage) {
    try {
      window.localStorage.removeItem(SETTINGS_STORAGE_KEY);
    } catch {
      // Ignore storage errors in tests.
    }
  }
  mockState = {
    settings: { ...DEFAULT_SETTINGS },
    snoozes: [],
    paused: false,
    wiped: false,
  };
}

const MOCK_SLACK_KEY = "c:\\users\\user\\appdata\\local\\slack\\slack.exe";

const BASE_APPS: AppGroup[] = [
  {
    key: "c:\\program files\\google\\chrome\\application\\chrome.exe",
    name: "chrome.exe",
    procCount: 14,
    commitBytes: 2.4 * GB,
    privateWsBytes: 2.1 * GB,
    trend: "steady",
    isForeground: true,
    protected: false,
    access: "full",
    sparkline: [
      2.36 * GB,
      2.39 * GB,
      2.38 * GB,
      2.41 * GB,
      2.40 * GB,
      2.39 * GB,
      2.42 * GB,
      2.40 * GB,
    ],
    delta1hBytes: 40 * MB,
  },
  {
    key: "c:\\users\\user\\appdata\\local\\programs\\microsoft vs code\\code.exe",
    name: "Code.exe",
    procCount: 8,
    commitBytes: 1.3 * GB,
    privateWsBytes: 1.1 * GB,
    trend: "steady",
    isForeground: false,
    protected: false,
    access: "full",
    sparkline: [1.28 * GB, 1.29 * GB, 1.31 * GB, 1.30 * GB, 1.29 * GB, 1.31 * GB, 1.30 * GB],
    delta1hBytes: 18 * MB,
  },
  {
    key: MOCK_SLACK_KEY,
    name: "Slack.exe",
    procCount: 6,
    commitBytes: 1.45 * GB,
    privateWsBytes: 1.18 * GB,
    trend: "steady",
    isForeground: false,
    protected: false,
    access: "full",
    sparkline: [1.44 * GB, 1.45 * GB, 1.44 * GB, 1.46 * GB, 1.45 * GB, 1.45 * GB, 1.45 * GB],
    delta1hBytes: 12 * MB,
  },
  {
    key: "c:\\program files\\nodejs\\node.exe",
    name: "node.exe",
    procCount: 3,
    commitBytes: 760 * MB,
    privateWsBytes: 620 * MB,
    trend: "steady",
    isForeground: false,
    protected: false,
    access: "full",
    sparkline: [750 * MB, 765 * MB, 758 * MB, 762 * MB, 756 * MB, 764 * MB, 760 * MB],
    delta1hBytes: 8 * MB,
  },
  {
    key: "svchost.exe",
    name: "svchost.exe",
    procCount: 62,
    commitBytes: 820 * MB,
    privateWsBytes: 640 * MB,
    trend: "steady",
    isForeground: false,
    protected: true,
    access: "limited",
    sparkline: [],
    delta1hBytes: null,
  },
  {
    key: "c:\\windows\\explorer.exe",
    name: "explorer.exe",
    procCount: 2,
    commitBytes: 340 * MB,
    privateWsBytes: 260 * MB,
    trend: "steady",
    isForeground: false,
    protected: false,
    access: "full",
    sparkline: [338 * MB, 341 * MB, 340 * MB, 339 * MB, 342 * MB, 340 * MB],
    delta1hBytes: 0,
  },
  {
    key: "c:\\users\\user\\appdata\\local\\microsoft\\teams\\teams.exe",
    name: "Teams.exe",
    procCount: 5,
    commitBytes: 510 * MB,
    privateWsBytes: 410 * MB,
    trend: "falling",
    isForeground: false,
    protected: false,
    access: "full",
    sparkline: [610 * MB, 590 * MB, 575 * MB, 558 * MB, 540 * MB, 524 * MB, 510 * MB],
    delta1hBytes: -140 * MB,
  },
];

function getActiveMockAlerts(): LeakAlert[] {
  if (!getUrlFlag("mockAlert") || mockState.wiped || mockState.paused) {
    return [];
  }
  const now = Date.now();
  const hiddenKeys = new Set(
    mockState.snoozes
      .filter((entry) => entry.mode === "ignored" || !entry.untilTs || Date.parse(entry.untilTs) > now)
      .map((entry) => entry.appKey),
  );
  if (hiddenKeys.has(MOCK_SLACK_KEY)) {
    return [];
  }
  return [
    {
      id: "mock-alert-slack",
      appKey: MOCK_SLACK_KEY,
      since: new Date(Date.now() - 120 * 60 * 1000).toISOString(),
      slopeBytesPerHour: 450 * MB,
      growthBytes: 900 * MB,
      windowMinutes: 120,
      confidence: "high",
      ruleId: "steady_private_growth_2h",
    },
  ];
}

export function createMockPulse(limit = 50): Pulse {
  const alerts = getActiveMockAlerts();
  const hasAlert = alerts.length > 0;
  const isSqueeze = getUrlFlag("mockSqueeze") && !mockState.wiped && !mockState.paused;
  const alertedKeys = new Set(alerts.map((a) => a.appKey));

  const top = BASE_APPS.map((app) => {
    if (mockState.wiped) {
      return { ...app, trend: "learning" as const, sparkline: [], delta1hBytes: null };
    }
    if (alertedKeys.has(app.key)) {
      return {
        ...app,
        trend: "rising" as const,
        sparkline: [
          0.75 * GB,
          0.86 * GB,
          0.98 * GB,
          1.09 * GB,
          1.21 * GB,
          1.33 * GB,
          1.45 * GB,
        ],
        delta1hBytes: 450 * MB,
      };
    }
    return { ...app, sparkline: [...app.sparkline] };
  }).slice(0, limit);

  let sentence = "Plenty of room. Nothing is climbing.";
  let level: Pulse["level"] = "ok";

  if (mockState.paused) {
    sentence = "Monitoring is paused. Resume anytime to keep watching.";
    level = "ok";
  } else if (mockState.wiped) {
    sentence = "Learning your PC — check back in a few hours.";
    level = "ok";
  } else if (hasAlert) {
    sentence = "Slack.exe has grown by 900 MB over 2 h.";
    level = "attention";
  } else if (isSqueeze) {
    sentence = "Memory is getting tight — your PC is using most of its commit limit.";
    level = "watch";
  }

  return {
    ts: new Date().toISOString(),
    sentence,
    level,
    system: {
      physTotal: 16 * GB,
      physAvail: isSqueeze ? 5.2 * GB : hasAlert ? 6.8 * GB : 8.6 * GB,
      commitTotal: isSqueeze ? 21.6 * GB : hasAlert ? 11.4 * GB : 9.2 * GB,
      commitLimit: 24 * GB,
      highWaterCommit: isSqueeze ? 21.8 * GB : hasAlert ? 11.8 * GB : 9.6 * GB,
    },
    top,
  };
}

export async function getPulse(limit = 50): Promise<Pulse> {
  if (isMockMode()) {
    return createMockPulse(limit);
  }
  return invoke<Pulse>("get_pulse", { limit });
}

const RANGE_SECONDS: Record<HistoryRange, number> = {
  "1h": 3600,
  "6h": 21600,
  "24h": 86400,
  "7d": 604800,
  "14d": 1209600,
};

export function createMockHistory(appKey: string, range: HistoryRange = "1h"): AppHistory {
  if (mockState.wiped) {
    return { appKey, range, points: [] };
  }
  const nowS = Math.floor(Date.now() / 1000);
  const spanS = RANGE_SECONDS[range];
  const count = 18;
  const stepS = Math.max(10, Math.floor(spanS / count));

  const matched = BASE_APPS.find((item) => item.key === appKey);
  const baseCommit = matched ? matched.commitBytes : 600 * MB;
  const baseWs = matched ? matched.privateWsBytes : 480 * MB;
  const isRising = appKey === MOCK_SLACK_KEY && getUrlFlag("mockAlert");

  const points = Array.from({ length: count }, (_, idx) => {
    const tsUnixS = nowS - (count - 1 - idx) * stepS;
    const progress = idx / Math.max(1, count - 1);
    const deltaCommit = isRising
      ? Math.round((progress - 1) * 900 * MB)
      : Math.round(Math.sin(idx * 0.65) * 24 * MB);
    const deltaWs = isRising
      ? Math.round((progress - 1) * 760 * MB)
      : Math.round(Math.sin(idx * 0.65) * 18 * MB);

    return {
      ts: new Date(tsUnixS * 1000).toISOString(),
      tsUnixS,
      procs: matched ? matched.procCount : 4,
      commitBytes: Math.max(64 * MB, baseCommit + deltaCommit),
      privateWsBytes: Math.max(48 * MB, baseWs + deltaWs),
    };
  });

  return {
    appKey,
    range,
    points,
  };
}

export async function getHistory(appKey: string, range: HistoryRange = "1h"): Promise<AppHistory> {
  if (isMockMode()) {
    return createMockHistory(appKey, range);
  }
  return invoke<AppHistory>("get_history", { appKey, range });
}

export function createMockSystemHistory(range: HistoryRange = "1h"): SystemHistory {
  if (mockState.wiped) {
    return { range, points: [] };
  }
  const nowS = Math.floor(Date.now() / 1000);
  const spanS = RANGE_SECONDS[range];
  const count = 24;
  const stepS = Math.max(15, Math.floor(spanS / count));
  const hasAlert = getActiveMockAlerts().length > 0;
  const physTotal = 16 * GB;
  const commitLimit = 24 * GB;

  const points = Array.from({ length: count }, (_, idx) => {
    const tsUnixS = nowS - (count - 1 - idx) * stepS;
    const progress = idx / Math.max(1, count - 1);
    const wave = Math.sin(idx * 0.5) * 0.14 * GB;
    const commitTotal = hasAlert
      ? Math.round(9.4 * GB + progress * 2.0 * GB + wave * 0.4)
      : Math.round(9.1 * GB + wave);
    const physAvail = hasAlert
      ? Math.round(8.2 * GB - progress * 1.4 * GB)
      : Math.round(8.6 * GB - wave * 0.5);

    return {
      ts: new Date(tsUnixS * 1000).toISOString(),
      tsUnixS,
      commitTotal,
      commitLimit,
      physTotal,
      physAvail: Math.max(1 * GB, physAvail),
    };
  });

  return { range, points };
}

export async function getSystemHistory(range: HistoryRange = "1h"): Promise<SystemHistory> {
  if (isMockMode()) {
    return createMockSystemHistory(range);
  }
  return invoke<SystemHistory>("get_system_history", { range });
}

export async function listAlerts(): Promise<LeakAlert[]> {
  if (isMockMode()) {
    return getActiveMockAlerts();
  }
  return invoke<LeakAlert[]>("list_alerts");
}

export async function snoozeApp(appKey: string, minutes: number): Promise<void> {
  if (isMockMode()) {
    const app = BASE_APPS.find((a) => a.key === appKey);
    const untilTs = new Date(Date.now() + minutes * 60 * 1000).toISOString();
    mockState.snoozes = [
      ...mockState.snoozes.filter((entry) => entry.appKey !== appKey),
      {
        appKey,
        appName: app?.name ?? appKey,
        untilTs,
        mode: "snoozed",
      },
    ];
    return;
  }
  return invoke<void>("snooze", { appKey, minutes });
}

export async function ignoreApp(appKey: string): Promise<void> {
  if (isMockMode()) {
    const app = BASE_APPS.find((a) => a.key === appKey);
    mockState.snoozes = [
      ...mockState.snoozes.filter((entry) => entry.appKey !== appKey),
      {
        appKey,
        appName: app?.name ?? appKey,
        untilTs: null,
        mode: "ignored",
      },
    ];
    return;
  }
  return invoke<void>("ignore", { appKey });
}

export async function listSnoozes(): Promise<SnoozedApp[]> {
  if (isMockMode()) {
    return [...mockState.snoozes];
  }
  return invoke<SnoozedApp[]>("list_snoozes");
}

export async function clearSnooze(appKey: string): Promise<void> {
  if (isMockMode()) {
    mockState.snoozes = mockState.snoozes.filter((entry) => entry.appKey !== appKey);
    return;
  }
  return invoke<void>("clear_snooze", { appKey });
}

export async function getSettings(): Promise<AppSettings> {
  if (isMockMode()) {
    const current = { ...mockState.settings };
    if (getUrlFlag("skipOnboarding")) {
      current.onboardingCompleted = true;
    }
    return current;
  }
  const settings = await invoke<AppSettings>("get_settings");
  if (getUrlFlag("skipOnboarding")) {
    return { ...settings, onboardingCompleted: true };
  }
  return settings;
}

export async function setSettings(settings: AppSettings): Promise<void> {
  if (isMockMode()) {
    mockState.settings = { ...settings };
    savePersistedMockSettings(mockState.settings);
    return;
  }
  return invoke<void>("set_settings", { settings });
}

export async function exportCsv(): Promise<string> {
  if (isMockMode()) {
    const history = createMockSystemHistory("24h");
    const header =
      "kind,ts,ts_unix_s,app_key,app_name,procs,commit_bytes,private_ws_bytes,commit_total,commit_limit,phys_total,phys_avail";
    const sysRows = history.points.map(
      (pt) =>
        `system,${pt.ts},${pt.tsUnixS},,,,,,${Math.round(pt.commitTotal)},${Math.round(pt.commitLimit)},${Math.round(pt.physTotal)},${Math.round(pt.physAvail)}`,
    );
    const nowS = Math.floor(Date.now() / 1000);
    const nowIso = new Date(nowS * 1000).toISOString();
    const appRows = BASE_APPS.map(
      (app) =>
        `app,${nowIso},${nowS},${app.key},${app.name},${app.procCount},${Math.round(app.commitBytes)},${Math.round(app.privateWsBytes)},,,,`,
    );
    return [header, ...sysRows, ...appRows].join("\n");
  }
  return invoke<string>("export_csv");
}

export function formatIpcError(err: unknown, fallback: string): string {
  if (typeof err === "string" && err.trim().length > 0) {
    return err.trim();
  }
  if (err instanceof Error && err.message.trim().length > 0) {
    return err.message.trim();
  }
  return fallback;
}

export async function exportCsvFile(): Promise<string | null> {
  if (!isMockMode()) {
    return invoke<string | null>("export_csv_file");
  }
  const csv = await exportCsv();
  const blob = new Blob([csv], { type: "text/csv;charset=utf-8;" });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = "tidemark-history.csv";
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  return "tidemark-history.csv";
}

export async function exportDiagnosticsFile(): Promise<string | null> {
  if (!isMockMode()) {
    return invoke<string | null>("export_diagnostics_file");
  }
  const report = [
    "Tidemark Anonymized Diagnostics Report",
    "======================================",
    "App version: v0.1.3",
    "Package mode: Preview",
    `Settings: sensitivity=${mockState.settings.sensitivity}, retentionDays=${mockState.settings.retentionDays}, alertSound=${mockState.settings.alertSound}, weeklyDigest=${mockState.settings.weeklyDigest}`,
    "Recent Sanitized Crash Log: (none)",
  ].join("\n");
  const blob = new Blob([report], { type: "text/plain;charset=utf-8;" });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = "tidemark-diagnostics.txt";
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  return "tidemark-diagnostics.txt";
}

export async function getAppBaseline(appKey: string): Promise<AppBaseline | null> {
  if (isMockMode()) {
    if (mockState.wiped) return null;
    if (appKey === MOCK_SLACK_KEY) {
      return {
        appKey,
        typicalCommitBytes: 620 * MB,
        sampleDays: 5,
        sampleCount: 180,
      };
    }
    return null;
  }
  return invoke<AppBaseline | null>("get_app_baseline", { appKey });
}

export async function getStartupImpact(): Promise<StartupImpact> {
  if (isMockMode()) {
    if (mockState.wiped) {
      return {
        entries: [],
        runningCount: 0,
        totalCommitBytes: 0,
        totalPrivateWsBytes: 0,
      };
    }
    const slack = BASE_APPS.find((a) => a.key === MOCK_SLACK_KEY)!;
    const teams = BASE_APPS.find((a) => a.name === "Teams.exe")!;
    return {
      entries: [
        {
          name: "Slack",
          exeName: "slack.exe",
          source: "User startup",
          running: true,
          commitBytes: slack.commitBytes,
          privateWsBytes: slack.privateWsBytes,
          appKey: slack.key,
        },
        {
          name: "Microsoft Teams",
          exeName: "teams.exe",
          source: "User startup",
          running: true,
          commitBytes: teams.commitBytes,
          privateWsBytes: teams.privateWsBytes,
          appKey: teams.key,
        },
        {
          name: "OneDrive",
          exeName: "onedrive.exe",
          source: "Startup folder",
          running: false,
          commitBytes: 0,
          privateWsBytes: 0,
          appKey: null,
        },
      ],
      runningCount: 2,
      totalCommitBytes: slack.commitBytes + teams.commitBytes,
      totalPrivateWsBytes: slack.privateWsBytes + teams.privateWsBytes,
    };
  }
  return invoke<StartupImpact>("get_startup_impact");
}

export async function wipeData(): Promise<void> {
  if (isMockMode()) {
    mockState.wiped = true;
    mockState.snoozes = [];
    return;
  }
  return invoke<void>("wipe_data");
}

export async function setPaused(paused: boolean): Promise<void> {
  if (isMockMode()) {
    mockState.paused = paused;
    return;
  }
  return invoke<void>("set_paused", { paused });
}

export async function pauseFor(minutes: number): Promise<void> {
  if (isMockMode()) {
    mockState.paused = true;
    return;
  }
  return invoke<void>("pause_for_minutes", { minutes });
}

export async function isPaused(): Promise<boolean> {
  if (isMockMode()) {
    return mockState.paused;
  }
  return invoke<boolean>("is_paused");
}

export async function subscribePaused(onPaused: (paused: boolean) => void): Promise<() => void> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  try {
    return await listen<boolean>("paused", (event) => {
      onPaused(Boolean(event.payload));
    });
  } catch {
    return () => {};
  }
}

export async function subscribePulse(onPulse: (pulse: Pulse) => void): Promise<() => void> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  try {
    return await listen<Pulse>("pulse", (event) => {
      onPulse(event.payload);
    });
  } catch {
    return () => {};
  }
}

export async function subscribeAlert(onAlert: (alert: LeakAlert) => void): Promise<() => void> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  try {
    return await listen<LeakAlert>("alert", (event) => {
      onAlert(event.payload);
    });
  } catch {
    return () => {};
  }
}
