import { listen } from "@tauri-apps/api/event";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { create } from "zustand";
import {
  emitPopoutOutput,
  emitPopoutState,
  emitPopoutStatus,
  TERMINAL_POPOUT_CLOSE,
  TERMINAL_POPOUT_CONNECT,
  TERMINAL_POPOUT_DISCONNECT,
  TERMINAL_POPOUT_INPUT,
  TERMINAL_POPOUT_READY,
  TERMINAL_POPOUT_SYNC,
  type PopoutSnapshot,
} from "./terminalBridge";
import { isTerminalPopoutWindow } from "./windowLabels";
import {
  MAX_TERMINAL_SESSIONS,
  SCROLLBACK_MAX_CHARS,
  type TerminalSessionMeta,
  type TerminalSessionStatus,
  type TerminalViewMode,
} from "./types";

function httpToWs(base: string): string {
  const u = base.trim();
  if (u.startsWith("https://")) return `wss://${u.slice(8)}`;
  if (u.startsWith("http://")) return `ws://${u.slice(7)}`;
  return u;
}

function appendScrollback(prev: string, chunk: string): string {
  const next = prev + chunk;
  if (next.length <= SCROLLBACK_MAX_CHARS) return next;
  return next.slice(next.length - SCROLLBACK_MAX_CHARS);
}

type WsRuntime = {
  ws: WebSocket;
  gen: number;
};

const wsRuntime = new Map<string, WsRuntime>();
const outputListeners = new Map<string, Set<(data: string) => void>>();

function emitOutput(sessionId: string, data: string) {
  const listeners = outputListeners.get(sessionId);
  if (listeners) {
    for (const fn of listeners) fn(data);
  }
  const session = useTerminalSessionStore.getState().getSession(sessionId);
  if (session?.windowLabel) {
    void emitPopoutOutput(sessionId, data);
  }
}

function subscribeOutput(sessionId: string, fn: (data: string) => void): () => void {
  let set = outputListeners.get(sessionId);
  if (!set) {
    set = new Set();
    outputListeners.set(sessionId, set);
  }
  set.add(fn);
  return () => {
    set!.delete(fn);
    if (set!.size === 0) outputListeners.delete(sessionId);
  };
}

type StoreState = {
  sessions: TerminalSessionMeta[];
  createSession: (controlBase: string, label: string) => string;
  getOrCreateEmbeddedSession: (controlBase: string, label: string) => string;
  getSession: (id: string) => TerminalSessionMeta | undefined;
  canCreateSession: () => boolean;
  pruneZombieSessionsSync: () => void;
  attachView: (sessionId: string, mode: TerminalViewMode) => void;
  detachView: (sessionId: string, mode: TerminalViewMode) => void;
  setWindowLabel: (sessionId: string, label: string | null) => void;
  connect: (sessionId: string) => Promise<void>;
  disconnect: (sessionId: string) => void;
  closeSession: (sessionId: string) => void;
  subscribeSessionOutput: (sessionId: string, fn: (data: string) => void) => () => void;
};

function sessionIsReserved(s: TerminalSessionMeta): boolean {
  if (s.embeddedAttached) return true;
  if (wsRuntime.has(s.id)) return true;
  if (s.status === "connecting" || s.status === "open") return true;
  if (s.windowLabel) return true;
  return false;
}

function patchSession(
  sessions: TerminalSessionMeta[],
  id: string,
  patch: Partial<TerminalSessionMeta>,
): TerminalSessionMeta[] {
  return sessions.map((s) => (s.id === id ? { ...s, ...patch } : s));
}

function setSessionStatus(
  set: (fn: (state: StoreState) => Partial<StoreState>) => void,
  id: string,
  status: TerminalSessionStatus,
  error: string | null = null,
) {
  set((state) => ({
    sessions: patchSession(state.sessions, id, { status, error }),
  }));
  const session = useTerminalSessionStore.getState().getSession(id);
  if (session?.windowLabel) {
    void emitPopoutStatus(id, status, error);
  }
}

export const useTerminalSessionStore = create<StoreState>((set, get) => ({
  sessions: [],

  createSession(controlBase, label) {
    const base = controlBase.trim();
    if (!base) throw new Error("controlBase is empty");
    if (!get().canCreateSession()) {
      throw new Error("MAX_SESSIONS");
    }
    const id = crypto.randomUUID();
    const session: TerminalSessionMeta = {
      id,
      controlBase: base,
      label: label.trim() || base,
      status: "idle",
      error: null,
      scrollback: "",
      embeddedAttached: false,
      windowAttached: false,
      windowLabel: null,
    };
    set((state) => ({ sessions: [...state.sessions, session] }));
    return id;
  },

  getSession(id) {
    return get().sessions.find((s) => s.id === id);
  },

  pruneZombieSessionsSync() {
    set((state) => ({
      sessions: state.sessions.filter((s) => sessionIsReserved(s)),
    }));
  },

  getOrCreateEmbeddedSession(controlBase, label) {
    get().pruneZombieSessionsSync();
    const base = controlBase.trim();
    if (!base) throw new Error("controlBase is empty");

    const existingEmbedded = get().sessions.find(
      (s) => s.controlBase === base && s.embeddedAttached,
    );
    if (existingEmbedded) return existingEmbedded.id;

    const reusable = get().sessions.find(
      (s) => s.controlBase === base && !sessionIsReserved(s),
    );
    if (reusable) {
      get().attachView(reusable.id, "embedded");
      return reusable.id;
    }

    if (!get().canCreateSession()) {
      throw new Error("MAX_SESSIONS");
    }
    const id = get().createSession(base, label);
    get().attachView(id, "embedded");
    return id;
  },

  canCreateSession() {
    get().pruneZombieSessionsSync();
    return get().sessions.filter((s) => sessionIsReserved(s)).length < MAX_TERMINAL_SESSIONS;
  },

  attachView(sessionId, mode) {
    set((state) => ({
      sessions: state.sessions.map((s) => {
        if (s.id !== sessionId) return s;
        if (mode === "embedded") return { ...s, embeddedAttached: true };
        return { ...s, windowAttached: true };
      }),
    }));
  },

  detachView(sessionId, mode) {
    set((state) => ({
      sessions: state.sessions.map((s) => {
        if (s.id !== sessionId) return s;
        if (mode === "embedded") return { ...s, embeddedAttached: false };
        return { ...s, windowAttached: false };
      }),
    }));
  },

  setWindowLabel(sessionId, label) {
    set((state) => ({
      sessions: patchSession(state.sessions, sessionId, { windowLabel: label }),
    }));
  },

  async connect(sessionId) {
    const session = get().getSession(sessionId);
    if (!session) return;
    const base = session.controlBase.trim();
    if (!base) {
      setSessionStatus(set, sessionId, "error", "controlBase is empty");
      return;
    }

    get().disconnect(sessionId);
    setSessionStatus(set, sessionId, "connecting", null);

    try {
      const token = await invoke<string>("control_api_bearer_token_for_base", {
        baseUrl: base,
      });
      const url = `${httpToWs(base)}/api/v1/host-terminal/ws?access_token=${encodeURIComponent(token)}`;
      const ws = new WebSocket(url);
      ws.binaryType = "arraybuffer";
      const myGen = Date.now();
      wsRuntime.set(sessionId, { ws, gen: myGen });

      ws.onopen = () => {
        const rt = wsRuntime.get(sessionId);
        if (!rt || rt.ws !== ws || rt.gen !== myGen) return;
        setSessionStatus(set, sessionId, "open", null);
      };

      ws.onerror = () => {
        const rt = wsRuntime.get(sessionId);
        if (!rt || rt.ws !== ws || rt.gen !== myGen) return;
        setSessionStatus(
          set,
          sessionId,
          "error",
          "WebSocket error: enable CONTROL_API_HOST_TERMINAL=1 and check nginx WS proxy.",
        );
      };

      ws.onclose = () => {
        const rt = wsRuntime.get(sessionId);
        if (!rt || rt.gen !== myGen) return;
        wsRuntime.delete(sessionId);
        setSessionStatus(set, sessionId, "idle", null);
      };

      ws.onmessage = (ev: MessageEvent) => {
        const rt = wsRuntime.get(sessionId);
        if (!rt || rt.ws !== ws || rt.gen !== myGen) return;
        let text = "";
        if (ev.data instanceof ArrayBuffer) {
          text = new TextDecoder().decode(ev.data);
        } else if (typeof ev.data === "string") {
          text = ev.data;
        }
        if (!text) return;
        set((state) => ({
          sessions: state.sessions.map((s) =>
            s.id === sessionId ? { ...s, scrollback: appendScrollback(s.scrollback, text) } : s,
          ),
        }));
        emitOutput(sessionId, text);
      };
    } catch (e) {
      wsRuntime.delete(sessionId);
      setSessionStatus(set, sessionId, "error", String(e));
    }
  },

  disconnect(sessionId) {
    const rt = wsRuntime.get(sessionId);
    if (rt) {
      wsRuntime.delete(sessionId);
      rt.ws.close();
    }
    setSessionStatus(set, sessionId, "idle", null);
  },

  closeSession(sessionId) {
    if (!get().getSession(sessionId)) return;
    get().disconnect(sessionId);
    outputListeners.delete(sessionId);
    set((state) => ({
      sessions: state.sessions.filter((s) => s.id !== sessionId),
    }));
  },

  subscribeSessionOutput(sessionId, fn) {
    return subscribeOutput(sessionId, fn);
  },
}));

export function sendTerminalInput(sessionId: string, data: string) {
  const rt = wsRuntime.get(sessionId);
  if (rt?.ws.readyState === WebSocket.OPEN) {
    rt.ws.send(new TextEncoder().encode(data));
  }
}

export function getTerminalScrollback(sessionId: string): string {
  return useTerminalSessionStore.getState().getSession(sessionId)?.scrollback ?? "";
}

export function getTerminalSessionSnapshot(sessionId: string): PopoutSnapshot | null {
  const s = useTerminalSessionStore.getState().getSession(sessionId);
  if (!s) return null;
  return {
    label: s.label,
    controlBase: s.controlBase,
    status: s.status,
    error: s.error,
    scrollback: s.scrollback,
  };
}

export async function pushPopoutSnapshot(sessionId: string): Promise<void> {
  const snap = getTerminalSessionSnapshot(sessionId);
  const payload: PopoutSnapshot =
    snap ??
    ({
      label: "Terminal",
      controlBase: "",
      status: "error",
      error: "Session not found in the main window. Keep PirateClient open.",
      scrollback: "",
    } satisfies PopoutSnapshot);
  await emitPopoutState(sessionId, payload);
}

let bridgePromise: Promise<void> | null = null;
let bridgeUnlisten: (() => void) | null = null;

/** Mount once in the main window — routes popout keyboard/sync to the live WebSocket. */
export function ensureTerminalPopoutBridge(): Promise<void> {
  if (bridgePromise) return bridgePromise;
  if (isTerminalPopoutWindow()) {
    bridgePromise = Promise.resolve();
    return bridgePromise;
  }

  bridgePromise = (async () => {
    const unlistenFns = await Promise.all([
      listen<{ sessionId: string; data: string }>(TERMINAL_POPOUT_INPUT, (ev) => {
        const { sessionId, data } = ev.payload;
        if (sessionId && typeof data === "string") sendTerminalInput(sessionId, data);
      }),
      listen<{ sessionId: string }>(TERMINAL_POPOUT_CONNECT, (ev) => {
        const { sessionId } = ev.payload;
        if (sessionId) void useTerminalSessionStore.getState().connect(sessionId);
      }),
      listen<{ sessionId: string }>(TERMINAL_POPOUT_DISCONNECT, (ev) => {
        const { sessionId } = ev.payload;
        if (sessionId) useTerminalSessionStore.getState().disconnect(sessionId);
      }),
      listen<{ sessionId: string }>(TERMINAL_POPOUT_CLOSE, (ev) => {
        const { sessionId } = ev.payload;
        if (!sessionId) return;
        useTerminalSessionStore.getState().closeSession(sessionId);
      }),
      listen<{ sessionId: string }>(TERMINAL_POPOUT_SYNC, (ev) => {
        const { sessionId } = ev.payload;
        if (!sessionId) return;
        void pushPopoutSnapshot(sessionId);
      }),
      listen<{ sessionId: string }>(TERMINAL_POPOUT_READY, (ev) => {
        const { sessionId } = ev.payload;
        if (!sessionId) return;
        void pushPopoutSnapshot(sessionId);
      }),
    ]);
    bridgeUnlisten = () => unlistenFns.forEach((fn) => fn());
  })();

  return bridgePromise;
}

export function stopTerminalPopoutBridge(): void {
  bridgeUnlisten?.();
  bridgeUnlisten = null;
  bridgePromise = null;
}

/** @deprecated use ensureTerminalPopoutBridge */
export function startTerminalPopoutBridge(): () => void {
  void ensureTerminalPopoutBridge();
  return () => stopTerminalPopoutBridge();
}

/** Drop idle slots and sessions whose popout window no longer exists. */
export async function pruneStaleSessions(): Promise<void> {
  const store = useTerminalSessionStore.getState();
  store.pruneZombieSessionsSync();

  if (!isTauri()) return;

  const liveLabels = new Set((await WebviewWindow.getAll()).map((w) => w.label));
  for (const s of [...useTerminalSessionStore.getState().sessions]) {
    if (s.windowLabel && !liveLabels.has(s.windowLabel)) {
      store.closeSession(s.id);
    }
  }
}
