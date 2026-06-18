import { invoke } from "@tauri-apps/api/core";

let cachedMobile: boolean | null = null;

export async function detectMobile(): Promise<boolean> {
  if (cachedMobile !== null) return cachedMobile;
  try {
    cachedMobile = await invoke<boolean>("vpn_is_mobile");
  } catch {
    cachedMobile = false;
  }
  return cachedMobile;
}

export function isMobileSync(): boolean {
  return cachedMobile === true;
}

export const connectStartCommand = () =>
  isMobileSync() ? "vpn_mobile_start" : "vpn_start";

export const connectStopCommand = () =>
  isMobileSync() ? "vpn_mobile_stop" : "vpn_stop";

export const statusCommand = () =>
  isMobileSync() ? "vpn_mobile_status" : "vpn_status";
