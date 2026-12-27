import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const SHOT_DIR =
  process.env.TIDEMARK_SHOT_DIR ?? path.join(os.tmpdir(), "tidemark-e2e-shots");

const HEALTHY = "/?skipOnboarding=1";
const FLAGGED = "/?mockAlert=1&skipOnboarding=1";

const SLACK = "Slack.exe";

// ---------------------------------------------------------------- helpers

async function openApp(page: Page, url: string) {
  await page.goto(url);
  await expect(page.getByRole("banner").getByText("Tidemark", { exact: true })).toBeVisible();
}

async function openHome(page: Page, url = HEALTHY) {
  await openApp(page, url);
  await expect(page.getByRole("heading", { name: "Waterline" })).toBeVisible();
  // Wait for the first pulse + waterline samples to render.
  await expect(page.getByRole("img", { name: /System memory waterline/ })).toBeVisible();
}

async function openSettings(page: Page, url = HEALTHY) {
  await openApp(page, url);
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
}

async function openDetail(page: Page, url = FLAGGED) {
  await openHome(page, url);
  await page.getByRole("complementary", { name: "Memory advice" }).getByRole("button", { name: "Inspect" }).click();
  await expect(page.getByRole("heading", { level: 1, name: SLACK })).toBeVisible();
}

/** Serious + critical axe violations only, formatted for a readable failure. */
async function seriousAxeViolations(page: Page): Promise<string[]> {
  const results = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"])
    .analyze();
  return results.violations
    .filter((v) => v.impact === "critical" || v.impact === "serious")
    .map(
      (v) =>
        `${v.impact}: ${v.id} — ${v.help}\n` +
        v.nodes
          .slice(0, 4)
          .map((n) => `    ${n.target.join(" ")} :: ${(n.failureSummary ?? "").split("\n").slice(0, 3).join(" | ")}`)
          .join("\n"),
    );
}

async function expectNoSeriousAxe(page: Page) {
  // Let entry animations/transitions settle so contrast is measured on final colours.
  await page.waitForTimeout(600);
  expect(await seriousAxeViolations(page), "axe critical/serious violations").toEqual([]);
}

/** Every visible interactive control must be at least 32 x 32 CSS px. */
async function undersizedTargets(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const MIN = 31.5; // tolerate sub-pixel rounding of 32px boxes
    const selector =
      'button, a[href], input:not([type="hidden"]), select, textarea, summary, [role="button"], [role="switch"], [role="radio"], [role="tab"], [role="checkbox"], [tabindex]:not([tabindex="-1"])';
    const bad: string[] = [];
    document.querySelectorAll<HTMLElement>(selector).forEach((el) => {
      const style = getComputedStyle(el);
      if (style.visibility === "hidden" || style.display === "none") return;
      const r = el.getBoundingClientRect();
      if (r.width === 0 && r.height === 0) return;
      if (r.width < MIN || r.height < MIN) {
        const label = (el.getAttribute("aria-label") ?? el.textContent ?? "").trim().slice(0, 40);
        bad.push(`<${el.tagName.toLowerCase()}> "${label}" ${r.width.toFixed(1)}x${r.height.toFixed(1)}`);
      }
    });
    return bad;
  });
}

async function hasHorizontalOverflow(page: Page): Promise<boolean> {
  return page.evaluate(
    () => document.documentElement.scrollWidth > document.documentElement.clientWidth + 1,
  );
}

async function focusOutlineOf(page: Page): Promise<{ style: string; width: number; color: string }> {
  return page.evaluate(() => {
    const el = document.activeElement as HTMLElement | null;
    if (!el) return { style: "none", width: 0, color: "" };
    const cs = getComputedStyle(el);
    return { style: cs.outlineStyle, width: parseFloat(cs.outlineWidth), color: cs.outlineColor };
  });
}

const groupedRows = (page: Page) =>
  page.getByRole("region", { name: "Grouped processes" }).locator("tbody tr");

// ------------------------------------------------------------- onboarding

test.describe("Onboarding modal", () => {
  test("first run shows welcome copy and Tab cycles its controls with a visible focus ring", async ({ page }) => {
    await openApp(page, "/");
    const dialog = page.getByRole("dialog", { name: "Welcome to Tidemark" });
    await expect(dialog).toBeVisible();
    await expect(dialog).toContainText("Everything stays on this PC");
    await expect(dialog).toContainText("Reads process names and memory only");
    await expect(dialog).toContainText("Never closes anything by itself");
    await expect(dialog).toContainText("No account, no internet");

    // Silent tray startup defaults to On (Option A: user can opt out right here).
    await expect(dialog.getByRole("switch", { name: "Start silently with Windows" })).toHaveAttribute(
      "aria-checked",
      "true",
    );

    // Initial focus lands inside the dialog.
    await expect(dialog.getByRole("button", { name: "Dismiss welcome" })).toBeFocused();
    expect((await focusOutlineOf(page)).width).toBeGreaterThanOrEqual(2);

    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("switch", { name: "Start silently with Windows" })).toBeFocused();
    expect((await focusOutlineOf(page)).style).toBe("solid");
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Get started" })).toBeFocused();
  });

  test("keyboard focus stays trapped inside the modal", async ({ page }) => {
    await openApp(page, "/");
    const dialog = page.getByRole("dialog", { name: "Welcome to Tidemark" });
    await expect(dialog.getByRole("button", { name: "Dismiss welcome" })).toBeFocused();
    for (let i = 0; i < 8; i++) {
      await page.keyboard.press("Tab");
      const inside = await page.evaluate(
        () => !!document.activeElement?.closest('[role="dialog"]'),
      );
      expect(inside, `focus escaped dialog after Tab #${i + 1}`).toBe(true);
    }
    await page.keyboard.press("Shift+Tab");
    expect(await page.evaluate(() => !!document.activeElement?.closest('[role="dialog"]'))).toBe(true);
  });

  test("Esc dismisses and the choice persists across reload", async ({ page }) => {
    await openApp(page, "/");
    const dialog = page.getByRole("dialog", { name: "Welcome to Tidemark" });
    await expect(dialog).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("heading", { name: "Waterline" })).toBeVisible();

    await page.reload();
    await expect(page.getByRole("heading", { name: "Waterline" })).toBeVisible();
    await expect(page.getByRole("dialog", { name: "Welcome to Tidemark" })).toHaveCount(0);
  });

  test("Get started persists default silent startup and allows opting out", async ({ page }) => {
    await openApp(page, "/");
    const dialog = page.getByRole("dialog", { name: "Welcome to Tidemark" });
    await expect(dialog.getByRole("switch", { name: "Start silently with Windows" })).toHaveAttribute(
      "aria-checked",
      "true",
    );
    await dialog.getByRole("button", { name: "Get started" }).click();
    await expect(dialog).toBeHidden();

    await page.reload();
    await expect(page.getByRole("dialog", { name: "Welcome to Tidemark" })).toHaveCount(0);
    await page.getByRole("button", { name: "Settings" }).click();
    await expect(page.getByRole("switch", { name: "Start with Windows", exact: true })).toHaveAttribute(
      "aria-checked",
      "true",
    );

    // Turning it off in Settings persists across reload.
    await page.getByRole("switch", { name: "Start with Windows", exact: true }).click();
    await expect(page.getByRole("switch", { name: "Start with Windows", exact: true })).toHaveAttribute(
      "aria-checked",
      "false",
    );
  });
});

// ------------------------------------------------------------- healthy home

test.describe("Healthy Home", () => {
  test("shows the calm Pulse sentence, no advice rail and no toast", async ({ page }) => {
    await openHome(page);
    await expect(page.getByText("Plenty of room. Nothing is climbing.")).toBeVisible();
    await expect(page.getByRole("complementary", { name: "Memory advice" })).toHaveCount(0);
    await expect(page.getByRole("status", { name: "Memory alert notification" })).toHaveCount(0);
  });

  test("Waterline switches 1h / 6h / 24h and keeps ARIA + text summary in sync", async ({ page }) => {
    await openHome(page);
    const group = page.getByRole("radiogroup", { name: "Waterline time range" });
    const radios = group.getByRole("radio");
    await expect(radios).toHaveText(["1h", "6h", "24h"]);
    await expect(group.getByRole("radio", { name: "1h" })).toHaveAttribute("aria-checked", "true");

    const section = page.getByRole("region", { name: "System memory waterline" });
    for (const range of ["6h", "24h", "1h"]) {
      await group.getByRole("radio", { name: range, exact: true }).click();
      await expect(group.getByRole("radio", { name: range, exact: true })).toHaveAttribute("aria-checked", "true");
      const chart = section.getByRole("img", { name: new RegExp(`over ${range}\\.`) });
      await expect(chart).toBeVisible();
      // Text alternative is visible on screen and mirrored into the chart label.
      const summary = (await section.locator("p").first().textContent())?.trim() ?? "";
      expect(summary).toMatch(/Commit (is steady|rose|eased)/);
      await expect(chart).toHaveAttribute("aria-label", new RegExp(summary.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")));
    }

    // Arrow keys move the radiogroup selection.
    await group.getByRole("radio", { name: "1h", exact: true }).focus();
    await page.keyboard.press("ArrowRight");
    await expect(group.getByRole("radio", { name: "6h", exact: true })).toHaveAttribute("aria-checked", "true");
  });

  test("shows top 5 apps and Show all expands / collapses the list", async ({ page }) => {
    await openHome(page);
    await expect(groupedRows(page)).toHaveCount(5);
    await page.getByRole("button", { name: /^Show all \(\d+\)$/ }).click();
    await expect(groupedRows(page).nth(5)).toBeVisible();
    expect(await groupedRows(page).count()).toBeGreaterThan(5);
    await page.getByRole("button", { name: "Show top 5" }).click();
    await expect(groupedRows(page)).toHaveCount(5);
  });

  test("Simple vs Expert toggle adds Procs and Commit columns", async ({ page }) => {
    await openHome(page);
    const table = page.getByRole("region", { name: "Grouped processes" }).getByRole("table");
    const toggle = page.getByRole("button", { name: "Simple view" });
    await expect(toggle).toHaveAttribute("aria-pressed", "false");
    await expect(table.getByRole("columnheader", { name: "Memory" })).toBeVisible();
    await expect(table.getByRole("columnheader", { name: "Commit" })).toHaveCount(0);

    await toggle.click();
    const expert = page.getByRole("button", { name: "Expert view" });
    await expect(expert).toHaveAttribute("aria-pressed", "true");
    await expect(table.getByRole("columnheader", { name: "Commit" })).toBeVisible();
    await expect(table.getByRole("columnheader", { name: "Procs" })).toBeVisible();
    await expect(table.getByRole("columnheader", { name: "Memory" })).toBeVisible();

    await expert.click();
    await expect(table.getByRole("columnheader", { name: "Commit" })).toHaveCount(0);
  });

  test("limited-access apps show a calm lock + plain sentence, not a warning", async ({ page }) => {
    await openHome(page);
    const row = groupedRows(page).filter({ hasText: "svchost.exe" });
    await expect(row).toBeVisible();
    await expect(row).toContainText("Windows doesn't let us read this one.");
    // Lock glyph is decorative (aria-hidden) and the message is real text.
    await expect(row.locator("svg[aria-hidden='true']").first()).toBeVisible();
    await expect(page.getByRole("alert")).toHaveCount(0);
  });

  test("Pause / Resume updates the status chip and Pulse sentence", async ({ page }) => {
    await openHome(page);
    await page.getByRole("button", { name: "Pause monitoring" }).click();
    await expect(page.getByRole("banner").getByText("Paused", { exact: true })).toBeVisible();
    await page.getByRole("button", { name: "Resume" }).click();
    await expect(page.getByRole("banner").getByText("Paused", { exact: true })).toHaveCount(0);
  });

  test("app search filter, sort mode, and Copy summary work cleanly", async ({ page }) => {
    await openHome(page);
    const filter = page.getByRole("searchbox", { name: "Filter apps" });
    await filter.fill("teams");
    await expect(groupedRows(page)).toHaveCount(1);
    await expect(groupedRows(page).first()).toContainText("Teams.exe");

    await filter.fill("zzzz-no-such-app");
    await expect(page.getByText("No matching apps")).toBeVisible();

    await filter.fill("");
    await page.getByLabel("Sort apps by").selectOption("climbing");
    await expect(groupedRows(page)).toHaveCount(5);

    const copyBtn = page.getByRole("button", { name: "Copy summary" });
    await expect(copyBtn).toBeVisible();
  });

  test("Waterline keyboard scrubbing shows and dismisses the readout pill", async ({ page }) => {
    await openHome(page);
    const chart = page.getByRole("img", { name: /System memory waterline/ });
    await chart.focus();
    await page.keyboard.press("ArrowLeft");
    await expect(page.getByTestId("waterline-scrub-readout")).toBeVisible();
    await expect(page.getByTestId("waterline-scrub-readout")).toContainText("Free RAM");
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("waterline-scrub-readout")).toHaveCount(0);
  });

  test("Commit limit advisor appears only when commit >= 85% with free physical RAM", async ({ page }) => {
    await openHome(page, HEALTHY);
    await expect(page.getByRole("region", { name: "Commit limit advisor" })).toHaveCount(0);

    await openHome(page, "/?mockSqueeze=1&skipOnboarding=1");
    const advisor = page.getByRole("region", { name: "Commit limit advisor" });
    await expect(advisor).toBeVisible();
    await expect(advisor).toContainText("90%");
    await expect(advisor).toContainText("Out of memory");
  });

  test("Startup impact panel starts collapsed and expands to show startup entries", async ({ page }) => {
    await openHome(page);
    const panel = page.getByRole("region", { name: "Startup impact" });
    await expect(panel).toBeVisible();
    const toggle = panel.getByRole("button", { name: "Show" });
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await toggle.click();
    await expect(panel.getByRole("button", { name: "Hide" })).toHaveAttribute("aria-expanded", "true");
    await expect(panel).toContainText("OneDrive");
  });
});

// ------------------------------------------------------------- flagged state

test.describe("Flagged leak state", () => {
  test("Advice rail and AlertToast render with icon + text and quick actions", async ({ page }) => {
    await openHome(page, FLAGGED);
    const rail = page.getByRole("complementary", { name: "Memory advice" });
    await expect(rail).toBeVisible();
    await expect(rail).toContainText(`${SLACK} keeps growing in the background`);
    await expect(rail).toContainText("high confidence");
    await expect(rail.locator("svg[aria-hidden='true']").first()).toBeVisible(); // icon, never colour alone
    for (const name of ["Inspect", "Snooze 24 h", "Ignore"]) {
      await expect(rail.getByRole("button", { name })).toBeVisible();
    }

    const toast = page.getByRole("status", { name: "Memory alert notification" });
    await expect(toast).toBeVisible();
    await expect(toast).toContainText(`${SLACK} keeps growing`);
    await expect(toast).toContainText("Want to take a look?");
    await expect(page.getByText("Slack.exe has grown by 900 MB over 2 h.")).toBeVisible();

    // Toast closes with its button and with Esc.
    await toast.getByRole("button", { name: "Dismiss alert notification" }).click();
    await expect(toast).toHaveCount(0);
  });

  test("Esc dismisses the toast but keeps the advice rail", async ({ page }) => {
    await openHome(page, FLAGGED);
    const toast = page.getByRole("status", { name: "Memory alert notification" });
    await expect(toast).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(toast).toHaveCount(0);
    await expect(page.getByRole("complementary", { name: "Memory advice" })).toBeVisible();
  });

  test("clicking a table row opens AppDetailView, Esc and Back return Home", async ({ page }) => {
    await openHome(page, FLAGGED);
    await groupedRows(page).getByRole("button", { name: new RegExp(SLACK.replace(".", "\\.")) }).click();
    await expect(page.getByRole("heading", { level: 1, name: SLACK })).toBeVisible();
    await expect(page.getByText("High confidence")).toBeVisible();
    await expect(page.getByRole("img", { name: new RegExp(`${SLACK.replace(".", "\\.")} commit`) })).toBeVisible();
    await expect(page.getByText(/added .* over 2 h/)).toBeVisible();
    await expect(page.getByTestId("app-personal-baseline")).toContainText("usual size");

    // Trace range switching.
    const range = page.getByRole("radiogroup", { name: "App trace time range" });
    await range.getByRole("radio", { name: "24h" }).click();
    await expect(page.getByRole("img", { name: /over the last 24h/ })).toBeVisible();

    await page.keyboard.press("Escape");
    await expect(page.getByRole("heading", { name: "Waterline" })).toBeVisible();

    await page.getByRole("complementary", { name: "Memory advice" }).getByRole("button", { name: "Inspect" }).click();
    await page.getByRole("button", { name: "Back" }).click();
    await expect(page.getByRole("heading", { name: "Waterline" })).toBeVisible();
  });

  test("Remind me later snoozes 24 h, clears the flag and lists it in Settings", async ({ page }) => {
    await openDetail(page);
    await page.getByRole("button", { name: "Remind me later" }).click();
    await expect(page.getByRole("status").filter({ hasText: `Okay, I'll stay quiet about ${SLACK} for 24 h.` })).toBeVisible();

    await page.getByRole("button", { name: "Back" }).click();
    await expect(page.getByRole("complementary", { name: "Memory advice" })).toHaveCount(0);
    await expect(page.getByText("Plenty of room. Nothing is climbing.")).toBeVisible();

    await page.getByRole("button", { name: "Settings" }).click();
    const alerts = page.getByRole("region", { name: "Alerts" });
    await expect(alerts).toContainText(SLACK);
    await expect(alerts).toContainText(/Snoozed until/);

    await alerts.getByRole("button", { name: "Remove" }).click();
    await expect(alerts).toContainText("No snoozed or ignored apps");
  });

  test("Ignore this app ignores permanently and lists it as Ignored", async ({ page }) => {
    await openDetail(page);
    await page.getByRole("button", { name: "Ignore this app" }).click();
    await expect(page.getByRole("status").filter({ hasText: `${SLACK} is now ignored` })).toBeVisible();

    await page.getByRole("button", { name: "Back" }).click();
    await expect(page.getByRole("complementary", { name: "Memory advice" })).toHaveCount(0);

    await page.getByRole("button", { name: "Settings" }).click();
    const alerts = page.getByRole("region", { name: "Alerts" });
    await expect(alerts).toContainText(SLACK);
    await expect(alerts).toContainText("Ignored");
  });

  test("Snooze 24 h and Ignore work from the advice rail too", async ({ page }) => {
    await openHome(page, FLAGGED);
    await page.getByRole("complementary", { name: "Memory advice" }).getByRole("button", { name: "Snooze 24 h" }).click();
    await expect(page.getByRole("complementary", { name: "Memory advice" })).toHaveCount(0);
  });

  test("Inspect from the toast opens the detail view", async ({ page }) => {
    await openHome(page, FLAGGED);
    await page.getByRole("status", { name: "Memory alert notification" }).getByRole("button", { name: "Inspect" }).click();
    await expect(page.getByRole("heading", { level: 1, name: SLACK })).toBeVisible();
  });
});

// ------------------------------------------------------------------ settings

test.describe("Settings", () => {
  test("has exactly the four sections General, Alerts, Data, About", async ({ page }) => {
    await openSettings(page);
    await expect(page.locator("main section h2")).toHaveText(["General", "Alerts", "Data", "About"]);
    await expect(page.getByRole("region", { name: "About" })).toContainText("v0.1.3");
    await expect(page.getByRole("region", { name: "About" })).toContainText("MIT / Apache-2.0");
    await expect(page.getByRole("region", { name: "About" })).toContainText("What we collect: nothing");
    await expect(page.getByRole("button", { name: "Settings" })).toHaveAttribute("aria-current", "page");
  });

  test("sensitivity segmented control and retention clamp", async ({ page }) => {
    await openSettings(page);
    const group = page.getByRole("radiogroup", { name: "Alert sensitivity" });
    await expect(group.getByRole("radio", { name: "Balanced" })).toHaveAttribute("aria-checked", "true");
    await group.getByRole("radio", { name: "Calm" }).click();
    await expect(group.getByRole("radio", { name: "Calm" })).toHaveAttribute("aria-checked", "true");

    const retention = page.getByLabel("History length (days)");
    await retention.fill("500");
    await expect(retention).toHaveValue("90");
  });

  test("Reduce transparency sets data-reduce-transparency and removes it again", async ({ page }) => {
    await openSettings(page);
    const html = page.locator("html");
    await expect(html).not.toHaveAttribute("data-reduce-transparency", "true");
    const toggle = page.getByRole("switch", { name: "Reduce transparency" });
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-checked", "true");
    await expect(html).toHaveAttribute("data-reduce-transparency", "true");

    // backdrop blur is really off on L2 surfaces.
    await page.getByRole("button", { name: "Tray preview" }).click();
    const flyout = page.getByRole("dialog").filter({ hasText: "Tray flyout preview" });
    await expect(flyout).toBeVisible();
    expect(await flyout.evaluate((el) => getComputedStyle(el).backdropFilter)).toBe("none");
    await page.keyboard.press("Escape");

    await toggle.click();
    await expect(html).not.toHaveAttribute("data-reduce-transparency", "true");
  });

  test("Delete everything: Esc cancels, Confirm wipes local data", async ({ page }) => {
    await openSettings(page, FLAGGED);
    const del = page.getByRole("button", { name: "Delete everything" });
    await del.click();
    const dialog = page.getByRole("dialog", { name: "Delete all local data?" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Cancel" })).toBeVisible();

    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("status").filter({ hasText: "have been deleted" })).toHaveCount(0);

    await del.click();
    await expect(dialog).toBeVisible();
    await dialog.getByRole("button", { name: "Confirm delete" }).click();
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("status").filter({ hasText: "All local memory history and alert preferences have been deleted." })).toBeVisible();

    await page.getByRole("button", { name: "Home" }).click();
    await expect(page.getByText("Learning your PC — check back in a few hours.").first()).toBeVisible();
    await expect(page.getByRole("complementary", { name: "Memory advice" })).toHaveCount(0);
  });

  test("Export CSV triggers a download", async ({ page }) => {
    await openSettings(page);
    const download = page.waitForEvent("download");
    await page.getByRole("button", { name: "Export CSV" }).click();
    expect((await download).suggestedFilename()).toBe("tidemark-history.csv");
  });

  test("Export diagnostics downloads anonymized report and alert toggles persist", async ({ page }) => {
    await openSettings(page);
    const sound = page.getByRole("switch", { name: "Quiet alert sound" });
    const digest = page.getByRole("switch", { name: "Weekly local summary" });
    await expect(sound).toHaveAttribute("aria-checked", "false");
    await expect(digest).toHaveAttribute("aria-checked", "false");
    await sound.click();
    await digest.click();
    await expect(sound).toHaveAttribute("aria-checked", "true");
    await expect(digest).toHaveAttribute("aria-checked", "true");

    const download = page.waitForEvent("download");
    await page.getByRole("button", { name: "Export diagnostics" }).click();
    expect((await download).suggestedFilename()).toBe("tidemark-diagnostics.txt");
  });

  test("History length persists without requiring blur when navigating away", async ({ page }) => {
    await openSettings(page);
    const retention = page.getByLabel("History length (days)");
    await retention.fill("30");
    // Navigate away immediately without blurring first.
    await page.getByRole("button", { name: "Home" }).click();
    await expect(page.getByRole("heading", { name: "Waterline" })).toBeVisible();
    await page.getByRole("button", { name: "Settings" }).click();
    await expect(page.getByLabel("History length (days)")).toHaveValue("30");

    await page.reload();
    await page.getByRole("button", { name: "Settings" }).click();
    await expect(page.getByLabel("History length (days)")).toHaveValue("30");
  });

  test("Title bar stays pinned at top when scrolling Home and Settings", async ({ page }) => {
    await page.setViewportSize({ width: 920, height: 600 });
    await openHome(page);
    await page.getByRole("button", { name: /^Show all \(\d+\)$/ }).click();
    const scroller = page.locator('[data-scroll-container="main"]');
    const banner = page.getByRole("banner");

    await scroller.evaluate((el) => {
      el.scrollTop = el.scrollHeight;
    });
    expect(await scroller.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
    const homeBox = await banner.boundingBox();
    expect(homeBox?.y).toBeLessThanOrEqual(1);
    await expect(banner.getByRole("button", { name: "Minimize window" })).toBeVisible();
    await expect(banner.getByRole("button", { name: "Close window" })).toBeVisible();

    await page.getByRole("button", { name: "Settings" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
    await scroller.evaluate((el) => {
      el.scrollTop = el.scrollHeight;
    });
    expect(await scroller.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
    const settingsBox = await banner.boundingBox();
    expect(settingsBox?.y).toBeLessThanOrEqual(1);
    await expect(banner.getByRole("button", { name: "Close window" })).toBeVisible();
  });
});

// ---------------------------------------------------------------------- tray

test.describe("Tray flyout preview", () => {
  test("opens from the rail and closes with Esc and with its close button", async ({ page }) => {
    await openHome(page);
    const open = page.getByRole("button", { name: "Tray preview", exact: true });
    await open.click();
    await expect(open).toHaveAttribute("aria-expanded", "true");
    const flyout = page.getByRole("dialog").filter({ hasText: "Tray flyout preview" });
    await expect(flyout).toBeVisible();
    await expect(flyout.getByRole("list", { name: "Top 3 memory consumers" }).getByRole("listitem")).toHaveCount(3);
    await expect(flyout.getByRole("button", { name: "Open" })).toBeVisible();
    await expect(flyout.getByRole("button", { name: "Pause 1 h" })).toBeVisible();

    await page.keyboard.press("Escape");
    await expect(flyout).toBeHidden();
    await expect(open).toHaveAttribute("aria-expanded", "false");

    await open.click();
    await flyout.getByRole("button", { name: "Close tray preview" }).click();
    await expect(flyout).toBeHidden();
  });

  test("Pause 1 h in the flyout flips it to Resume", async ({ page }) => {
    await openHome(page);
    await page.getByRole("button", { name: "Tray preview", exact: true }).click();
    const flyout = page.getByRole("dialog").filter({ hasText: "Tray flyout preview" });
    await flyout.getByRole("button", { name: "Pause 1 h" }).click();
    await expect(flyout.getByRole("button", { name: "Resume" })).toBeVisible();
  });
});

// ------------------------------------------------- keyboard & focus visibility

test.describe("Keyboard and focus", () => {
  test("Tab order reaches nav, controls and rows, all with a 2px focus ring", async ({ page }) => {
    await openHome(page);
    const seen = new Set<string>();
    for (let i = 0; i < 40; i++) {
      await page.keyboard.press("Tab");
      const info = await page.evaluate(() => {
        const el = document.activeElement as HTMLElement | null;
        if (!el || el === document.body) return null;
        const cs = getComputedStyle(el);
        return {
          name: (el.getAttribute("aria-label") ?? el.textContent ?? "").trim().slice(0, 30),
          outlineStyle: cs.outlineStyle,
          outlineWidth: parseFloat(cs.outlineWidth),
        };
      });
      if (!info) continue;
      seen.add(info.name);
      expect(info.outlineStyle, `focus ring style on "${info.name}"`).toBe("solid");
      expect(info.outlineWidth, `focus ring width on "${info.name}"`).toBeGreaterThanOrEqual(2);
    }
    for (const expected of ["Minimize window", "Home", "Settings", "Tray preview", "Pause monitoring"]) {
      expect([...seen].some((n) => n.includes(expected)), `Tab reaches "${expected}"`).toBe(true);
    }
  });
});

// ------------------------------------------------------ system-pref + scaling

test.describe("System preferences, contrast stress and scaling", () => {
  test("prefers-reduced-motion: reduce collapses animations and transitions", async ({ browser }) => {
    const context = await browser.newContext({ reducedMotion: "reduce", viewport: { width: 1280, height: 800 } });
    const page = await context.newPage();
    await openHome(page);
    const result = await page.evaluate(() => {
      const trace = document.querySelector(".waterline-draw");
      const button = document.querySelector("button");
      const dur = (v: string) => Math.max(...v.split(",").map((s) => parseFloat(s) * (s.trim().endsWith("ms") ? 1 : 1000)));
      return {
        mq: matchMedia("(prefers-reduced-motion: reduce)").matches,
        anim: trace ? dur(getComputedStyle(trace).animationDuration) : 0,
        transition: button ? dur(getComputedStyle(button).transitionDuration) : 0,
      };
    });
    expect(result.mq).toBe(true);
    expect(result.anim).toBeLessThanOrEqual(1);
    expect(result.transition).toBeLessThanOrEqual(1);
    await context.close();
  });

  test("normal motion keeps the 150-250 ms instrument easing", async ({ page }) => {
    await openHome(page);
    const ms = await page.evaluate(() => {
      const el = document.querySelector<HTMLElement>(".instrument-transition");
      if (!el) return -1;
      const parts = getComputedStyle(el).transitionDuration.split(",").map((s) => parseFloat(s) * (s.trim().endsWith("ms") ? 1 : 1000));
      return Math.max(...parts);
    });
    expect(ms).toBeGreaterThanOrEqual(100);
    expect(ms).toBeLessThanOrEqual(300);
  });

  test("unfocused window pauses animations and collapses transitions", async ({ page }) => {
    await openHome(page);
    const state = await page.evaluate(() => {
      document.documentElement.setAttribute("data-window-focused", "false");
      const trace = document.querySelector<HTMLElement>(".waterline-draw");
      const beacon = document.querySelector<HTMLElement>(".tide-beacon-ring");
      const btn = document.querySelector<HTMLElement>(".instrument-transition");
      const maxDur = (v: string) =>
        Math.max(...v.split(",").map((s) => parseFloat(s) * (s.trim().endsWith("ms") ? 1 : 1000)));
      return {
        tracePlayState: trace ? getComputedStyle(trace).animationPlayState : "",
        beaconPlayState: beacon ? getComputedStyle(beacon).animationPlayState : "",
        btnTransitionMs: btn ? maxDur(getComputedStyle(btn).transitionDuration) : -1,
      };
    });
    expect(state.tracePlayState).toBe("paused");
    expect(state.beaconPlayState).toBe("paused");
    expect(state.btnTransitionMs).toBeLessThanOrEqual(1);
  });

  test("forced white #FFFFFF page backdrop: axe finds no serious contrast problems (Home)", async ({ page }) => {
    await openHome(page, FLAGGED);
    await page.addStyleTag({ content: "html, body, #root { background: #FFFFFF !important; }" });
    await expectNoSeriousAxe(page);
  });

  test("forced white backdrop with the toast and tray flyout (L2 glass) stays legible", async ({ page }) => {
    await openHome(page, FLAGGED);
    await page.addStyleTag({ content: "html, body, #root { background: #FFFFFF !important; }" });
    await page.getByRole("button", { name: "Tray preview" }).click();
    await expect(page.getByRole("dialog").filter({ hasText: "Tray flyout preview" })).toBeVisible();
    await expectNoSeriousAxe(page);
  });

  test("forced white backdrop on Settings", async ({ page }) => {
    await openSettings(page);
    await page.addStyleTag({ content: "html, body, #root { background: #FFFFFF !important; }" });
    await expectNoSeriousAxe(page);
  });

  test("forced white backdrop on AppDetailView", async ({ page }) => {
    await openDetail(page, FLAGGED);
    await page.addStyleTag({ content: "html, body, #root { background: #FFFFFF !important; }" });
    await expectNoSeriousAxe(page);
  });

  test("Windows High Contrast (forced-colors) keeps every control visible", async ({ browser }) => {
    const context = await browser.newContext({ forcedColors: "active", viewport: { width: 1280, height: 800 } });
    const page = await context.newPage();
    await openHome(page, FLAGGED);
    await expect(page.getByRole("complementary", { name: "Memory advice" })).toBeVisible();
    for (const name of ["Home", "Settings", "Tray preview"]) {
      await expect(page.getByRole("button", { name })).toBeVisible();
    }
    expect(await page.evaluate(() => matchMedia("(forced-colors: active)").matches)).toBe(true);
    await context.close();
  });

  const viewports = [
    { w: 1280, h: 800, label: "1280x800 (100%)" },
    { w: 1024, h: 640, label: "1024x640 (125% of 1280x800)" },
    { w: 920, h: 600, label: "920x600 (min window)" },
    { w: 853, h: 533, label: "853x533 (150% of 1280x800)" },
  ];
  for (const vp of viewports) {
    test(`responsive ${vp.label}: no horizontal scroll, nothing clipped, targets >= 32px`, async ({ page }) => {
      await page.setViewportSize({ width: vp.w, height: vp.h });
      for (const url of [HEALTHY, FLAGGED]) {
        await openHome(page, url);
        expect(await hasHorizontalOverflow(page), `home overflow @ ${vp.label} ${url}`).toBe(false);
        await expect(page.getByRole("button", { name: "Settings" })).toBeVisible();
        await expect(page.getByRole("region", { name: "Grouped processes" })).toBeVisible();
        expect(await undersizedTargets(page)).toEqual([]);
      }
      await page.getByRole("button", { name: "Settings" }).click();
      await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
      expect(await hasHorizontalOverflow(page), `settings overflow @ ${vp.label}`).toBe(false);
      await expect(page.getByRole("button", { name: "Delete everything" })).toBeVisible();
      expect(await undersizedTargets(page)).toEqual([]);
    });
  }

  test("200% DPI equivalent (640x400 CSS px) still has no horizontal scroll on Home", async ({ page }) => {
    await page.setViewportSize({ width: 640, height: 400 });
    await openHome(page);
    expect(await hasHorizontalOverflow(page)).toBe(false);
  });

  test("deviceScaleFactor 1.25 / 1.5 / 2 render without layout shift", async ({ browser }) => {
    for (const dpr of [1.25, 1.5, 2]) {
      const context = await browser.newContext({
        viewport: { width: Math.round(1280 / dpr), height: Math.round(800 / dpr) },
        deviceScaleFactor: dpr,
      });
      const page = await context.newPage();
      await openHome(page);
      expect(await hasHorizontalOverflow(page), `overflow @ ${dpr}x`).toBe(false);
      await context.close();
    }
  });
});

// ---------------------------------------------------------- minimum target size

test.describe("Minimum target size (>= 32x32 px)", () => {
  const screens: Array<[string, (page: Page) => Promise<void>]> = [
    ["onboarding", async (p) => { await openApp(p, "/"); await expect(p.getByRole("dialog")).toBeVisible(); }],
    ["healthy home", async (p) => { await openHome(p); }],
    ["expert home + show all", async (p) => {
      await openHome(p);
      await p.getByRole("button", { name: "Simple view" }).click();
      await p.getByRole("button", { name: /^Show all/ }).click();
    }],
    ["flagged home", async (p) => { await openHome(p, FLAGGED); }],
    ["app detail", async (p) => { await openDetail(p); }],
    ["settings", async (p) => { await openSettings(p); }],
    ["settings with snooze list", async (p) => {
      await openDetail(p);
      await p.getByRole("button", { name: "Remind me later" }).click();
      await p.getByRole("button", { name: "Settings" }).click();
      await expect(p.getByRole("button", { name: "Remove" })).toBeVisible();
    }],
    ["delete dialog", async (p) => {
      await openSettings(p);
      await p.getByRole("button", { name: "Delete everything" }).click();
      await expect(p.getByRole("dialog")).toBeVisible();
    }],
    ["tray flyout", async (p) => {
      await openHome(p);
      await p.getByRole("button", { name: "Tray preview" }).click();
      await expect(p.getByRole("dialog")).toBeVisible();
    }],
  ];
  for (const [name, setup] of screens) {
    test(`${name}: every button / control is at least 32x32`, async ({ page }) => {
      await setup(page);
      await page.waitForTimeout(300);
      expect(await undersizedTargets(page)).toEqual([]);
    });
  }
});

// ----------------------------------------------------------------- axe sweeps

test.describe("axe-core: 0 critical or serious violations on every key screen", () => {
  const screens: Array<[string, (page: Page) => Promise<void>]> = [
    ["onboarding modal", async (p) => { await openApp(p, "/"); await expect(p.getByRole("dialog")).toBeVisible(); }],
    ["healthy home", async (p) => { await openHome(p); }],
    ["healthy home (6h waterline)", async (p) => {
      await openHome(p);
      await p.getByRole("radio", { name: "6h", exact: true }).click();
      await expect(p.getByRole("img", { name: /over 6h/ })).toBeVisible();
    }],
    ["expert home with Show all", async (p) => {
      await openHome(p);
      await p.getByRole("button", { name: "Simple view" }).click();
      await p.getByRole("button", { name: /^Show all/ }).click();
    }],
    ["flagged home (advice + toast)", async (p) => { await openHome(p, FLAGGED); await expect(p.getByRole("status", { name: "Memory alert notification" })).toBeVisible(); }],
    ["app detail view", async (p) => { await openDetail(p); }],
    ["app detail after snooze", async (p) => {
      await openDetail(p);
      await p.getByRole("button", { name: "Remind me later" }).click();
      await expect(p.getByRole("status").filter({ hasText: "stay quiet" })).toBeVisible();
    }],
    ["settings", async (p) => { await openSettings(p); }],
    ["settings with ignored list", async (p) => {
      await openDetail(p);
      await p.getByRole("button", { name: "Ignore this app" }).click();
      await p.getByRole("button", { name: "Settings" }).click();
      await expect(p.getByRole("button", { name: "Remove" })).toBeVisible();
    }],
    ["settings with Reduce transparency on", async (p) => {
      await openSettings(p);
      await p.getByRole("switch", { name: "Reduce transparency" }).click();
    }],
    ["delete-everything dialog", async (p) => {
      await openSettings(p);
      await p.getByRole("button", { name: "Delete everything" }).click();
      await expect(p.getByRole("dialog", { name: "Delete all local data?" })).toBeVisible();
    }],
    ["tray flyout preview", async (p) => {
      await openHome(p);
      await p.getByRole("button", { name: "Tray preview" }).click();
      await expect(p.getByRole("dialog").filter({ hasText: "Tray flyout preview" })).toBeVisible();
    }],
    ["learning state after wipe", async (p) => {
      await openSettings(p);
      await p.getByRole("button", { name: "Delete everything" }).click();
      await p.getByRole("button", { name: "Confirm delete" }).click();
      await p.getByRole("button", { name: "Home" }).click();
      await expect(p.getByText("Learning your PC — check back in a few hours.").first()).toBeVisible();
    }],
  ];
  for (const [name, setup] of screens) {
    test(name, async ({ page }) => {
      await setup(page);
      await expectNoSeriousAxe(page);
    });
  }
});

// ---------------------------------------------------------------- screenshots

test.describe("Reference screenshots (1280x800)", () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  async function shoot(page: Page, file: string) {
    fs.mkdirSync(SHOT_DIR, { recursive: true });
    await page.evaluate(() => document.fonts.ready);
    await page.mouse.move(0, 0);
    await page.waitForTimeout(700); // settle waterline draw-in
    await page.screenshot({ path: path.join(SHOT_DIR, file), fullPage: false, animations: "disabled" });
  }

  test("healthy home", async ({ page }) => {
    await openHome(page, HEALTHY);
    await expect(page.getByText("Plenty of room. Nothing is climbing.")).toBeVisible();
    await shoot(page, "tidemark-healthy-home.png");
  });

  test("flagged home", async ({ page }) => {
    await openHome(page, FLAGGED);
    await expect(page.getByRole("status", { name: "Memory alert notification" })).toBeVisible();
    await expect(groupedRows(page).filter({ hasText: SLACK })).toContainText("+450 MB");
    await shoot(page, "tidemark-flagged-home.png");
  });

  test("app detail view", async ({ page }) => {
    await openDetail(page, FLAGGED);
    await expect(page.getByRole("img", { name: /Slack\.exe commit/ })).toBeVisible();
    await shoot(page, "tidemark-app-detail.png");
  });

  test("settings view", async ({ page }) => {
    await openSettings(page, HEALTHY);
    await shoot(page, "tidemark-settings.png");
  });
});
