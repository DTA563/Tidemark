import { useEffect, useRef, useState } from "react";

const DEFAULT_DURATION_MS = 320;

export function shouldSnapAnimatedNumber(): boolean {
  if (typeof window === "undefined" || typeof document === "undefined") {
    return true;
  }
  if (document.visibilityState === "hidden") {
    return true;
  }
  if (document.documentElement.getAttribute("data-window-focused") === "false") {
    return true;
  }
  if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) {
    return true;
  }
  return false;
}

export function useAnimatedNumber(target: number, durationMs = DEFAULT_DURATION_MS): number {
  const [display, setDisplay] = useState(target);
  const currentRef = useRef(target);
  const rafRef = useRef<number | null>(null);

  useEffect(() => {
    const startVal = currentRef.current;
    if (rafRef.current !== null) {
      window.cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
    }

    if (
      !Number.isFinite(target) ||
      !Number.isFinite(startVal) ||
      shouldSnapAnimatedNumber() ||
      Math.abs(target - startVal) < 1
    ) {
      currentRef.current = target;
      setDisplay(target);
      return;
    }

    const startTime = performance.now();
    const step = (now: number) => {
      const elapsed = now - startTime;
      const progress = Math.min(1, Math.max(0, elapsed / durationMs));
      const eased = 1 - Math.pow(1 - progress, 3);
      const next = startVal + (target - startVal) * eased;
      currentRef.current = next;
      setDisplay(next);

      if (progress < 1 && !shouldSnapAnimatedNumber()) {
        rafRef.current = window.requestAnimationFrame(step);
      } else {
        currentRef.current = target;
        setDisplay(target);
        rafRef.current = null;
      }
    };

    rafRef.current = window.requestAnimationFrame(step);

    return () => {
      if (rafRef.current !== null) {
        window.cancelAnimationFrame(rafRef.current);
        rafRef.current = null;
      }
    };
  }, [target, durationMs]);

  return display;
}
