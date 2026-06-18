import { useEffect, useRef, useState } from "react";

import type { SessionLimitsInfo } from "../sessionLimitsDisplay";

const WARN_REMAINING_MS = 15 * 60 * 1000;

function formatDurationMs(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  if (h > 0) {
    return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }
  return `${m}:${String(s).padStart(2, "0")}`;
}

export type ActiveTimeRemainingState = {
  label: string;
  warn: boolean;
  exhausted: boolean;
};

export function useActiveTimeRemaining(
  sessionExpiry: SessionLimitsInfo | null,
  isRunning: boolean,
  tr: (ru: string, en: string) => string,
): ActiveTimeRemainingState | null {
  const syncRef = useRef<{ at: number; remaining: number } | null>(null);
  const [tick, setTick] = useState(0);

  useEffect(() => {
    if (sessionExpiry?.activeTimeRemainingMs != null) {
      syncRef.current = {
        at: Date.now(),
        remaining: sessionExpiry.activeTimeRemainingMs,
      };
    }
  }, [sessionExpiry?.activeTimeRemainingMs]);

  useEffect(() => {
    if (!sessionExpiry?.activeTimeLimitEnabled) return;
    if (sessionExpiry.activeTimeRemainingMs == null) return;
    if (!isRunning) return;
    const id = window.setInterval(() => setTick((n) => n + 1), 1000);
    return () => window.clearInterval(id);
  }, [
    isRunning,
    sessionExpiry?.activeTimeLimitEnabled,
    sessionExpiry?.activeTimeRemainingMs,
  ]);

  if (
    !sessionExpiry?.activeTimeLimitEnabled ||
    sessionExpiry.activeTimeRemainingMs == null
  ) {
    return null;
  }

  void tick;

  let remainingMs = sessionExpiry.activeTimeRemainingMs;
  if (isRunning && syncRef.current) {
    const elapsed = Date.now() - syncRef.current.at;
    remainingMs = Math.max(0, syncRef.current.remaining - elapsed);
  }

  const exhausted = remainingMs <= 0;
  const warn = !exhausted && remainingMs < WARN_REMAINING_MS;
  const formatted = formatDurationMs(remainingMs);

  if (exhausted) {
    return {
      label: tr("активное время исчерпано", "active time exhausted"),
      warn: true,
      exhausted: true,
    };
  }

  return {
    label: tr(`осталось ${formatted}`, `${formatted} left`),
    warn,
    exhausted: false,
  };
}
