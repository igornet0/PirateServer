import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import type { OperationProgressPayload } from "../progress/types";

export type TauriProgressState = {
  payload: OperationProgressPayload | null;
  percent: number;
};

export function useTauriProgress(
  eventName: string,
  active: boolean,
  toPercent: (ev: OperationProgressPayload) => number,
): TauriProgressState {
  const [payload, setPayload] = useState<OperationProgressPayload | null>(null);
  const [percent, setPercent] = useState(0);
  const activeRef = useRef(active);
  const toPercentRef = useRef(toPercent);

  useEffect(() => {
    activeRef.current = active;
  }, [active]);

  useEffect(() => {
    toPercentRef.current = toPercent;
  }, [toPercent]);

  useEffect(() => {
    if (!active) {
      return;
    }
    let unlisten: (() => void) | undefined;
    void listen<OperationProgressPayload>(eventName, (event) => {
      if (!activeRef.current) return;
      const ev = event.payload;
      setPayload(ev);
      setPercent(toPercentRef.current(ev));
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [eventName, active]);

  useEffect(() => {
    if (!active) {
      setPayload(null);
      setPercent(0);
    }
  }, [active]);

  return { payload, percent };
}
