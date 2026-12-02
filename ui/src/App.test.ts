import { describe, expect, it } from "vitest";
import { pulseCopy } from "./App";
import { formatBytes } from "./lib/format";
import { getHistory, getPulse, ignoreApp, listAlerts, snoozeApp } from "./lib/ipc";

describe("pulseCopy", () => {
  it("returns plain-language copy for learning and healthy states", () => {
    expect(pulseCopy("learning")).toBe("Learning your PC — check back in a few hours.");
    expect(pulseCopy("ok")).toBe("Plenty of room. Nothing is climbing.");
  });
});

describe("formatBytes", () => {
  it("formats MB and GB cleanly", () => {
    expect(formatBytes(0)).toBe("0 MB");
    expect(formatBytes(512 * 1024 * 1024)).toBe("512 MB");
    expect(formatBytes(2.5 * 1024 * 1024 * 1024)).toBe("2.5 GB");
  });
});

describe("getPulse", () => {
  it("returns mock pulse data outside Tauri runtime", async () => {
    const pulse = await getPulse(2);
    expect(pulse.top).toHaveLength(2);
    expect(pulse.system.physTotal).toBeGreaterThan(0);
  });
});

describe("getHistory", () => {
  it("returns mock history points for the requested appKey and range", async () => {
    const history = await getHistory("chrome.exe", "24h");
    expect(history.appKey).toBe("chrome.exe");
    expect(history.range).toBe("24h");
    expect(history.points.length).toBeGreaterThan(0);
    expect(history.points[0].tsUnixS).toBeLessThan(
      history.points[history.points.length - 1].tsUnixS,
    );
  });
});

describe("alert IPC helpers", () => {
  it("lists alerts and resolves snooze/ignore cleanly outside Tauri runtime", async () => {
    const alerts = await listAlerts();
    expect(alerts).toEqual([]);
    await expect(snoozeApp("chrome.exe", 60)).resolves.toBeUndefined();
    await expect(ignoreApp("chrome.exe")).resolves.toBeUndefined();
  });
});
