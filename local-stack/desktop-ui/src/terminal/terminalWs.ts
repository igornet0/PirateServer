import { invoke } from "@tauri-apps/api/core";
import type { TerminalSessionStatus } from "./types";

function httpToWs(base: string): string {
  const u = base.trim();
  if (u.startsWith("https://")) return `wss://${u.slice(8)}`;
  if (u.startsWith("http://")) return `ws://${u.slice(7)}`;
  return u;
}

export type TerminalWsCallbacks = {
  onMessage: (text: string) => void;
  onStatus: (status: TerminalSessionStatus, error: string | null) => void;
};

export type TerminalWsConnection = {
  send: (data: string) => void;
  close: () => void;
};

export async function connectHostTerminalWs(
  controlBase: string,
  callbacks: TerminalWsCallbacks,
): Promise<TerminalWsConnection> {
  const base = controlBase.trim();
  if (!base) throw new Error("controlBase is empty");

  callbacks.onStatus("connecting", null);

  const token = await invoke<string>("control_api_bearer_token_for_base", {
    baseUrl: base,
  });
  const url = `${httpToWs(base)}/api/v1/host-terminal/ws?access_token=${encodeURIComponent(token)}`;
  const ws = new WebSocket(url);
  ws.binaryType = "arraybuffer";
  const gen = Date.now();
  let active = true;

  ws.onopen = () => {
    if (!active) return;
    callbacks.onStatus("open", null);
  };

  ws.onerror = () => {
    if (!active) return;
    callbacks.onStatus(
      "error",
      "WebSocket error: enable CONTROL_API_HOST_TERMINAL=1 and check nginx WS proxy.",
    );
  };

  ws.onclose = () => {
    if (!active) return;
    callbacks.onStatus("idle", null);
  };

  ws.onmessage = (ev: MessageEvent) => {
    if (!active) return;
    let text = "";
    if (ev.data instanceof ArrayBuffer) {
      text = new TextDecoder().decode(ev.data);
    } else if (typeof ev.data === "string") {
      text = ev.data;
    }
    if (text) callbacks.onMessage(text);
  };

  return {
    send(data: string) {
      if (ws.readyState === WebSocket.OPEN) {
        ws.send(new TextEncoder().encode(data));
      }
    },
    close() {
      active = false;
      ws.close();
    },
  };
}
