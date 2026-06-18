export type { SessionLimitsInfo as SessionExpiryInfo } from "./sessionLimitsDisplay";

export function formatRemainingTime(
  remainingMs: number,
  tr: (ru: string, en: string) => string,
): string {
  if (remainingMs <= 0) {
    return tr("истекла", "expired");
  }
  const hours = remainingMs / 3_600_000;
  if (hours >= 1) {
    const rounded = hours >= 10 ? Math.round(hours) : Math.round(hours * 10) / 10;
    return tr(`осталось ${rounded} ч`, `${rounded} h left`);
  }
  const minutes = Math.max(1, Math.ceil(remainingMs / 60_000));
  return tr(`осталось ${minutes} мин`, `${minutes} min left`);
}
