import type { TerminalSessionStatus } from "./types";

export type TerminalPopoutBootstrap = {
  sessionId: string;
  controlBase: string;
  label: string;
  scrollback: string;
  autoConnect: boolean;
  status: TerminalSessionStatus;
};

const storageKey = (sessionId: string) => `pirate-terminal-bootstrap:${sessionId}`;

export function saveTerminalPopoutBootstrap(data: TerminalPopoutBootstrap): void {
  try {
    sessionStorage.setItem(storageKey(data.sessionId), JSON.stringify(data));
  } catch {
    /* ignore quota errors */
  }
}

export function loadTerminalPopoutBootstrap(sessionId: string): TerminalPopoutBootstrap | null {
  try {
    const raw = sessionStorage.getItem(storageKey(sessionId));
    if (!raw) return null;
    const parsed = JSON.parse(raw) as TerminalPopoutBootstrap;
    if (parsed.sessionId !== sessionId || !parsed.controlBase?.trim()) return null;
    return parsed;
  } catch {
    return null;
  }
}

export function clearTerminalPopoutBootstrap(sessionId: string): void {
  sessionStorage.removeItem(storageKey(sessionId));
}

export function bootstrapFromUrl(sessionId: string): TerminalPopoutBootstrap | null {
  const params = new URLSearchParams(window.location.search);
  const controlBase = params.get("controlBase")?.trim() ?? "";
  const label = params.get("label")?.trim() ?? "Terminal";
  if (!controlBase) return null;
  return {
    sessionId,
    controlBase,
    label,
    scrollback: "",
    autoConnect: params.get("autoConnect") === "1",
    status: "idle",
  };
}

export function resolveTerminalPopoutBootstrap(sessionId: string): TerminalPopoutBootstrap | null {
  return loadTerminalPopoutBootstrap(sessionId) ?? bootstrapFromUrl(sessionId);
}
