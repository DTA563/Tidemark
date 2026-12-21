import { useState } from "react";
import { Eye, ShieldCheck, WifiOff } from "lucide-react";
import { BrandMark } from "./BrandMark";
import { Dialog } from "./Dialog";
import { Toggle } from "./Toggle";

interface OnboardingModalProps {
  open: boolean;
  onComplete: (startWithWindows: boolean) => Promise<void>;
}

export function OnboardingModal({ open, onComplete }: OnboardingModalProps) {
  const [startWithWindows, setStartWithWindows] = useState(true);
  const [saving, setSaving] = useState(false);

  const finish = async () => {
    if (saving) return;
    setSaving(true);
    try {
      await onComplete(startWithWindows);
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      open={open}
      title="Welcome to Tidemark"
      onClose={() => void finish()}
      closeLabel="Dismiss welcome"
    >
      <div className="flex flex-col gap-4">
        <div className="flex items-start gap-3">
          <BrandMark className="mt-0.5 h-7 w-7 shrink-0" />
          <p className="text-sm leading-relaxed" style={{ color: "var(--text-1)" }}>
            I watch what&apos;s using your memory and tell you when something looks wrong.
            Everything stays on this PC.
          </p>
        </div>

        <ul className="surface-solid flex flex-col gap-2.5 p-4 text-xs" style={{ color: "var(--text-2)" }}>
          <li className="flex items-center gap-2.5">
            <Eye className="h-4 w-4 shrink-0" style={{ color: "var(--tide)" }} aria-hidden="true" />
            <span>Reads process names and memory only.</span>
          </li>
          <li className="flex items-center gap-2.5">
            <ShieldCheck className="h-4 w-4 shrink-0" style={{ color: "var(--ok)" }} aria-hidden="true" />
            <span>Never closes anything by itself.</span>
          </li>
          <li className="flex items-center gap-2.5">
            <WifiOff className="h-4 w-4 shrink-0" style={{ color: "var(--tide)" }} aria-hidden="true" />
            <span>No account, no internet.</span>
          </li>
        </ul>

        <div className="surface-solid px-4 py-2">
          <Toggle
            label="Start silently with Windows"
            description="Runs quietly in your system tray when you sign in — no startup window. You can turn this off anytime."
            checked={startWithWindows}
            onChange={setStartWithWindows}
            disabled={saving}
          />
        </div>

        <div className="flex items-center justify-end gap-3 pt-1">
          <button
            type="button"
            disabled={saving}
            onClick={() => void finish()}
            className="btn-tactile instrument-transition inline-flex min-h-[36px] cursor-pointer items-center justify-center rounded-xl px-5 py-2 text-sm font-semibold disabled:opacity-50"
            style={{ backgroundColor: "var(--tide)", color: "var(--ink-0)" }}
          >
            Get started
          </button>
        </div>
      </div>
    </Dialog>
  );
}
