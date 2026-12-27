import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Square, X } from "lucide-react";
import { isTauriRuntime } from "../lib/ipc";
import { BrandMark } from "./BrandMark";

interface TitleBarProps {
  paused: boolean;
  flagged?: boolean;
}

export function TitleBar({ paused, flagged = false }: TitleBarProps) {
  const inTauri = isTauriRuntime();

  const handleMinimize = async () => {
    if (!inTauri) return;
    try {
      await getCurrentWindow().minimize();
    } catch {
      // Ignore outside native window context.
    }
  };

  const handleMaximize = async () => {
    if (!inTauri) return;
    try {
      await getCurrentWindow().toggleMaximize();
    } catch {
      // Ignore outside native window context.
    }
  };

  const handleClose = async () => {
    if (!inTauri) return;
    try {
      await getCurrentWindow().close();
    } catch {
      // Ignore outside native window context.
    }
  };

  return (
    <header
      data-tauri-drag-region
      className="z-30 flex h-11 shrink-0 items-center justify-between border-b px-4 select-none"
      style={{ borderColor: "var(--line)", backgroundColor: "var(--ink-1)" }}
    >
      <div data-tauri-drag-region className="flex items-center gap-2.5">
        <BrandMark className="h-6 w-6" flagged={flagged} />
        <span
          data-tauri-drag-region
          className="text-sm font-semibold tracking-tight"
          style={{ color: "var(--text-1)" }}
        >
          Tidemark
        </span>
        <span
          className="surface-solid inline-flex items-center gap-1.5 px-2.5 py-0.5 text-xs font-medium"
          style={{ color: paused ? "var(--warn)" : "var(--tide)" }}
        >
          <span className="relative inline-flex h-2 w-2 shrink-0 items-center justify-center" aria-hidden="true">
            {!paused ? (
              <span
                className="live-dot-ring absolute inset-0 rounded-full"
                style={{ backgroundColor: flagged ? "var(--warn)" : "var(--tide)" }}
              />
            ) : null}
            <span
              className="relative h-1.5 w-1.5 rounded-full"
              style={{
                backgroundColor: paused ? "var(--warn)" : flagged ? "var(--warn)" : "var(--tide)",
              }}
            />
          </span>
          <span>{paused ? "Paused" : inTauri ? "Local · Live Windows" : "Local · Preview"}</span>
        </span>
      </div>

      <div className="flex items-center gap-1" role="group" aria-label="Window controls">
        <button
          type="button"
          onClick={() => void handleMinimize()}
          aria-label="Minimize window"
          className="btn-tactile instrument-transition inline-flex h-8 min-h-[32px] w-8 min-w-[32px] cursor-pointer items-center justify-center rounded-lg hover:bg-white/10"
          style={{ color: "var(--text-2)" }}
        >
          <Minus className="h-4 w-4" aria-hidden="true" />
        </button>
        <button
          type="button"
          onClick={() => void handleMaximize()}
          aria-label="Maximize window"
          className="btn-tactile instrument-transition inline-flex h-8 min-h-[32px] w-8 min-w-[32px] cursor-pointer items-center justify-center rounded-lg hover:bg-white/10"
          style={{ color: "var(--text-2)" }}
        >
          <Square className="h-3.5 w-3.5" aria-hidden="true" />
        </button>
        <button
          type="button"
          onClick={() => void handleClose()}
          aria-label="Close window"
          className="btn-tactile instrument-transition inline-flex h-8 min-h-[32px] w-8 min-w-[32px] cursor-pointer items-center justify-center rounded-lg hover:bg-[#ff7a6b]/20 hover:text-[var(--alert)]"
          style={{ color: "var(--text-2)" }}
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>
    </header>
  );
}
