import { invoke } from "@tauri-apps/api/core";
import {
  formatActiveTimeBudget,
  formatBytesLimit,
  type SessionLimitsInfo,
} from "./sessionLimitsDisplay";

export type ConnectErrorKey =
  | "errorSignatureFailed"
  | "errorSessionExpired"
  | "errorTransportFailed"
  | "errorTunnelLogHint"
  | "errorUpdateRequired"
  | "errorActiveTimeExhausted"
  | "errorActiveTimeExhaustedGeneric"
  | "errorTrafficInLimit"
  | "errorTrafficOutLimit"
  | "errorTrafficTotalLimit"
  | "errorTrafficInLimitGeneric"
  | "errorTrafficOutLimitGeneric"
  | "errorTrafficTotalLimitGeneric";

export function isSessionExpiredError(text: string): boolean {
  const lower = text.toLowerCase();
  return (
    lower.includes("session expired") ||
    lower.includes("invalid session token") ||
    lower.includes("session revoked") ||
    lower.includes("subscription expired")
  );
}

export function isActiveTimeBudgetExhaustedError(text: string): boolean {
  const lower = text.toLowerCase();
  return (
    lower.includes("active time budget exhausted") ||
    lower.includes("session active time budget exhausted") ||
    lower.includes("proxy session active time budget exhausted")
  );
}

export function inferTrafficLimitKind(text: string): "in" | "out" | "total" | null {
  const lower = text.toLowerCase();
  if (lower.includes("inbound traffic limit")) return "in";
  if (lower.includes("outbound traffic limit")) return "out";
  if (lower.includes("total traffic limit")) return "total";
  return null;
}

function replaceLimitToken(template: string, limit: string): string {
  return template.replace("{limit}", limit);
}

export function resolveLimitErrorMessage(
  raw: string,
  t: (key: ConnectErrorKey) => string,
  tr: (ru: string, en: string) => string,
  limits?: SessionLimitsInfo | null,
): string | null {
  if (isActiveTimeBudgetExhaustedError(raw)) {
    const budgetSec = limits?.activeTimeBudgetSec;
    if (budgetSec && budgetSec > 0) {
      const limit = formatActiveTimeBudget(budgetSec, tr);
      return replaceLimitToken(t("errorActiveTimeExhausted"), limit);
    }
    return t("errorActiveTimeExhaustedGeneric");
  }

  const trafficKind = inferTrafficLimitKind(raw);
  if (trafficKind) {
    const bytes =
      trafficKind === "total"
        ? limits?.trafficTotalLimitBytes
        : trafficKind === "in"
          ? limits?.trafficInLimitBytes
          : limits?.trafficOutLimitBytes;
    const key =
      trafficKind === "total"
        ? bytes && bytes > 0
          ? "errorTrafficTotalLimit"
          : "errorTrafficTotalLimitGeneric"
        : trafficKind === "in"
          ? bytes && bytes > 0
            ? "errorTrafficInLimit"
            : "errorTrafficInLimitGeneric"
          : bytes && bytes > 0
            ? "errorTrafficOutLimit"
            : "errorTrafficOutLimitGeneric";
    const msg = t(key);
    if (bytes && bytes > 0 && msg.includes("{limit}")) {
      return replaceLimitToken(msg, formatBytesLimit(bytes, tr));
    }
    return msg;
  }

  return null;
}

export function inferConnectFailedStep(
  msg: string,
  raw: string,
): "auth" | "singbox" | "tun" | "permission" | "grpc" {
  const combined = `${msg} ${raw}`.toLowerCase();
  if (combined.includes("cancelled")) return "auth";
  if (combined.includes("permission") || combined.includes("vpn profile")) return "permission";
  if (isSessionExpiredError(combined) || combined.includes("signature")) return "grpc";
  if (combined.includes("sing-box")) return "singbox";
  if (combined.includes("tun") || combined.includes("privileged")) return "tun";
  return "grpc";
}

async function sessionExpiredFromLog(): Promise<boolean> {
  return isSessionExpiredError(await tunnelLogTail(30));
}

async function activeTimeExhaustedFromLog(): Promise<boolean> {
  return isActiveTimeBudgetExhaustedError(await tunnelLogTail(30));
}

async function trafficLimitFromLog(): Promise<string | null> {
  const tail = await tunnelLogTail(30);
  return inferTrafficLimitKind(tail) ? tail : null;
}

async function tunnelLogTail(lines: number): Promise<string> {
  try {
    return await invoke<string>("vpn_tunnel_log_tail", { lines });
  } catch {
    return "";
  }
}

function lastMeaningfulLogLine(tail: string): string | null {
  const skip = (line: string) => {
    const l = line.toLowerCase();
    return (
      l.startsWith("pirate-vpn board sing-box:") ||
      l.startsWith("pirate-vpn board: rlimit_nofile") ||
      l.includes("direct route") ||
      l.includes("split-tunnel active") ||
      l.includes("full vpn (final=")
    );
  };
  const lines = tail
    .trim()
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean)
    .filter((l) => !skip(l));
  return lines.length ? lines[lines.length - 1]! : null;
}

export async function resolveConnectError(
  raw: string,
  t: (key: ConnectErrorKey) => string,
  opts?: {
    limits?: SessionLimitsInfo | null;
    tr?: (ru: string, en: string) => string;
  },
): Promise<string> {
  const tr = opts?.tr ?? ((_ru, en) => en);
  const limits = opts?.limits ?? null;

  const limitMsg = resolveLimitErrorMessage(raw, t, tr, limits);
  if (limitMsg) return limitMsg;

  if (isSessionExpiredError(raw)) {
    return t("errorSessionExpired");
  }

  const lower = raw.toLowerCase();
  if (lower.includes("update required") || lower.includes("piratevpn update required")) {
    return t("errorUpdateRequired");
  }
  if (lower.includes("signature verification failed")) {
    return t("errorSignatureFailed");
  }
  if (lower.includes("transport error")) {
    const tail = await tunnelLogTail(50);
    const tailLower = tail.toLowerCase();
    if (isSessionExpiredError(tail) || tailLower.includes("permissiondenied")) {
      return t("errorSessionExpired");
    }
    if (tailLower.includes("signature verification failed")) {
      return t("errorSignatureFailed");
    }
    const limitFromLog = resolveLimitErrorMessage(tail, t, tr, limits);
    if (limitFromLog) return limitFromLog;
    const lastLine = lastMeaningfulLogLine(tail);
    const base = t("errorTransportFailed");
    if (lastLine && !raw.includes(lastLine)) {
      return `${base}\n${t("errorTunnelLogHint")}\n${lastLine}`;
    }
    return base;
  }
  if (isSessionExpiredError(raw) || (await sessionExpiredFromLog())) {
    return t("errorSessionExpired");
  }

  if (raw === "tunnel start timeout" || lower.includes("tunnel start timeout")) {
    try {
      const tail = await tunnelLogTail(30);
      const tailLower = tail.toLowerCase();
      if (tailLower.includes("signature verification failed")) {
        return t("errorSignatureFailed");
      }
      if (isSessionExpiredError(tail)) {
        return t("errorSessionExpired");
      }
      const limitFromLog = resolveLimitErrorMessage(tail, t, tr, limits);
      if (limitFromLog) return limitFromLog;
      const lastLine = tail
        .trim()
        .split("\n")
        .map((l) => l.trim())
        .filter(Boolean)
        .pop();
      if (lastLine) {
        return `${t("errorTunnelLogHint")}\n${lastLine}`;
      }
    } catch {
      // ignore log read errors
    }
  }

  if (lower.includes("permission denied") || lower.includes("permissiondenied")) {
    if (await sessionExpiredFromLog()) {
      return t("errorSessionExpired");
    }
    if (await activeTimeExhaustedFromLog()) {
      const fromLog = resolveLimitErrorMessage(
        "session active time budget exhausted",
        t,
        tr,
        limits,
      );
      if (fromLog) return fromLog;
    }
    try {
      const tail = await tunnelLogTail(20);
      const lastLine = tail
        .trim()
        .split("\n")
        .map((l) => l.trim())
        .filter(Boolean)
        .pop();
      if (lastLine && !raw.includes(lastLine)) {
        const limitFromLog = resolveLimitErrorMessage(lastLine, t, tr, limits);
        if (limitFromLog) return limitFromLog;
        return `${raw}\n${t("errorTunnelLogHint")}\n${lastLine}`;
      }
    } catch {
      // ignore log read errors
    }
  }

  const trafficLog = await trafficLimitFromLog();
  if (trafficLog) {
    const fromLog = resolveLimitErrorMessage(trafficLog, t, tr, limits);
    if (fromLog) return fromLog;
  }

  return raw;
}
