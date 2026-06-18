import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import "@xterm/xterm/css/xterm.css";
import React, { useCallback, useEffect, useRef } from "react";
import { signalMainTerminalClose } from "./terminal/terminalBridge";
import { useI18n } from "./i18n";
import { closeTerminalPopoutWindow } from "./terminal/openTerminalWindow";
import { useTerminalPopoutView } from "./terminal/useTerminalPopoutView";

type Props = {
  sessionId: string;
  tr: (ru: string, en: string) => string;
};

export function TerminalWindowPage({ sessionId, tr }: Props) {
  const { t } = useI18n();
  const containerRef = useRef<HTMLDivElement | null>(null);
  const { label, status, error, loading, connect, disconnect, handleClose } =
    useTerminalPopoutView(sessionId, containerRef);

  const handleDisconnect = useCallback(() => {
    disconnect();
  }, [disconnect]);

  const handleCloseWindow = useCallback(async () => {
    handleClose();
    await closeTerminalPopoutWindow(sessionId);
  }, [handleClose, sessionId]);

  useEffect(() => {
    if (!isTauri()) return;
    let unlisten: (() => void) | undefined;
    void getCurrentWebviewWindow()
      .onCloseRequested(() => {
        handleClose();
        void signalMainTerminalClose(sessionId);
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      unlisten?.();
    };
  }, [sessionId, handleClose]);

  const toggleAlwaysOnTop = useCallback(async () => {
    if (!isTauri()) return;
    const win = getCurrentWebviewWindow();
    const current = await win.isAlwaysOnTop();
    await win.setAlwaysOnTop(!current);
  }, []);

  const wsEnvHint =
    error?.includes("CONTROL_API_HOST_TERMINAL") || error?.includes("WebSocket error")
      ? t("terminal.wsEnvHint")
      : null;

  return (
    <div className="flex h-screen min-h-0 flex-col bg-[#050204] text-slate-100">
      <header className="flex shrink-0 flex-wrap items-center gap-2 border-b border-white/10 px-3 py-2">
        <h1 className="min-w-0 flex-1 truncate text-sm font-semibold text-slate-200">{label}</h1>
        <button
          type="button"
          disabled={status === "connecting" || status === "open"}
          onClick={() => void connect()}
          className="rounded-lg border border-red-800/45 bg-red-950/40 px-3 py-1.5 text-xs font-semibold text-orange-100 hover:bg-red-950/55 disabled:opacity-40"
        >
          {status === "connecting" ? "…" : tr("Подключить", "Connect")}
        </button>
        <button
          type="button"
          disabled={status !== "open" && status !== "connecting"}
          onClick={handleDisconnect}
          className="rounded-lg border border-white/15 bg-white/5 px-3 py-1.5 text-xs font-semibold text-slate-200 hover:bg-white/10 disabled:opacity-40"
        >
          {tr("Отключить", "Disconnect")}
        </button>
        {isTauri() ? (
          <button
            type="button"
            onClick={() => void toggleAlwaysOnTop()}
            className="rounded-lg border border-white/15 bg-white/5 px-3 py-1.5 text-xs font-semibold text-slate-200 hover:bg-white/10"
          >
            {tr("Поверх", "On top")}
          </button>
        ) : null}
        <button
          type="button"
          onClick={() => void handleCloseWindow()}
          className="rounded-lg border border-white/15 bg-white/5 px-3 py-1.5 text-xs font-semibold text-slate-200 hover:bg-white/10"
        >
          {tr("Закрыть", "Close")}
        </button>
      </header>
      {loading ? (
        <p className="shrink-0 px-3 py-2 text-sm text-slate-400">{t("terminal.initBusy")}</p>
      ) : null}
      {error ? (
        <div className="shrink-0 space-y-1 px-3 py-2">
          <p className="text-sm text-rose-300">{error}</p>
          {wsEnvHint ? <p className="text-xs text-slate-400">{wsEnvHint}</p> : null}
        </div>
      ) : null}
      <div ref={containerRef} className="min-h-0 flex-1 overflow-hidden bg-black" />
    </div>
  );
}
