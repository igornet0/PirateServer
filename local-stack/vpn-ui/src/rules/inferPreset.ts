import type { DefaultRulesMeta } from "./types";

export const PRESET_IDS = [
  "combined",
  "anti-adw-only",
  "ru-full-only",
  "ru-block-domain-only",
  "custom",
] as const;

export type PresetId = (typeof PRESET_IDS)[number];

function norm(path?: string | null): string {
  return (path ?? "").trim().toLowerCase();
}

function isAntiAdw(v: string): boolean {
  return v === "@anti-adw" || v.endsWith("/anti-adw.json") || v.endsWith("anti-adw.json");
}

function isRuFull(v: string): boolean {
  return v === "@ru-full" || v.endsWith("/ru-full.json") || v.endsWith("ru-full.json");
}

function isRuBlockDomain(v: string): boolean {
  return (
    v === "@ru-block-domain" ||
    v.endsWith("/ru-block-domain.json") ||
    v.endsWith("ru-block-domain.json")
  );
}

/** Map current settings.json rule paths to the preset dropdown value. */
export function inferPresetFromMeta(meta: DefaultRulesMeta): PresetId {
  const block = norm(meta.blockJson);
  const pass = norm(meta.passJson);
  const our = norm(meta.ourJson);

  if (isAntiAdw(block) && isRuFull(pass) && isRuBlockDomain(our)) {
    return "combined";
  }
  if (isAntiAdw(block) && !pass && !our) {
    return "anti-adw-only";
  }
  if (!block && isRuFull(pass) && !our) {
    return "ru-full-only";
  }
  if (!block && !pass && isRuBlockDomain(our)) {
    return "ru-block-domain-only";
  }
  return "custom";
}
