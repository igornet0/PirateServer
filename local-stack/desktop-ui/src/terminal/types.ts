export type TerminalSessionStatus = "idle" | "connecting" | "open" | "error";

export type TerminalViewMode = "embedded" | "window";

export type TerminalSessionMeta = {
  id: string;
  controlBase: string;
  label: string;
  status: TerminalSessionStatus;
  error: string | null;
  scrollback: string;
  embeddedAttached: boolean;
  windowAttached: boolean;
  windowLabel: string | null;
};

export const MAX_TERMINAL_SESSIONS = 2;
export const SCROLLBACK_MAX_CHARS = 256 * 1024;
