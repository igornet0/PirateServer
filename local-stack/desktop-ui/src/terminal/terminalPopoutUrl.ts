import type { TerminalSessionMeta } from "./types";

export function terminalPopoutUrl(session: TerminalSessionMeta, autoConnect: boolean): string {
  const query = new URLSearchParams({
    terminalSession: session.id,
    controlBase: session.controlBase,
    label: session.label,
    autoConnect: autoConnect ? "1" : "0",
  });
  if (import.meta.env.DEV) {
    return `/?${query.toString()}`;
  }
  return `./index.html?${query.toString()}`;
}
