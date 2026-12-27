import type { HistoryRange } from "../bindings";

const KB = 1024;
const MB = KB * 1024;
const GB = MB * 1024;

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return "0 MB";
  }
  if (bytes >= GB) {
    return `${(bytes / GB).toFixed(1)} GB`;
  }
  if (bytes >= MB) {
    return `${Math.round(bytes / MB)} MB`;
  }
  if (bytes >= KB) {
    return `${Math.round(bytes / KB)} KB`;
  }
  return `${Math.round(bytes)} B`;
}

export function formatSlopePerHour(bytesPerHour: number): string {
  const abs = Math.abs(bytesPerHour);
  const sign = bytesPerHour >= 0 ? "+" : "-";
  return `${sign}${formatBytes(abs)}/h`;
}

export function formatSignedBytes(bytes: number): string {
  const abs = Math.abs(bytes);
  const sign = bytes >= 0 ? "+" : "-";
  return `${sign}${formatBytes(abs)}`;
}

export function formatDurationMinutes(minutes: number): string {
  if (!Number.isFinite(minutes) || minutes <= 0) {
    return "just now";
  }
  if (minutes >= 60) {
    const hours = Math.round((minutes / 60) * 10) / 10;
    return `${hours} h`;
  }
  return `${Math.round(minutes)} min`;
}

export function formatTimeLabel(tsUnixS: number, range: HistoryRange): string {
  const date = new Date(tsUnixS * 1000);
  if (range === "7d" || range === "14d") {
    return date.toLocaleDateString(undefined, { month: "short", day: "numeric" });
  }
  return date.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
}
