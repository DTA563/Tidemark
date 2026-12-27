import { getVersion } from "@tauri-apps/api/app";
import { useCallback, useEffect, useRef, useState } from "react";
import { Download, FileText, ShieldCheck, Trash2 } from "lucide-react";
import type { AppSettings, Sensitivity, SnoozedApp } from "../bindings";
import { exportCsvFile, exportDiagnosticsFile, formatIpcError, isTauriRuntime } from "../lib/ipc";
import { Dialog } from "./Dialog";
import { EmptyState } from "./EmptyState";
import { Segmented, type SegmentedOption } from "./Segmented";
import { Toggle } from "./Toggle";

const SENSITIVITY_OPTIONS: readonly SegmentedOption<Sensitivity>[] = [
  { value: "calm", label: "Calm" },
  { value: "balanced", label: "Balanced" },
  { value: "sensitive", label: "Sensitive" },
];

interface SettingsViewProps {
  settings: AppSettings;
  snoozes: SnoozedApp[];
  onUpdateSettings: (next: AppSettings | Partial<AppSettings>) => Promise<void>;
  onClearSnooze: (appKey: string) => Promise<void>;
  onWipeData: () => Promise<void>;
}

interface StatusNotice {
  kind: "info" | "error";
  text: string;
}

export function SettingsView({
  settings,
  snoozes,
  onUpdateSettings,
  onClearSnooze,
  onWipeData,
}: SettingsViewProps) {
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [statusNotice, setStatusNotice] = useState<StatusNotice | null>(null);
  const [busy, setBusy] = useState(false);
  const [appVersion, setAppVersion] = useState("v0.1.3");
  const [retentionDraft, setRetentionDraft] = useState(String(settings.retentionDays));
  const retentionDraftRef = useRef(String(settings.retentionDays));
  const retentionDaysRef = useRef(settings.retentionDays);
  const retentionTimerRef = useRef<number | null>(null);
  const onUpdateSettingsRef = useRef(onUpdateSettings);

  useEffect(() => {
    onUpdateSettingsRef.current = onUpdateSettings;
  }, [onUpdateSettings]);

  useEffect(() => {
    retentionDaysRef.current = settings.retentionDays;
    retentionDraftRef.current = String(settings.retentionDays);
    setRetentionDraft(String(settings.retentionDays));
  }, [settings.retentionDays]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    void getVersion()
      .then((ver) => {
        if (active && ver) {
          setAppVersion(ver.startsWith("v") ? ver : `v${ver}`);
        }
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  const patchSettings = useCallback(async (patch: Partial<AppSettings>) => {
    try {
      await onUpdateSettingsRef.current(patch);
      setStatusNotice((prev) => (prev?.kind === "error" ? null : prev));
    } catch (err) {
      setStatusNotice({
        kind: "error",
        text: formatIpcError(err, "Could not save that setting right now."),
      });
    }
  }, []);

  const clearRetentionTimer = () => {
    if (retentionTimerRef.current !== null) {
      window.clearTimeout(retentionTimerRef.current);
      retentionTimerRef.current = null;
    }
  };

  const commitRetentionDraft = useCallback(
    (rawValue: string) => {
      clearRetentionTimer();
      const parsed = Number.parseInt(rawValue, 10);
      if (Number.isNaN(parsed)) {
        const fallback = String(retentionDaysRef.current);
        retentionDraftRef.current = fallback;
        setRetentionDraft(fallback);
        return;
      }
      const clamped = Math.min(90, Math.max(1, parsed));
      const nextStr = String(clamped);
      retentionDraftRef.current = nextStr;
      setRetentionDraft(nextStr);
      if (clamped !== retentionDaysRef.current) {
        retentionDaysRef.current = clamped;
        void patchSettings({ retentionDays: clamped });
      }
    },
    [patchSettings],
  );

  useEffect(() => {
    return () => {
      if (retentionTimerRef.current !== null) {
        window.clearTimeout(retentionTimerRef.current);
        retentionTimerRef.current = null;
        const parsed = Number.parseInt(retentionDraftRef.current, 10);
        if (!Number.isNaN(parsed)) {
          const clamped = Math.min(90, Math.max(1, parsed));
          if (clamped !== retentionDaysRef.current) {
            void onUpdateSettingsRef.current({ retentionDays: clamped }).catch(() => {});
          }
        }
      }
    };
  }, []);

  const handleRetentionChange = (rawValue: string) => {
    retentionDraftRef.current = rawValue;
    setRetentionDraft(rawValue);
    clearRetentionTimer();
    if (rawValue.trim() === "") {
      return;
    }
    const parsed = Number.parseInt(rawValue, 10);
    if (Number.isNaN(parsed)) {
      return;
    }
    if (parsed > 90) {
      retentionDraftRef.current = "90";
      setRetentionDraft("90");
      if (retentionDaysRef.current !== 90) {
        retentionDaysRef.current = 90;
        void patchSettings({ retentionDays: 90 });
      }
      return;
    }
    if (parsed >= 1) {
      retentionTimerRef.current = window.setTimeout(() => {
        retentionTimerRef.current = null;
        if (parsed !== retentionDaysRef.current) {
          retentionDaysRef.current = parsed;
          void patchSettings({ retentionDays: parsed });
        }
      }, 250);
    }
  };

  const handleExportCsv = async () => {
    setBusy(true);
    try {
      const savedPath = await exportCsvFile();
      if (savedPath !== null) {
        setStatusNotice({
          kind: "info",
          text: `Exported local history to ${savedPath}.`,
        });
      }
    } catch (err) {
      setStatusNotice({
        kind: "error",
        text: formatIpcError(err, "Could not export CSV right now."),
      });
    } finally {
      setBusy(false);
    }
  };

  const handleExportDiagnostics = async () => {
    setBusy(true);
    try {
      const savedPath = await exportDiagnosticsFile();
      if (savedPath !== null) {
        setStatusNotice({
          kind: "info",
          text: `Saved anonymized diagnostics to ${savedPath}.`,
        });
      }
    } catch (err) {
      setStatusNotice({
        kind: "error",
        text: formatIpcError(err, "Could not export diagnostics right now."),
      });
    } finally {
      setBusy(false);
    }
  };

  const handleConfirmWipe = async () => {
    setBusy(true);
    try {
      await onWipeData();
      setConfirmOpen(false);
      setStatusNotice({
        kind: "info",
        text: "All local memory history and alert preferences have been deleted.",
      });
    } catch (err) {
      setStatusNotice({
        kind: "error",
        text: formatIpcError(err, "Could not delete local data right now."),
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-col gap-5" aria-label="Settings">
      <div className="surface-solid p-5">
        <h1 className="text-2xl font-semibold tracking-tight" style={{ color: "var(--text-1)" }}>
          Settings
        </h1>
        <p className="mt-1 text-sm" style={{ color: "var(--text-2)" }}>
          Everything stays on this PC. Changes apply right away.
        </p>
      </div>

      {statusNotice ? (
        <p
          role={statusNotice.kind === "error" ? "alert" : "status"}
          className="surface-solid px-4 py-2.5 text-sm font-medium"
          style={{
            color: statusNotice.kind === "error" ? "var(--alert)" : "var(--tide)",
            borderColor: statusNotice.kind === "error" ? "var(--alert)" : "var(--line)",
          }}
        >
          {statusNotice.text}
        </p>
      ) : null}

      {/* Section 1: General */}
      <section className="surface-solid p-5" aria-labelledby="settings-general">
        <h2 id="settings-general" className="text-base font-semibold" style={{ color: "var(--text-1)" }}>
          General
        </h2>
        <div className="mt-3 divide-y divide-[var(--line)]">
          <Toggle
            label="Start with Windows"
            description="Launch quietly to the tray when you sign in."
            checked={settings.startWithWindows}
            onChange={(checked) => void patchSettings({ startWithWindows: checked })}
          />
          <Toggle
            label="Reduce transparency"
            description="Replace glass blur with solid deep-water surfaces."
            checked={settings.reduceTransparency}
            onChange={(checked) => void patchSettings({ reduceTransparency: checked })}
          />
          <Toggle
            label="Expert mode"
            description="Show commit bytes and process counts in the app list."
            checked={settings.expertMode}
            onChange={(checked) => void patchSettings({ expertMode: checked })}
          />
        </div>
      </section>

      {/* Section 2: Alerts */}
      <section className="surface-solid p-5" aria-labelledby="settings-alerts">
        <h2 id="settings-alerts" className="text-base font-semibold" style={{ color: "var(--text-1)" }}>
          Alerts
        </h2>

        <div className="mt-4 flex flex-wrap items-center justify-between gap-4">
          <div>
            <p className="text-sm font-medium" style={{ color: "var(--text-1)" }}>
              Sensitivity
            </p>
            <p className="mt-0.5 text-xs" style={{ color: "var(--text-3)" }}>
              Calm waits for stronger evidence; Sensitive flags smaller steady climbs.
            </p>
          </div>
          <Segmented
            ariaLabel="Alert sensitivity"
            options={SENSITIVITY_OPTIONS}
            value={settings.sensitivity}
            onChange={(sensitivity) => void patchSettings({ sensitivity })}
          />
        </div>

        <div className="mt-4 divide-y divide-[var(--line)] border-t border-[var(--line)]">
          <Toggle
            label="Quiet alert sound"
            description="Play a gentle system chime once for high-confidence leak alerts."
            checked={settings.alertSound}
            onChange={(checked) => void patchSettings({ alertSound: checked })}
          />
          <Toggle
            label="Weekly local summary"
            description="Show one calm weekly notification with your peak memory level."
            checked={settings.weeklyDigest}
            onChange={(checked) => void patchSettings({ weeklyDigest: checked })}
          />
        </div>

        <div className="mt-5">
          <h3 className="text-sm font-medium" style={{ color: "var(--text-2)" }}>
            Snoozed &amp; ignored apps
          </h3>
          <div className="mt-3">
            {snoozes.length === 0 ? (
              <EmptyState
                icon={ShieldCheck}
                title="No snoozed or ignored apps"
                description="Apps you snooze for 24 h or ignore will appear here so you can restore them anytime."
              />
            ) : (
              <ul className="flex flex-col gap-2">
                {snoozes.map((entry) => (
                  <li
                    key={entry.appKey}
                    className="flex flex-wrap items-center justify-between gap-3 rounded-xl border px-3.5 py-2.5"
                    style={{ backgroundColor: "var(--ink-1)", borderColor: "var(--line)" }}
                  >
                    <div className="min-w-0 flex-1">
                      <p className="break-words text-sm font-medium" style={{ color: "var(--text-1)" }}>
                        {entry.appName}
                      </p>
                      <p className="text-xs" style={{ color: "var(--text-3)" }}>
                        {entry.mode === "ignored"
                          ? "Ignored"
                          : entry.untilTs
                            ? `Snoozed until ${new Date(entry.untilTs).toLocaleString()}`
                            : "Snoozed"}
                      </p>
                    </div>
                    <button
                      type="button"
                      onClick={() => void onClearSnooze(entry.appKey)}
                      className="btn-tactile surface-solid instrument-transition min-h-[32px] cursor-pointer px-3 py-1 text-xs font-medium hover:border-[var(--line-hi)]"
                      style={{ color: "var(--text-1)" }}
                    >
                      Remove
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </div>
      </section>

      {/* Section 3: Data */}
      <section className="surface-solid p-5" aria-labelledby="settings-data">
        <h2 id="settings-data" className="text-base font-semibold" style={{ color: "var(--text-1)" }}>
          Data
        </h2>

        <div className="mt-4 flex flex-wrap items-center justify-between gap-4">
          <label htmlFor="retention-days" className="flex-1">
            <span className="block text-sm font-medium" style={{ color: "var(--text-1)" }}>
              History length (days)
            </span>
            <span className="mt-0.5 block text-xs" style={{ color: "var(--text-3)" }}>
              Keep local memory samples for 1 to 90 days.
            </span>
          </label>
          <input
            id="retention-days"
            type="number"
            min={1}
            max={90}
            value={retentionDraft}
            onChange={(e) => handleRetentionChange(e.target.value)}
            onBlur={(e) => commitRetentionDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                commitRetentionDraft(e.currentTarget.value);
              }
            }}
            className="tabular-nums min-h-[36px] w-24 rounded-xl border px-3 py-1.5 text-sm font-medium"
            style={{
              backgroundColor: "var(--ink-1)",
              borderColor: "var(--line-hi)",
              color: "var(--text-1)",
            }}
          />
        </div>

        <div className="mt-5 flex flex-wrap items-center gap-3">
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleExportCsv()}
            className="btn-tactile surface-solid instrument-transition inline-flex min-h-[36px] cursor-pointer items-center gap-2 px-4 py-2 text-xs font-medium hover:border-[var(--line-hi)] disabled:opacity-50"
            style={{ color: "var(--text-1)" }}
          >
            <Download className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Export CSV</span>
          </button>

          <button
            type="button"
            disabled={busy}
            onClick={() => void handleExportDiagnostics()}
            className="btn-tactile surface-solid instrument-transition inline-flex min-h-[36px] cursor-pointer items-center gap-2 px-4 py-2 text-xs font-medium hover:border-[var(--line-hi)] disabled:opacity-50"
            style={{ color: "var(--text-1)" }}
          >
            <FileText className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Export diagnostics</span>
          </button>

          <button
            type="button"
            disabled={busy}
            onClick={() => setConfirmOpen(true)}
            className="btn-tactile surface-solid instrument-transition inline-flex min-h-[36px] cursor-pointer items-center gap-2 px-4 py-2 text-xs font-medium hover:border-[var(--alert)] disabled:opacity-50"
            style={{ color: "var(--alert)" }}
          >
            <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Delete everything</span>
          </button>
        </div>
      </section>

      {/* Section 4: About */}
      <section className="surface-solid p-5" aria-labelledby="settings-about">
        <h2 id="settings-about" className="text-base font-semibold" style={{ color: "var(--text-1)" }}>
          About
        </h2>
        <dl className="mt-3 grid grid-cols-1 gap-3 text-sm sm:grid-cols-3">
          <div>
            <dt className="text-xs" style={{ color: "var(--text-3)" }}>
              Version
            </dt>
            <dd className="tabular-nums mt-0.5 font-medium" style={{ color: "var(--text-1)" }}>
              {appVersion}
            </dd>
          </div>
          <div>
            <dt className="text-xs" style={{ color: "var(--text-3)" }}>
              Licence
            </dt>
            <dd className="mt-0.5 font-medium" style={{ color: "var(--text-1)" }}>
              MIT / Apache-2.0
            </dd>
          </div>
          <div>
            <dt className="text-xs" style={{ color: "var(--text-3)" }}>
              What we collect
            </dt>
            <dd className="mt-0.5 font-medium" style={{ color: "var(--ok)" }}>
              What we collect: nothing
            </dd>
          </div>
        </dl>
      </section>

      <Dialog
        open={confirmOpen}
        title="Delete all local data?"
        onClose={() => setConfirmOpen(false)}
      >
        <p className="text-sm leading-relaxed" style={{ color: "var(--text-2)" }}>
          This permanently clears recorded memory samples, high-water marks, and snoozed app rules
          from this PC. Tidemark will start fresh in Learning mode.
        </p>
        <div className="mt-5 flex flex-wrap items-center justify-end gap-3">
          <button
            type="button"
            onClick={() => setConfirmOpen(false)}
            className="btn-tactile surface-solid instrument-transition min-h-[36px] cursor-pointer px-4 py-2 text-xs font-medium"
            style={{ color: "var(--text-1)" }}
          >
            Cancel
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleConfirmWipe()}
            className="btn-tactile instrument-transition min-h-[36px] cursor-pointer rounded-xl px-4 py-2 text-xs font-semibold disabled:opacity-50"
            style={{ backgroundColor: "var(--alert)", color: "#070b10" }}
          >
            Confirm delete
          </button>
        </div>
      </Dialog>
    </div>
  );
}
