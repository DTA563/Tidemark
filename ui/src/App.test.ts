import { describe, expect, it } from "vitest";
import { pulseCopy } from "./App";

describe("pulseCopy", () => {
  it("returns plain-language copy for learning and healthy states", () => {
    expect(pulseCopy("learning")).toBe("Learning your PC — check back in a few hours.");
    expect(pulseCopy("ok")).toBe("Plenty of room. Nothing is climbing.");
  });
});
