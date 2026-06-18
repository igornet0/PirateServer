import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow, WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { signalMainTerminalClose } from "./terminalBridge";
import { saveTerminalPopoutBootstrap } from "./terminalPopoutBootstrap";
import { terminalPopoutUrl } from "./terminalPopoutUrl";
import { useTerminalSessionStore } from "./terminalSessionStore";
import { isTerminalPopoutWindow, terminalWindowLabel } from "./windowLabels";

export { terminalPopoutUrl } from "./terminalPopoutUrl";
export { terminalWindowLabel } from "./windowLabels";

export type OpenTerminalWindowResult = { ok: true } | { ok: false; error: string };

async function destroyTerminalWebview(win: WebviewWindow): Promise<void> {
  try {
    await win.destroy();
  } catch {
    try {
      await win.close();
    } catch {
      /* window may already be gone */
    }
  }
}

function bindWindowClose(sessionId: string, win: WebviewWindow): void {
  void win.onCloseRequested(() => {
    if (!isTerminalPopoutWindow()) {
      useTerminalSessionStore.getState().closeSession(sessionId);
    }
    void signalMainTerminalClose(sessionId);
  });
}

/** Close popout webview and sync session teardown in the main window. */
export async function closeTerminalPopoutWindow(sessionId: string): Promise<void> {
  if (!isTauri()) return;
  await signalMainTerminalClose(sessionId);
  const win =
    isTerminalPopoutWindow() && getCurrentWebviewWindow().label === terminalWindowLabel(sessionId)
      ? getCurrentWebviewWindow()
      : await findTerminalWebview(sessionId);
  if (win) await destroyTerminalWebview(win);
}

async function findTerminalWebview(sessionId: string): Promise<WebviewWindow | null> {
  const label = terminalWindowLabel(sessionId);
  const direct = await WebviewWindow.getByLabel(label);
  if (direct) return direct;
  const all = await WebviewWindow.getAll();
  return all.find((w) => w.label === label) ?? null;
}

async function bringWindowToFront(win: WebviewWindow): Promise<void> {
  try {
    if (!(await win.isVisible())) {
      await win.show();
    }
  } catch {
    await win.show();
  }
  try {
    if (await win.isMinimized()) {
      await win.unminimize();
    }
  } catch {
    /* ignore */
  }
  await win.setFocus();
}

function createTerminalWebview(
  label: string,
  url: string,
  title: string,
): Promise<WebviewWindow> {
  return new Promise((resolve, reject) => {
    const webview = new WebviewWindow(label, {
      url,
      title,
      width: 960,
      height: 640,
      resizable: true,
    });

    void webview.once("tauri://created", () => {
      resolve(webview);
    });

    void webview.once("tauri://error", (event) => {
      const payload = event.payload;
      const message =
        typeof payload === "string"
          ? payload
          : payload && typeof payload === "object" && "message" in payload
            ? String((payload as { message: unknown }).message)
            : "Failed to create terminal window";
      reject(new Error(message));
    });
  });
}

function markPopoutAttached(sessionId: string): void {
  const store = useTerminalSessionStore.getState();
  store.attachView(sessionId, "window");
  store.setWindowLabel(sessionId, terminalWindowLabel(sessionId));
}

function preparePopoutSession(sessionId: string): void {
  const store = useTerminalSessionStore.getState();
  const session = store.getSession(sessionId);
  if (!session) return;

  const wasLive = session.status === "open" || session.status === "connecting";
  store.disconnect(sessionId);

  saveTerminalPopoutBootstrap({
    sessionId: session.id,
    controlBase: session.controlBase,
    label: session.label,
    scrollback: session.scrollback,
    autoConnect: wasLive,
    status: wasLive ? "idle" : session.status,
  });
}

export async function openTerminalWindow(sessionId: string): Promise<OpenTerminalWindowResult> {
  if (!isTauri()) {
    return { ok: false, error: "Terminal popout requires the Tauri desktop app." };
  }

  const session = useTerminalSessionStore.getState().getSession(sessionId);
  if (!session) {
    return { ok: false, error: "Terminal session not found." };
  }

  try {
    preparePopoutSession(sessionId);

    const existing = await findTerminalWebview(sessionId);
    if (existing) {
      bindWindowClose(sessionId, existing);
      await bringWindowToFront(existing);
      markPopoutAttached(sessionId);
      return { ok: true };
    }

    const fresh = useTerminalSessionStore.getState().getSession(sessionId);
    if (!fresh) {
      return { ok: false, error: "Terminal session not found." };
    }

    const label = terminalWindowLabel(sessionId);
    const title = `${fresh.label} — Terminal`;
    const wasLive = session.status === "open" || session.status === "connecting";
    const url = terminalPopoutUrl(fresh, wasLive);
    const webview = await createTerminalWebview(label, url, title);

    bindWindowClose(sessionId, webview);
    markPopoutAttached(sessionId);

    return { ok: true };
  } catch (e) {
    return { ok: false, error: e instanceof Error ? e.message : String(e) };
  }
}

/** Focus an existing popout, or recreate it if the session is still alive. */
export async function focusTerminalWindow(sessionId: string): Promise<OpenTerminalWindowResult> {
  if (!isTauri()) {
    return { ok: false, error: "Terminal popout requires the Tauri desktop app." };
  }

  const session = useTerminalSessionStore.getState().getSession(sessionId);
  if (!session) {
    return { ok: false, error: "Terminal session not found." };
  }

  const win = await findTerminalWebview(sessionId);
  if (win) {
    try {
      bindWindowClose(sessionId, win);
      preparePopoutSession(sessionId);
      await bringWindowToFront(win);
      markPopoutAttached(sessionId);
      return { ok: true };
    } catch (e) {
      return { ok: false, error: e instanceof Error ? e.message : String(e) };
    }
  }

  return openTerminalWindow(sessionId);
}
