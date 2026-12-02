import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { defineConfig, devices } from "@playwright/test";

const PORT = Number(process.env.TIDEMARK_E2E_PORT ?? 1420);
const BASE_URL = `http://127.0.0.1:${PORT}`;

function resolveLocalChromium(): string | undefined {
  if (process.env.CI) return undefined;
  const cacheRoot = path.join(process.env.LOCALAPPDATA ?? "", "ms-playwright");
  if (!fs.existsSync(cacheRoot)) return undefined;
  const dirs = fs
    .readdirSync(cacheRoot)
    .filter((name) => /^chromium-\d+$/.test(name))
    .sort((a, b) => Number(b.split("-")[1]) - Number(a.split("-")[1]));
  for (const dir of dirs) {
    const exe = path.join(cacheRoot, dir, "chrome-win64", "chrome.exe");
    if (fs.existsSync(exe)) return exe;
  }
  return undefined;
}

/**
 * Tidemark E2E + accessibility suite.
 * Serves the built `ui/dist/` bundle in-process via `static-server.ts` so teardown
 * is instantaneous on Windows and CI, with local Chromium or CI Chromium.
 */
export default defineConfig({
  testDir: "./e2e",
  outputDir: path.join(os.tmpdir(), "tidemark-playwright-results"),
  globalSetup: "./e2e/static-server.ts",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  workers: process.env.CI ? 2 : undefined,
  timeout: 30_000,
  expect: { timeout: 7_500 },
  reporter: [["list"]],
  use: {
    baseURL: BASE_URL,
    viewport: { width: 1280, height: 800 },
    colorScheme: "dark",
    trace: "on-first-retry",
    screenshot: "only-on-failure",
  },
  projects: [
    {
      name: "chromium",
      use: {
        ...devices["Desktop Chrome"],
        launchOptions: { executablePath: resolveLocalChromium() },
        viewport: { width: 1280, height: 800 },
      },
    },
  ],
});
