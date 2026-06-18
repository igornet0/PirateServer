import { isTauri } from "@tauri-apps/api/core";
import { emitTo } from "@tauri-apps/api/event";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { isMobileSync } from "../platform";

export const RULES_WINDOW_LABEL = "rules";
export const RULES_RELOAD_EVENT = "rules-reload";

function rulesWindowUrl(): string {
  const base = `${window.location.origin}${window.location.pathname}`;
  return `${base}?rulesWindow=1`;
}

async function bringToFront(win: WebviewWindow): Promise<void> {
  try {
    if (!(await win.isVisible())) await win.show();
  } catch {
    await win.show();
  }
  try {
    if (await win.isMinimized()) await win.unminimize();
  } catch {
    /* ignore */
  }
  await win.setFocus();
}

function createRulesWebview(title: string): Promise<WebviewWindow> {
  return new Promise((resolve, reject) => {
    const webview = new WebviewWindow(RULES_WINDOW_LABEL, {
      url: rulesWindowUrl(),
      title,
      width: 760,
      height: 680,
      resizable: true,
    });
    void webview.once("tauri://created", () => resolve(webview));
    void webview.once("tauri://error", (event) => {
      const payload = event.payload;
      const message =
        typeof payload === "string"
          ? payload
          : payload && typeof payload === "object" && "message" in payload
            ? String((payload as { message: unknown }).message)
            : "Failed to create rules window";
      reject(new Error(message));
    });
  });
}

export async function openRulesWindow(title: string): Promise<{ ok: true } | { ok: false; error: string }> {
  if (!isTauri()) {
    return { ok: false, error: "Rules window requires the Tauri desktop app." };
  }
  if (isMobileSync()) {
    const url = new URL(window.location.href);
    url.searchParams.set("rulesWindow", "1");
    window.location.href = url.toString();
    return { ok: true };
  }
  try {
    const existing = await WebviewWindow.getByLabel(RULES_WINDOW_LABEL);
    if (existing) {
      await bringToFront(existing);
      await emitTo(RULES_WINDOW_LABEL, RULES_RELOAD_EVENT, {});
      return { ok: true };
    }
    await createRulesWebview(title);
    return { ok: true };
  } catch (e) {
    return { ok: false, error: e instanceof Error ? e.message : String(e) };
  }
}
