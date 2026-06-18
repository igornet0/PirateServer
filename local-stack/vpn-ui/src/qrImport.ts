import { invoke } from "@tauri-apps/api/core";
import { isMobileSync } from "./platform";

async function scanQrMobile(): Promise<string | null> {
  try {
    const { scan } = await import("@tauri-apps/plugin-barcode-scanner");
    const result = await scan({
      windowed: true,
    });
    const content = result?.content?.trim();
    return content || null;
  } catch {
    return null;
  }
}

export async function pickQrPayload(): Promise<string | null> {
  if (isMobileSync()) {
    return scanQrMobile();
  }
  const b64 = await invoke<string | null>("pick_qr_image_file");
  if (!b64) return null;
  const { decodeQrFromBase64Image } = await import("./qrDecode");
  return decodeQrFromBase64Image(b64);
}
