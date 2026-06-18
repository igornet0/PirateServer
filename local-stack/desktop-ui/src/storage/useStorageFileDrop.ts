import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useEffect, useState, type RefObject } from "react";

function isOverDropZone(zone: HTMLElement, x: number, y: number): boolean {
  const scale = window.devicePixelRatio || 1;
  const el = document.elementFromPoint(x / scale, y / scale);
  return Boolean(el && zone.contains(el));
}

type Options = {
  enabled: boolean;
  dropZoneRef: RefObject<HTMLElement | null>;
  onDropFiles: (paths: string[]) => void;
  uploadBusy: boolean;
};

export function useStorageFileDrop({ enabled, dropZoneRef, onDropFiles, uploadBusy }: Options): boolean {
  const [dragOver, setDragOver] = useState(false);

  useEffect(() => {
    if (!isTauri() || !enabled) {
      setDragOver(false);
      return;
    }

    let cancelled = false;
    let unlisten: (() => void) | undefined;

    void (async () => {
      const win = getCurrentWebviewWindow();
      unlisten = await win.onDragDropEvent((event) => {
        const zone = dropZoneRef.current;
        if (!zone) return;

        const { payload } = event;
        if (payload.type === "over") {
          const { x, y } = payload.position;
          setDragOver(isOverDropZone(zone, x, y));
        } else if (payload.type === "drop") {
          const { x, y } = payload.position;
          const { paths } = payload;
          setDragOver(false);
          if (uploadBusy || paths.length === 0) return;
          if (isOverDropZone(zone, x, y)) {
            onDropFiles(paths);
          }
        } else {
          setDragOver(false);
        }
      });
      if (cancelled) {
        unlisten();
      }
    })();

    return () => {
      cancelled = true;
      unlisten?.();
      setDragOver(false);
    };
  }, [enabled, dropZoneRef, onDropFiles, uploadBusy]);

  return dragOver;
}
