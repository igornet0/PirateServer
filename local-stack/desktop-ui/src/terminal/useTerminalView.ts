import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import { useEffect, useRef } from "react";
import {
  getTerminalScrollback,
  sendTerminalInput,
  useTerminalSessionStore,
} from "./terminalSessionStore";
import type { TerminalViewMode } from "./types";

export function useTerminalView(
  sessionId: string | null,
  mode: TerminalViewMode,
  containerRef: React.RefObject<HTMLDivElement | null>,
) {
  const termRef = useRef<Terminal | null>(null);
  const attachView = useTerminalSessionStore((s) => s.attachView);
  const detachView = useTerminalSessionStore((s) => s.detachView);
  const subscribeSessionOutput = useTerminalSessionStore((s) => s.subscribeSessionOutput);

  useEffect(() => {
    if (!sessionId) return;
    const el = containerRef.current;
    if (!el) return;

    attachView(sessionId, mode);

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

    const scrollback = getTerminalScrollback(sessionId);
    if (scrollback) term.write(scrollback);

    term.onData((data) => sendTerminalInput(sessionId, data));

    const unsubOutput = subscribeSessionOutput(sessionId, (chunk) => {
      term.write(chunk);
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
      unsubOutput();
      term.dispose();
      termRef.current = null;
      detachView(sessionId, mode);
    };
  }, [sessionId, mode, attachView, detachView, subscribeSessionOutput, containerRef]);

  return { termRef };
}
