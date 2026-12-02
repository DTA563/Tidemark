import { invoke } from "@tauri-apps/api/core";
import type { AppHistory, HistoryRange, LeakAlert, Pulse } from "../bindings";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && typeof window.__TAURI_INTERNALS__ !== "undefined";
}

export function createMockPulse(limit = 50): Pulse {
  const gb = 1024 * 1024 * 1024;
  const mb = 1024 * 1024;
  const top = [
    {
      key: "c:\\program files\\google\\chrome\\application\\chrome.exe",
      name: "chrome.exe",
      procCount: 14,
      commitBytes: 2.4 * gb,
      privateWsBytes: 2.1 * gb,
      trend: "learning" as const,
      isForeground: true,
      protected: false,
      access: "full" as const,
    },
    {
      key: "c:\\users\\user\\appdata\\local\\programs\\microsoft vs code\\code.exe",
      name: "Code.exe",
      procCount: 8,
      commitBytes: 1.3 * gb,
      privateWsBytes: 1.1 * gb,
      trend: "learning" as const,
      isForeground: false,
      protected: false,
      access: "full" as const,
    },
    {
      key: "svchost.exe",
      name: "svchost.exe",
      procCount: 62,
      commitBytes: 820 * mb,
      privateWsBytes: 640 * mb,
      trend: "learning" as const,
      isForeground: false,
      protected: true,
      access: "limited" as const,
    },
  ].slice(0, limit);

  return {
    ts: new Date().toISOString(),
    sentence: "Learning your PC — check back in a few hours.",
    level: "ok",
    system: {
      physTotal: 16 * gb,
      physAvail: 8.6 * gb,
      commitTotal: 9.2 * gb,
      commitLimit: 24 * gb,
      highWaterCommit: 9.2 * gb,
    },
    top,
  };
}

export async function getPulse(limit = 50): Promise<Pulse> {
  if (import.meta.env.VITE_MOCK_IPC === "1" || !isTauriRuntime()) {
    return createMockPulse(limit);
  }
  return invoke<Pulse>("get_pulse", { limit });
}

const RANGE_SECONDS: Record<HistoryRange, number> = {
  "1h": 3600,
  "24h": 86400,
  "7d": 604800,
  "14d": 1209600,
};

export function createMockHistory(appKey: string, range: HistoryRange = "1h"): AppHistory {
  const nowS = Math.floor(Date.now() / 1000);
  const spanS = RANGE_SECONDS[range];
  const count = 12;
  const stepS = Math.max(10, Math.floor(spanS / count));
  const mb = 1024 * 1024;

  const points = Array.from({ length: count }, (_, idx) => {
    const tsUnixS = nowS - (count - 1 - idx) * stepS;
    return {
      ts: new Date(tsUnixS * 1000).toISOString(),
      tsUnixS,
      procs: 4,
      commitBytes: (500 + idx * 12) * mb,
      privateWsBytes: (420 + idx * 8) * mb,
    };
  });

  return {
    appKey,
    range,
    points,
  };
}

export async function getHistory(appKey: string, range: HistoryRange = "1h"): Promise<AppHistory> {
  if (import.meta.env.VITE_MOCK_IPC === "1" || !isTauriRuntime()) {
    return createMockHistory(appKey, range);
  }
  return invoke<AppHistory>("get_history", { appKey, range });
}

export async function listAlerts(): Promise<LeakAlert[]> {
  if (import.meta.env.VITE_MOCK_IPC === "1" || !isTauriRuntime()) {
    return [];
  }
  return invoke<LeakAlert[]>("list_alerts");
}

export async function snoozeApp(appKey: string, minutes: number): Promise<void> {
  if (import.meta.env.VITE_MOCK_IPC === "1" || !isTauriRuntime()) {
    return;
  }
  return invoke<void>("snooze", { appKey, minutes });
}

export async function ignoreApp(appKey: string): Promise<void> {
  if (import.meta.env.VITE_MOCK_IPC === "1" || !isTauriRuntime()) {
    return;
  }
  return invoke<void>("ignore", { appKey });
}
