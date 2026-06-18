import { useEffect, useState } from "react";

function formatDuration(ms: number): string {
  const totalSec = Math.floor(ms / 1000);
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  if (h > 0) {
    return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }
  return `${m}:${String(s).padStart(2, "0")}`;
}

export function useConnectionTimer(running: boolean): string {
  const [startedAt, setStartedAt] = useState<number | null>(null);
  const [display, setDisplay] = useState("0:00");

  useEffect(() => {
    if (running) {
      setStartedAt((prev) => prev ?? Date.now());
    } else {
      setStartedAt(null);
      setDisplay("0:00");
    }
  }, [running]);

  useEffect(() => {
    if (!running || startedAt === null) return;
    const tick = () => setDisplay(formatDuration(Date.now() - startedAt));
    tick();
    const id = window.setInterval(tick, 1000);
    return () => window.clearInterval(id);
  }, [running, startedAt]);

  return display;
}
