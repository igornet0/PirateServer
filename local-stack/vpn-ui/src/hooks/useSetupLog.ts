import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";

export type SetupLogLine = {
  line: string;
  level: string;
};

export function useSetupLog(enabled: boolean) {
  const [lines, setLines] = useState<SetupLogLine[]>([]);

  useEffect(() => {
    if (!enabled) return;
    let unlisten: (() => void) | undefined;
    void listen<{ line: string; level: string }>("setup-log", (event) => {
      setLines((prev) => [...prev, event.payload]);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [enabled]);

  const reset = () => setLines([]);

  return { lines, reset };
}
