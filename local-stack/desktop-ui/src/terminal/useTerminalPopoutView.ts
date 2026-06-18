import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  clearTerminalPopoutBootstrap,
  resolveTerminalPopoutBootstrap,
  type TerminalPopoutBootstrap,
} from "./terminalPopoutBootstrap";
import { connectHostTerminalWs, type TerminalWsConnection } from "./terminalWs";
import type { TerminalSessionStatus } from "./types";

export function useTerminalPopoutView(
  sessionId: string,
  containerRef: React.RefObject<HTMLDivElement | null>,
) {
  const termRef = useRef<Terminal | null>(null);
  const wsRef = useRef<TerminalWsConnection | null>(null);
  const [bootstrap, setBootstrap] = useState<TerminalPopoutBootstrap | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [status, setStatus] = useState<TerminalSessionStatus>("idle");
  const [error, setError] = useState<string | null>(null);

  const disconnect = useCallback(() => {
    wsRef.current?.close();
    wsRef.current = null;
    setStatus("idle");
    setError(null);
  }, []);

  const connect = useCallback(async () => {
    const base = bootstrap?.controlBase.trim();
    if (!base) return;
    disconnect();
    setError(null);
    try {
      const conn = await connectHostTerminalWs(base, {
        onMessage: (text) => {
          termRef.current?.write(text);
        },
        onStatus: (next, err) => {
          setStatus(next);
          setError(err);
          if (next === "idle" || next === "error") {
            wsRef.current = null;
          }
        },
      });
      wsRef.current = conn;
    } catch (e) {
      setStatus("error");
      setError(e instanceof Error ? e.message : String(e));
    }
  }, [bootstrap, disconnect]);

  useEffect(() => {
    const data = resolveTerminalPopoutBootstrap(sessionId);
    if (!data) {
      setLoadError("Missing terminal session data. Re-open the terminal from the main window.");
      setBootstrap(null);
      return;
    }
    setLoadError(null);
    setBootstrap(data);
    setStatus(data.status === "open" ? "idle" : data.status);
  }, [sessionId]);

  useEffect(() => {
    const el = containerRef.current;
    if (!el || !bootstrap) return;

    const term = new Terminal({
      cursorBlink: true,
      fontSize: 13,
      fontFamily:
        'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace',
      theme: { background: "#0c0c0c", foreground: "#e8e8e8" },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(el);
    fit.fit();
    termRef.current = term;
    term.focus();

    if (bootstrap.scrollback) {
      term.write(bootstrap.scrollback);
    }

    term.onData((data) => {
      wsRef.current?.send(data);
    });

    const ro = new ResizeObserver(() => {
      try {
        fit.fit();
      } catch {
        /* empty */
      }
    });
    ro.observe(el);

    return () => {
      ro.disconnect();
      wsRef.current?.close();
      wsRef.current = null;
      term.dispose();
      termRef.current = null;
    };
  }, [bootstrap, containerRef]);

  useEffect(() => {
    if (!bootstrap?.autoConnect) return;
    void connect();
  }, [bootstrap, connect]);

  useEffect(() => {
    if (status === "open") {
      termRef.current?.focus();
    }
  }, [status]);

  const handleClose = useCallback(() => {
    disconnect();
    clearTerminalPopoutBootstrap(sessionId);
  }, [sessionId, disconnect]);

  return {
    termRef,
    label: bootstrap?.label ?? "Terminal",
    status,
    error: loadError ?? error,
    loading: bootstrap === null && loadError === null,
    connect,
    disconnect,
    handleClose,
  };
}
