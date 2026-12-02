import { describe, expect, it } from "vitest";
import { pulseCopy } from "./App";
import { formatBytes } from "./lib/format";
import { getPulse } from "./lib/ipc";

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
