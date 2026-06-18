export const MAIN_WINDOW_LABEL = "main";

/** No hyphens — Tauri capability globs like `term*` fail on `terminal-{uuid}`. */
export function terminalWindowLabel(sessionId: string): string {
  return `term${sessionId.replace(/-/g, "")}`;
}

export function popoutStateEvent(sessionId: string): string {
  return `terminal-popout-state-${sessionId}`;
}

export function popoutOutputEvent(sessionId: string): string {
  return `terminal-output-${sessionId}`;
}

export function popoutStatusEvent(sessionId: string): string {
  return `terminal-status-${sessionId}`;
}

export function isTerminalPopoutWindow(): boolean {
  return Boolean(new URLSearchParams(window.location.search).get("terminalSession")?.trim());
}
