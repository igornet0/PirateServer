export type SessionLimitsInfo = {
  expiresAtMs: number | null;
  expired: boolean;
  expiringSoon: boolean;
  unlimited: boolean;
  remainingMs: number | null;
  activeTimeLimitEnabled: boolean;
  activeTimeBudgetSec: number | null;
  activeTimeUsedMs: number | null;
  activeTimeRemainingMs: number | null;
  trafficTotalLimitBytes: number | null;
  trafficInLimitBytes: number | null;
  trafficOutLimitBytes: number | null;
};

export function formatBytesLimit(
  bytes: number,
  tr: (ru: string, en: string) => string,
): string {
  if (bytes >= 1_000_000_000) {
    const gb = bytes / 1_000_000_000;
    const rounded = gb >= 10 ? Math.round(gb) : Math.round(gb * 10) / 10;
    return tr(`${rounded} ГБ`, `${rounded} GB`);
  }
  if (bytes >= 1_000_000) {
    const mb = bytes / 1_000_000;
    const rounded = mb >= 10 ? Math.round(mb) : Math.round(mb * 10) / 10;
    return tr(`${rounded} МБ`, `${rounded} MB`);
  }
  if (bytes >= 1_000) {
    const kb = bytes / 1_000;
    const rounded = kb >= 10 ? Math.round(kb) : Math.round(kb * 10) / 10;
    return tr(`${rounded} КБ`, `${rounded} KB`);
  }
  return tr(`${bytes} Б`, `${bytes} B`);
}

export function formatActiveTimeBudget(
  sec: number,
  tr: (ru: string, en: string) => string,
): string {
  const hours = sec / 3600;
  if (hours >= 1) {
    const rounded = hours >= 10 ? Math.round(hours) : Math.round(hours * 10) / 10;
    return tr(`${rounded} ч`, `${rounded} h`);
  }
  const minutes = Math.max(1, Math.ceil(sec / 60));
  return tr(`${minutes} мин`, `${minutes} min`);
}

export function hasTrafficLimits(info: SessionLimitsInfo): boolean {
  return (
    (info.trafficTotalLimitBytes ?? 0) > 0 ||
    (info.trafficInLimitBytes ?? 0) > 0 ||
    (info.trafficOutLimitBytes ?? 0) > 0
  );
}

export type SessionLimitBadge = {
  key: string;
  label: string;
  warn?: boolean;
};

export function sessionLimitBadges(
  info: SessionLimitsInfo | null | undefined,
  tr: (ru: string, en: string) => string,
  activeTimeLabel?: string | null,
  activeTimeWarn?: boolean,
): SessionLimitBadge[] {
  if (!info) return [];
  const badges: SessionLimitBadge[] = [];

  if (info.activeTimeLimitEnabled && (info.activeTimeBudgetSec ?? 0) > 0) {
    if (activeTimeLabel) {
      badges.push({
        key: "active-time",
        label: activeTimeLabel,
        warn: activeTimeWarn,
      });
    } else {
      const budget = formatActiveTimeBudget(info.activeTimeBudgetSec!, tr);
      badges.push({
        key: "active-time",
        label: tr(`лимит ${budget}`, `${budget} limit`),
      });
    }
  }

  if ((info.trafficTotalLimitBytes ?? 0) > 0) {
    badges.push({
      key: "traffic-total",
      label: tr(
        `трафик ≤ ${formatBytesLimit(info.trafficTotalLimitBytes!, tr)}`,
        `traffic ≤ ${formatBytesLimit(info.trafficTotalLimitBytes!, tr)}`,
      ),
    });
  } else {
    if ((info.trafficInLimitBytes ?? 0) > 0) {
      badges.push({
        key: "traffic-in",
        label: tr(
          `вх. ≤ ${formatBytesLimit(info.trafficInLimitBytes!, tr)}`,
          `in ≤ ${formatBytesLimit(info.trafficInLimitBytes!, tr)}`,
        ),
      });
    }
    if ((info.trafficOutLimitBytes ?? 0) > 0) {
      badges.push({
        key: "traffic-out",
        label: tr(
          `исх. ≤ ${formatBytesLimit(info.trafficOutLimitBytes!, tr)}`,
          `out ≤ ${formatBytesLimit(info.trafficOutLimitBytes!, tr)}`,
        ),
      });
    }
  }

  return badges;
}
