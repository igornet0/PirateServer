export function parseVpnBundleImport(raw: unknown): string {
  if (!raw || typeof raw !== "object") {
    throw new Error("invalid JSON");
  }
  const o = raw as Record<string, unknown>;
  if (o.auth_vpn_bundle && typeof o.auth_vpn_bundle === "object") {
    return JSON.stringify(o.auth_vpn_bundle);
  }
  if (o.type === "pirate-proxy-session" && o.auth_vpn_bundle) {
    return JSON.stringify(o.auth_vpn_bundle);
  }
  if (o.id && o.url && o.key) {
    return JSON.stringify(o);
  }
  throw new Error("no auth_vpn_bundle in JSON");
}
