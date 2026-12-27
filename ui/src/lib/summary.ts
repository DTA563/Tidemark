import type { AppGroup, LeakAlert, Pulse } from "../bindings";
import { formatBytes, formatDurationMinutes, formatSlopePerHour } from "./format";

export function buildHomeDiagnosticSummary(pulse: Pulse, alerts: LeakAlert[]): string {
  const physUsed = Math.max(0, pulse.system.physTotal - pulse.system.physAvail);
  const commitPct =
    pulse.system.commitLimit > 0
      ? Math.round((pulse.system.commitTotal / pulse.system.commitLimit) * 100)
      : 0;

  const lines: string[] = [
    "**Tidemark Memory Snapshot**",
    `- Status: ${pulse.sentence}`,
    `- Physical RAM: ${formatBytes(physUsed)} / ${formatBytes(pulse.system.physTotal)} (${formatBytes(pulse.system.physAvail)} free)`,
    `- Commit charge: ${formatBytes(pulse.system.commitTotal)} / ${formatBytes(pulse.system.commitLimit)} (${commitPct}%) · Peak ${formatBytes(pulse.system.highWaterCommit)}`,
  ];

  if (alerts.length > 0) {
    lines.push("- Flagged climbs:");
    for (const alert of alerts.slice(0, 3)) {
      const matched = pulse.top.find((item) => item.key === alert.appKey);
      const displayName = matched?.name ?? "Unknown app";
      lines.push(
        `  - ${displayName}: +${formatBytes(alert.growthBytes)} over ${formatDurationMinutes(alert.windowMinutes)} (${formatSlopePerHour(alert.slopeBytesPerHour)}, ${alert.confidence} confidence)`,
      );
    }
  }

  const topFive = pulse.top.slice(0, 5);
  if (topFive.length > 0) {
    lines.push("- Top grouped apps:");
    for (const app of topFive) {
      lines.push(
        `  - ${app.name} (${app.procCount} proc${app.procCount === 1 ? "" : "s"}): ${formatBytes(app.privateWsBytes)} mem / ${formatBytes(app.commitBytes)} commit (${app.trend})`,
      );
    }
  }

  lines.push("");
  lines.push("_Measured locally by Tidemark (zero-telemetry Windows memory advisor)_");
  return lines.join("\n");
}

export function buildAppDiagnosticSummary(app: AppGroup, alert?: LeakAlert): string {
  const lines: string[] = [
    `**Tidemark App Snapshot — ${app.name}**`,
    `- Processes: ${app.procCount} · Trend: ${app.trend}`,
    `- Memory: ${formatBytes(app.privateWsBytes)} · Commit: ${formatBytes(app.commitBytes)}`,
  ];

  if (alert) {
    lines.push(
      `- Leak signal: +${formatBytes(alert.growthBytes)} over ${formatDurationMinutes(alert.windowMinutes)} (${formatSlopePerHour(alert.slopeBytesPerHour)}, ${alert.confidence} confidence)`,
    );
  }

  lines.push("");
  lines.push("_Measured locally by Tidemark (zero-telemetry Windows memory advisor)_");
  return lines.join("\n");
}

export async function copyTextToClipboard(text: string): Promise<boolean> {
  try {
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fall through to legacy textarea copy for non-secure or restricted webviews.
  }

  if (typeof document === "undefined") {
    return false;
  }
  try {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.setAttribute("readonly", "true");
    ta.style.position = "fixed";
    ta.style.left = "-9999px";
    document.body.appendChild(ta);
    ta.select();
    const ok = document.execCommand("copy");
    ta.remove();
    return ok;
  } catch {
    return false;
  }
}
