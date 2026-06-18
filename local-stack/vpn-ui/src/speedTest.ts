import { invoke } from "@tauri-apps/api/core";

export type TunnelSpeedTestResult = {
  ok: boolean;
  error?: string | null;
  rttMinMs?: number | null;
  rttAvgMs?: number | null;
  downloadMbps?: number | null;
  viaProxy: boolean;
  testedAtMs: number;
};

const CACHE_PREFIX = "pirate-vpn-speed:";

export function loadCachedSpeedTest(profileId: string): TunnelSpeedTestResult | null {
  try {
    const raw = localStorage.getItem(`${CACHE_PREFIX}${profileId}`);
    if (!raw) return null;
    return JSON.parse(raw) as TunnelSpeedTestResult;
  } catch {
    return null;
  }
}

export function saveCachedSpeedTest(profileId: string, result: TunnelSpeedTestResult): void {
  try {
    localStorage.setItem(`${CACHE_PREFIX}${profileId}`, JSON.stringify(result));
  } catch {
    /* ignore quota errors */
  }
}

export function clearCachedSpeedTest(profileId: string): void {
  try {
    localStorage.removeItem(`${CACHE_PREFIX}${profileId}`);
  } catch {
    /* ignore */
  }
}

export async function runTunnelSpeedTest(profileId: string): Promise<TunnelSpeedTestResult> {
  const raw = await invoke<string>("vpn_tunnel_speed_test", { profileId });
  const result = JSON.parse(raw) as TunnelSpeedTestResult;
  if (result.ok) {
    saveCachedSpeedTest(profileId, result);
  }
  return result;
}

export function formatSpeedTestResult(result: TunnelSpeedTestResult): string {
  const parts: string[] = [];
  const rtt = result.rttMinMs ?? result.rttAvgMs;
  if (rtt != null && Number.isFinite(rtt)) {
    parts.push(`${Math.round(rtt)} ms`);
  }
  if (result.downloadMbps != null && Number.isFinite(result.downloadMbps)) {
    parts.push(`↓ ${result.downloadMbps.toFixed(1)} Mbps`);
  }
  return parts.join(" · ");
}
