import { emit, emitTo } from "@tauri-apps/api/event";
import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  MAIN_WINDOW_LABEL,
  popoutOutputEvent,
  popoutStateEvent,
  popoutStatusEvent,
  terminalWindowLabel,
} from "./windowLabels";
import type { TerminalSessionStatus } from "./types";

export type PopoutSnapshot = {
  label: string;
  controlBase: string;
  status: TerminalSessionStatus;
  error: string | null;
  scrollback: string;
};

/** Popout → main: Rust relay (works when frontend emit is blocked). */
export async function signalMainTerminalSync(sessionId: string): Promise<void> {
  if (!isTauri() || !sessionId) return;
  try {
    await invoke("terminal_popout_request_sync", { sessionId });
  } catch {
    await emit(TERMINAL_POPOUT_SYNC, { sessionId });
    await emit(TERMINAL_POPOUT_READY, { sessionId });
  }
}

async function emitToPopoutWindow<T>(
  sessionId: string,
  event: string,
  payload: T,
): Promise<void> {
  if (!isTauri()) return;
  const targetLabel = terminalWindowLabel(sessionId);
  try {
    await invoke("terminal_popout_emit", { targetLabel, event, payload });
  } catch {
    await emitTo(targetLabel, event, payload);
  }
}

/** Main → popout: targeted delivery via Rust emit_to. */
export function emitPopoutState(sessionId: string, payload: PopoutSnapshot): Promise<void> {
  return emitToPopoutWindow(sessionId, popoutStateEvent(sessionId), payload);
}

export function emitPopoutOutput(sessionId: string, data: string): Promise<void> {
  return emitToPopoutWindow(sessionId, popoutOutputEvent(sessionId), { data });
}

export function emitPopoutStatus(
  sessionId: string,
  status: TerminalSessionStatus,
  error: string | null,
): Promise<void> {
  return emitToPopoutWindow(sessionId, popoutStatusEvent(sessionId), { status, error });
}

/** @deprecated use signalMainTerminalSync */
export function emitToMain<T>(event: string, payload: T): Promise<void> {
  return emitTo(MAIN_WINDOW_LABEL, event, payload);
}

export { popoutOutputEvent, popoutStateEvent, popoutStatusEvent, terminalWindowLabel };

export const TERMINAL_POPOUT_READY = "terminal-popout-ready";
export const TERMINAL_POPOUT_SYNC = "terminal-popout-sync";

export const TERMINAL_POPOUT_INPUT = "terminal-popout-input";
export const TERMINAL_POPOUT_CONNECT = "terminal-popout-connect";
export const TERMINAL_POPOUT_DISCONNECT = "terminal-popout-disconnect";
export const TERMINAL_POPOUT_CLOSE = "terminal-popout-close";

/** Popout → main for keyboard and controls (global emit; main bridge listens). */
export async function emitPopoutToMain<T>(event: string, payload: T): Promise<void> {
  if (!isTauri()) return;
  try {
    await emit(event, payload);
  } catch {
    await emitTo(MAIN_WINDOW_LABEL, event, payload);
  }
}

/** Popout closed: tell main window to drop session state (Rust relay is most reliable). */
export async function signalMainTerminalClose(sessionId: string): Promise<void> {
  if (!isTauri() || !sessionId) return;
  try {
    await invoke("terminal_popout_notify_close", { sessionId });
  } catch {
    await emitPopoutToMain(TERMINAL_POPOUT_CLOSE, { sessionId });
  }
}
