import { invoke, isTauri } from "@tauri-apps/api/core";

async function copyWithExecCommand(text: string): Promise<boolean> {
  if (typeof document === "undefined") return false;
  const ta = document.createElement("textarea");
  ta.value = text;
  ta.setAttribute("readonly", "");
  ta.style.position = "fixed";
  ta.style.left = "-9999px";
  document.body.appendChild(ta);
  ta.select();
  let ok = false;
  try {
    ok = document.execCommand("copy");
  } catch {
    ok = false;
  }
  document.body.removeChild(ta);
  return ok;
}

/** Copy text to the system clipboard (Tauri native, then web API, then execCommand). */
export async function copyToClipboard(text: string): Promise<void> {
  if (!text) {
    throw new Error("empty clipboard payload");
  }
  if (isTauri()) {
    await invoke("write_clipboard_text", { text });
    return;
  }
  if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return;
    } catch {
      /* fall through */
    }
  }
  if (await copyWithExecCommand(text)) {
    return;
  }
  throw new Error("clipboard unavailable");
}
