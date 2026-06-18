import { invoke } from "@tauri-apps/api/core";

export type CmdPlaceholder = {
  name: string;
  options?: string[];
};

const AUTO_HOST_VARS = new Set(["ARCH", "OS", "LINUX_ARCH"]);

export async function fetchServerHostCmdDefaults(): Promise<Record<string, string>> {
  try {
    const raw = await invoke<string>("server_host_cmd_defaults");
    return JSON.parse(raw) as Record<string, string>;
  } catch {
    return {};
  }
}

export async function fetchCmdPlaceholders(path: string, phases: string[]): Promise<CmdPlaceholder[]> {
  const raw = await invoke<string>("project_cmd_placeholders", { path, phases });
  return JSON.parse(raw) as CmdPlaceholder[];
}

export function defaultCmdVarValues(
  placeholders: CmdPlaceholder[],
  hostDefaults: Record<string, string> = {},
): Record<string, string> {
  const out: Record<string, string> = {};
  for (const p of placeholders) {
    if (hostDefaults[p.name]) {
      out[p.name] = hostDefaults[p.name];
    } else {
      out[p.name] = p.options?.[0] ?? "";
    }
  }
  return out;
}

/** `null` when empty map — Tauri optional arg. */
export function cmdVarsInvokeArg(values: Record<string, string>): Record<string, string> | null {
  const trimmed: Record<string, string> = {};
  for (const [k, v] of Object.entries(values)) {
    const t = v.trim();
    if (t) trimmed[k] = t;
  }
  return Object.keys(trimmed).length > 0 ? trimmed : null;
}

export function filterAutoHostPlaceholders(
  placeholders: CmdPlaceholder[],
  hostDefaults: Record<string, string>,
): CmdPlaceholder[] {
  return placeholders.filter((p) => !(AUTO_HOST_VARS.has(p.name) && hostDefaults[p.name]));
}

export function mergeHostDefaultsIntoCmdVars(
  values: Record<string, string>,
  hostDefaults: Record<string, string>,
): Record<string, string> {
  return { ...hostDefaults, ...values };
}
