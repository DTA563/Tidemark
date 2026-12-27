// @vitest-environment jsdom
import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App, { pulseCopy } from "./App";
import { isCommitSqueeze } from "./components/CommitSqueezeCard";
import { formatBytes, formatSignedBytes } from "./lib/format";
import {
  buildAppDiagnosticSummary,
  buildHomeDiagnosticSummary,
} from "./lib/summary";
import { shouldSnapAnimatedNumber } from "./lib/useAnimatedNumber";
import {
  clearSnooze,
  exportCsv,
  getAppBaseline,
  getHistory,
  getPulse,
  getSettings,
  getStartupImpact,
  getSystemHistory,
  ignoreApp,
  isPaused,
  listAlerts,
  listSnoozes,
  resetMockIpcState,
  setPaused,
  setSettings,
  snoozeApp,
  wipeData,
} from "./lib/ipc";

function setQuery(search: string) {
  window.history.replaceState({}, "", search || "/");
}

describe("pulseCopy and formatBytes", () => {
  it("returns plain-language copy for learning and healthy states", () => {
    expect(pulseCopy("learning")).toBe("Learning your PC — check back in a few hours.");
    expect(pulseCopy("ok")).toBe("Plenty of room. Nothing is climbing.");
  });

  it("formats MB and GB cleanly", () => {
    expect(formatBytes(0)).toBe("0 MB");
    expect(formatBytes(512 * 1024 * 1024)).toBe("512 MB");
    expect(formatBytes(2.5 * 1024 * 1024 * 1024)).toBe("2.5 GB");
  });
});

describe("mock IPC parity", () => {
  beforeEach(() => {
    resetMockIpcState();
    setQuery("");
  });

  it("returns mock pulse, history, and system history across ranges", async () => {
    const pulse = await getPulse(2);
    expect(pulse.top).toHaveLength(2);
    expect(pulse.system.physTotal).toBeGreaterThan(0);

    const history = await getHistory("chrome.exe", "24h");
    expect(history.appKey).toBe("chrome.exe");
    expect(history.range).toBe("24h");
    expect(history.points.length).toBeGreaterThan(0);
    expect(history.points[0].tsUnixS).toBeLessThan(
      history.points[history.points.length - 1].tsUnixS,
    );

    const sys6h = await getSystemHistory("6h");
    expect(sys6h.range).toBe("6h");
    expect(sys6h.points.length).toBeGreaterThan(0);
  });

  it("supports mock alerts, snoozes, ignores, settings, pause, exportCsv, and wipeData", async () => {
    expect(await listAlerts()).toEqual([]);

    setQuery("?mockAlert=1");
    const alerts = await listAlerts();
    expect(alerts).toHaveLength(1);

    await snoozeApp(alerts[0].appKey, 1440);
    expect(await listAlerts()).toEqual([]);
    const snoozesAfterSnooze = await listSnoozes();
    expect(snoozesAfterSnooze).toHaveLength(1);
    expect(snoozesAfterSnooze[0].mode).toBe("snoozed");

    await clearSnooze(alerts[0].appKey);
    expect(await listSnoozes()).toEqual([]);

    await ignoreApp(alerts[0].appKey);
    expect((await listSnoozes())[0]?.mode).toBe("ignored");

    const initialSettings = await getSettings();
    expect(initialSettings.onboardingCompleted).toBe(false);
    await setSettings({ ...initialSettings, expertMode: true, retentionDays: 30 });
    expect((await getSettings()).expertMode).toBe(true);

    await setPaused(true);
    expect(await isPaused()).toBe(true);
    await setPaused(false);
    expect(await isPaused()).toBe(false);

    const csv = await exportCsv();
    expect(csv).toContain("kind,ts,ts_unix_s,app_key,app_name,procs");
    expect(csv).toContain("system,");
    expect(csv).toContain("app,");

    await wipeData();
    const afterWipe = await getPulse();
    expect(afterWipe.sentence).toContain("Learning your PC");
  });
});

describe("Deep-water instrument UI", () => {
  beforeEach(() => {
    resetMockIpcState();
    setQuery("");
    document.documentElement.removeAttribute("data-reduce-transparency");
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("renders onboarding modal on first run and persists completion on Get started", async () => {
    render(createElement(App));

    const dialog = await screen.findByRole("dialog", { name: /Welcome to Tidemark/i });
    expect(dialog).toBeInTheDocument();
    expect(
      screen.getByText(/I watch what's using your memory and tell you when something looks wrong/i),
    ).toBeInTheDocument();

    const startSwitch = screen.getByRole("switch", { name: /Start silently with Windows/i });
    expect(startSwitch).toHaveAttribute("aria-checked", "true");

    fireEvent.click(screen.getByRole("button", { name: /Get started/i }));

    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: /Welcome to Tidemark/i })).not.toBeInTheDocument();
    });

    const saved = await getSettings();
    expect(saved.onboardingCompleted).toBe(true);
    expect(saved.startWithWindows).toBe(true);
  });

  it("switches Waterline ranges, toggles Show all and Expert mode, and displays calm limited access", async () => {
    setQuery("?skipOnboarding=1");
    render(createElement(App));

    const chart = await screen.findByRole("img", { name: /System memory waterline over 1h/i });
    expect(chart).toBeInTheDocument();

    fireEvent.click(screen.getByRole("radio", { name: "6h" }));
    await waitFor(() => {
      expect(
        screen.getByRole("img", { name: /System memory waterline over 6h/i }),
      ).toBeInTheDocument();
    });

    expect(screen.getByText("Windows doesn't let us read this one.")).toBeInTheDocument();

    expect(screen.queryByText("Teams.exe")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Show all/i }));
    expect(screen.getByText("Teams.exe")).toBeInTheDocument();

    expect(screen.queryByRole("columnheader", { name: "Commit" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Simple view/i }));
    await waitFor(() => {
      expect(screen.getByRole("columnheader", { name: "Commit" })).toBeInTheDocument();
    });
  });

  it("opens AppDetailView from an alert or app row, snoozes 24h, and returns via Esc", async () => {
    setQuery("?mockAlert=1&skipOnboarding=1");
    render(createElement(App));

    await screen.findByText(/Needs a look/i);
    fireEvent.click(screen.getAllByRole("button", { name: /Inspect/i })[0]);

    await screen.findByRole("heading", { name: "Slack.exe" });
    expect(screen.getByText(/What we saw/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Remind me later/i }));
    await screen.findByText(/stay quiet about Slack\.exe for 24 h/i);

    fireEvent.keyDown(window, { key: "Escape" });
    await screen.findByRole("img", { name: /System memory waterline/i });
  });

  it("renders Settings 4 sections, toggles Reduce transparency, and confirms Delete dialog", async () => {
    setQuery("?skipOnboarding=1");
    render(createElement(App));

    fireEvent.click(await screen.findByRole("button", { name: "Settings" }));

    expect(screen.getByRole("heading", { name: "General" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Alerts" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Data" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "About" })).toBeInTheDocument();
    expect(screen.getByText("What we collect: nothing")).toBeInTheDocument();

    const reduceToggle = screen.getByRole("switch", { name: /Reduce transparency/i });
    fireEvent.click(reduceToggle);
    await waitFor(() => {
      expect(document.documentElement.getAttribute("data-reduce-transparency")).toBe("true");
    });

    fireEvent.click(screen.getByRole("button", { name: /Delete everything/i }));
    expect(screen.getByRole("dialog", { name: /Delete all local data/i })).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: /Delete all local data/i })).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: /Delete everything/i }));
    fireEvent.click(screen.getByRole("button", { name: /Confirm delete/i }));
    await screen.findByText(/All local memory history and alert preferences have been deleted/i);
  });

  it("opens and closes TrayFlyout preview with Esc", async () => {
    setQuery("?skipOnboarding=1");
    render(createElement(App));

    fireEvent.click(await screen.findByRole("button", { name: /Tray preview/i }));
    expect(screen.getByRole("dialog", { name: /Tray flyout preview/i })).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: /Tray flyout preview/i })).not.toBeInTheDocument();
    });
  });

  it("restores focus on close, moves Segmented focus with Arrow keys, and commits retention draft", async () => {
    setQuery("?mockAlert=1&skipOnboarding=1");
    render(createElement(App));

    // Arrow key moves focus cleanly inside Segmented radiogroup.
    const radio1h = await screen.findByRole("radio", { name: "1h" });
    const radio6h = screen.getByRole("radio", { name: "6h" });
    radio1h.focus();
    fireEvent.keyDown(radio1h, { key: "ArrowRight" });
    expect(radio6h).toHaveAttribute("aria-checked", "true");
    expect(document.activeElement).toBe(radio6h);

    // TrayFlyout restores focus back to its trigger button on Esc.
    const trayBtn = screen.getByRole("button", { name: /Tray preview/i });
    trayBtn.focus();
    fireEvent.click(trayBtn);
    await screen.findByRole("dialog", { name: /Tray flyout preview/i });
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(document.activeElement).toBe(trayBtn);
    });

    // Settings retention input allows Backspace clearing and commits on blur, and Ignored badge shows "Ignored".
    fireEvent.click(screen.getAllByRole("button", { name: "Ignore" })[0]);
    await waitFor(() => {
      expect(screen.queryByRole("complementary", { name: "Memory advice" })).not.toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    await screen.findByText("Ignored");

    const retentionInput = screen.getByLabelText(/History length \(days\)/i) as HTMLInputElement;
    fireEvent.change(retentionInput, { target: { value: "" } });
    expect(retentionInput.value).toBe("");
    fireEvent.change(retentionInput, { target: { value: "21" } });
    fireEvent.blur(retentionInput);
    await waitFor(async () => {
      expect((await getSettings()).retentionDays).toBe(21);
    });
  });

  it("detects commit squeeze thresholds, builds privacy-safe summaries, and snaps animations when unfocused or reduced", async () => {
    const GB = 1024 * 1024 * 1024;
    expect(
      isCommitSqueeze({
        physTotal: 16 * GB,
        physAvail: 8 * GB,
        commitTotal: 12 * GB,
        commitLimit: 24 * GB,
        highWaterCommit: 12 * GB,
      }),
    ).toBe(false);
    expect(
      isCommitSqueeze({
        physTotal: 16 * GB,
        physAvail: 5.2 * GB,
        commitTotal: 21.6 * GB,
        commitLimit: 24 * GB,
        highWaterCommit: 21.8 * GB,
      }),
    ).toBe(true);
    expect(
      isCommitSqueeze({
        physTotal: 16 * GB,
        physAvail: 1 * GB,
        commitTotal: 22 * GB,
        commitLimit: 24 * GB,
        highWaterCommit: 22 * GB,
      }),
    ).toBe(false);

    setQuery("?mockAlert=1&skipOnboarding=1");
    const pulse = await getPulse(10);
    const alerts = await listAlerts();
    const homeSummary = buildHomeDiagnosticSummary(pulse, alerts);
    expect(homeSummary).toContain("Tidemark Memory Snapshot");
    expect(homeSummary).toContain("Slack.exe");
    expect(homeSummary).not.toContain("c:\\users");
    expect(homeSummary).not.toContain("appdata");

    const slack = pulse.top.find((a) => a.name === "Slack.exe")!;
    const appSummary = buildAppDiagnosticSummary(slack, alerts[0]);
    expect(appSummary).toContain("Slack.exe");
    expect(appSummary).not.toContain("c:\\users");
    expect(appSummary).toContain("Measured locally by Tidemark");

    document.documentElement.setAttribute("data-window-focused", "false");
    expect(shouldSnapAnimatedNumber()).toBe(true);
    document.documentElement.setAttribute("data-window-focused", "true");
    const origMatchMedia = window.matchMedia;
    window.matchMedia = vi.fn().mockReturnValue({ matches: true }) as unknown as typeof window.matchMedia;
    expect(shouldSnapAnimatedNumber()).toBe(true);
    window.matchMedia = origMatchMedia;

    expect(formatSignedBytes(450 * 1024 * 1024)).toBe("+450 MB");
    expect(formatSignedBytes(-140 * 1024 * 1024)).toBe("-140 MB");

    const baseline = await getAppBaseline(slack.key);
    expect(baseline).not.toBeNull();
    expect(baseline?.sampleDays).toBeGreaterThanOrEqual(3);

    const impact = await getStartupImpact();
    expect(impact.runningCount).toBe(2);
    expect(impact.entries.length).toBe(3);

    const defaults = await getSettings();
    expect(defaults.alertSound).toBe(false);
    expect(defaults.weeklyDigest).toBe(false);
  });
});
