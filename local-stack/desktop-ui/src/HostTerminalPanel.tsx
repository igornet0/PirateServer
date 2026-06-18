import { isTauri } from "@tauri-apps/api/core";
import "@xterm/xterm/css/xterm.css";
import React, { useCallback, useEffect, useRef, useState } from "react";
import { useI18n } from "./i18n";
import { focusTerminalWindow, openTerminalWindow } from "./terminal/openTerminalWindow";
import { pruneStaleSessions, useTerminalSessionStore } from "./terminal/terminalSessionStore";
import { MAX_TERMINAL_SESSIONS } from "./terminal/types";
import { useTerminalView } from "./terminal/useTerminalView";

type Props = {
  controlBase: string;
  serverLabel: string;
  tr: (ru: string, en: string) => string;
  restartPending?: boolean;
  /** Called after terminal popout opens — e.g. close settings modal so main UI is usable. */
  onPopoutOpened?: () => void;
};

function sessionLimitMessage(tr: Props["tr"]): string {
  return tr(
    `Достигнут лимит: не более ${MAX_TERMINAL_SESSIONS} терминалов одновременно. Закройте одно из окон терминала.`,
    `Limit reached: at most ${MAX_TERMINAL_SESSIONS} terminals at once. Close a terminal window first.`,
  );
}

export function HostTerminalPanel({
  controlBase,
  serverLabel,
  tr,
  restartPending = false,
  onPopoutOpened,
}: Props) {
  const { t } = useI18n();
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [slotError, setSlotError] = useState<string | null>(null);
  const [initBusy, setInitBusy] = useState(false);

  const sessions = useTerminalSessionStore((s) => s.sessions);
  const getOrCreateEmbeddedSession = useTerminalSessionStore((s) => s.getOrCreateEmbeddedSession);
  const attachView = useTerminalSessionStore((s) => s.attachView);
  const connect = useTerminalSessionStore((s) => s.connect);
  const disconnect = useTerminalSessionStore((s) => s.disconnect);
  const canCreateSession = useTerminalSessionStore((s) => s.canCreateSession);

  const session = sessionId ? sessions.find((s) => s.id === sessionId) : undefined;
  const status = session?.status ?? "idle";
  const sessionError = session?.error ?? null;
  const isDetachedToWindow = Boolean(session?.windowLabel && !session?.embeddedAttached);
  const showTerminal = Boolean(sessionId && !isDetachedToWindow);

  useTerminalView(showTerminal ? sessionId : null, "embedded", containerRef);

  const initEmbeddedSession = useCallback(async (): Promise<boolean> => {
    const base = controlBase.trim();
    if (!base) {
      setSessionId(null);
      setSlotError(t("terminal.emptyControlBase"));
      return false;
    }

    setInitBusy(true);
    setSlotError(null);
    try {
      await pruneStaleSessions();
      const id = getOrCreateEmbeddedSession(base, serverLabel);
      setSessionId(id);
      return true;
    } catch (e) {
      if (e instanceof Error && e.message === "MAX_SESSIONS") {
        setSlotError(sessionLimitMessage(tr));
      } else {
        setSlotError(e instanceof Error ? e.message : String(e));
      }
      setSessionId(null);
      return false;
    } finally {
      setInitBusy(false);
    }
  }, [controlBase, serverLabel, getOrCreateEmbeddedSession, tr, t]);

  useEffect(() => {
    let cancelled = false;

    void (async () => {
      if (sessionId !== null) {
        if (!useTerminalSessionStore.getState().sessions.some((s) => s.id === sessionId)) {
          if (!cancelled) setSessionId(null);
        }
        return;
      }

      const base = controlBase.trim();
      if (!base) {
        if (!cancelled) {
          setSessionId(null);
          setSlotError(null);
        }
        return;
      }

      if (cancelled) return;
      await initEmbeddedSession();
    })();

    return () => {
      cancelled = true;
    };
  }, [controlBase, sessionId, initEmbeddedSession]);

  useEffect(() => {
    if (!sessionId) return;
    return useTerminalSessionStore.subscribe((state) => {
      if (!state.sessions.some((s) => s.id === sessionId)) {
        setSessionId((current) => (current === sessionId ? null : current));
      }
    });
  }, [sessionId]);

  const handleConnect = useCallback(async () => {
    if (!sessionId) return;
    setSlotError(null);
    await connect(sessionId);
  }, [sessionId, connect]);

  const handleDisconnect = useCallback(() => {
    if (!sessionId) return;
    disconnect(sessionId);
  }, [sessionId, disconnect]);

  const handlePopout = useCallback(async () => {
    if (!sessionId || !isTauri()) return;
    const result = await openTerminalWindow(sessionId);
    if (result.ok) {
      useTerminalSessionStore.getState().detachView(sessionId, "embedded");
      onPopoutOpened?.();
    } else {
      setSlotError(result.error);
    }
  }, [sessionId, onPopoutOpened]);

  const handleFocusPopout = useCallback(
    async (id: string) => {
      const result = await focusTerminalWindow(id);
      if (!result.ok) setSlotError(result.error);
    },
    [],
  );

  const handleNewEmbeddedSession = useCallback(async () => {
    const base = controlBase.trim();
    if (!base) return;
    setInitBusy(true);
    setSlotError(null);
    try {
      await pruneStaleSessions();
      if (!canCreateSession()) {
        setSlotError(sessionLimitMessage(tr));
        return;
      }
      const id = useTerminalSessionStore.getState().createSession(base, serverLabel);
      attachView(id, "embedded");
      setSessionId(id);
    } catch (e) {
      if (e instanceof Error && e.message === "MAX_SESSIONS") {
        setSlotError(sessionLimitMessage(tr));
      } else {
        setSlotError(e instanceof Error ? e.message : String(e));
      }
    } finally {
      setInitBusy(false);
    }
  }, [controlBase, serverLabel, canCreateSession, attachView, tr]);

  const detachedSessionsForBase = sessions.filter(
    (s) => s.controlBase === controlBase.trim() && s.windowLabel && !s.embeddedAttached,
  );

  const displayError = slotError ?? sessionError;
  const wsEnvHint =
    sessionError?.includes("CONTROL_API_HOST_TERMINAL") ||
    sessionError?.includes("WebSocket error")
      ? t("terminal.wsEnvHint")
      : null;

  return (
    <div className="space-y-3">
      <p className="text-xs leading-relaxed text-slate-500">{t("terminal.stepsHint")}</p>
      <p className="text-xs leading-relaxed text-slate-500">
        {tr(
          "Оболочка на хосте (пользователь ОС = процесс control-api). Требует переменных окружения на сервере; без TLS избегайте публичного доступа.",
          "Host shell (OS user is the control-api process). Requires server env vars; avoid public WAN without TLS.",
        )}
      </p>
      <p className="text-xs leading-relaxed text-slate-500">
        {tr(
          "«Отключить» закрывает только WebSocket-сессию терминала и не меняет JWT/login control-api.",
          '"Disconnect" only closes terminal WebSocket session and does not change control-api JWT/login.',
        )}
      </p>
      {restartPending ? (
        <p className="rounded-lg border border-amber-700/40 bg-amber-950/30 px-3 py-2 text-xs text-amber-100/95">
          {tr(
            "На сервере запланирован перезапуск control-api/deploy-server. Возможны короткие обрывы: дождитесь восстановления и переподключитесь.",
            "A control-api/deploy-server restart is scheduled on the server. Brief disconnects are expected: wait until it comes back, then reconnect.",
          )}
        </p>
      ) : null}

      {initBusy ? (
        <p className="text-sm text-slate-400">{t("terminal.initBusy")}</p>
      ) : null}

      {detachedSessionsForBase.length > 0 ? (
        <div className="space-y-2 rounded-xl border border-white/10 bg-white/[0.03] px-3 py-2">
          <p className="text-xs font-medium text-slate-300">
            {tr("Сессии в отдельном окне", "Sessions in separate window")}
          </p>
          {detachedSessionsForBase.map((s) => (
            <div key={s.id} className="flex flex-wrap items-center gap-2">
              <span className="text-xs text-slate-400">
                {s.label} — {s.status === "open" ? tr("подключено", "connected") : s.status}
              </span>
              {isTauri() ? (
                <button
                  type="button"
                  onClick={() => void handleFocusPopout(s.id)}
                  className="rounded-lg border border-sky-800/45 bg-sky-950/35 px-2 py-1 text-xs font-semibold text-sky-100 hover:bg-sky-950/50"
                >
                  {t("terminal.showWindow")}
                </button>
              ) : null}
            </div>
          ))}
        </div>
      ) : null}

      {isDetachedToWindow ? (
        <div className="space-y-2 rounded-xl border border-emerald-800/35 bg-emerald-950/20 px-3 py-3">
          <p className="text-sm text-emerald-100/90">
            {tr(
              "Терминал открыт в отдельном окне. Здесь можно создать новое подключение, если не достигнут лимит.",
              "Terminal is open in a separate window. You can start a new connection here if the limit allows.",
            )}
          </p>
          {isTauri() ? (
            <button
              type="button"
              onClick={() => void handleFocusPopout(sessionId!)}
              className="inline-flex items-center rounded-xl border border-sky-800/45 bg-sky-950/35 px-4 py-2 text-sm font-semibold text-sky-100 hover:bg-sky-950/50"
            >
              {t("terminal.showWindow")}
            </button>
          ) : null}
          {canCreateSession() ? (
            <button
              type="button"
              onClick={() => void handleNewEmbeddedSession()}
              disabled={initBusy}
              className="ml-2 inline-flex items-center rounded-xl border border-red-800/45 bg-red-950/40 px-4 py-2 text-sm font-semibold text-orange-100 hover:bg-red-950/55 disabled:opacity-40"
            >
              {tr("Новый терминал", "New terminal")}
            </button>
          ) : null}
        </div>
      ) : null}

      {!sessionId && !initBusy ? (
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void initEmbeddedSession()}
            disabled={!controlBase.trim()}
            className="inline-flex items-center rounded-xl border border-red-800/45 bg-red-950/40 px-4 py-2 text-sm font-semibold text-orange-100 hover:bg-red-950/55 disabled:opacity-40"
          >
            {t("terminal.createSession")}
          </button>
        </div>
      ) : null}

      {displayError ? (
        <div className="space-y-1">
          <p className="text-sm text-rose-300">{displayError}</p>
          {wsEnvHint ? <p className="text-xs text-slate-400">{wsEnvHint}</p> : null}
        </div>
      ) : null}

      {sessionId && !isDetachedToWindow ? (
        <>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              disabled={status === "connecting" || status === "open"}
              onClick={() => void handleConnect()}
              className="inline-flex items-center rounded-xl border border-red-800/45 bg-red-950/40 px-4 py-2 text-sm font-semibold text-orange-100 hover:bg-red-950/55 disabled:opacity-40"
            >
              {status === "connecting" ? "…" : tr("Подключить", "Connect")}
            </button>
            <button
              type="button"
              disabled={status !== "open" && status !== "connecting"}
              onClick={handleDisconnect}
              className="inline-flex items-center rounded-xl border border-white/15 bg-white/5 px-4 py-2 text-sm font-semibold text-slate-200 hover:bg-white/10 disabled:opacity-40"
            >
              {tr("Отключить", "Disconnect")}
            </button>
            {isTauri() ? (
              <button
                type="button"
                disabled={status !== "open"}
                onClick={() => void handlePopout()}
                className="inline-flex items-center rounded-xl border border-sky-800/45 bg-sky-950/35 px-4 py-2 text-sm font-semibold text-sky-100 hover:bg-sky-950/50 disabled:opacity-40"
              >
                {tr("Открыть отдельно", "Open separately")}
              </button>
            ) : null}
          </div>
          <div
            ref={containerRef}
            className="h-[min(420px,calc(90vh-18rem))] min-h-[200px] w-full overflow-hidden rounded-xl border border-white/10 bg-black"
          />
        </>
      ) : null}
    </div>
  );
}
