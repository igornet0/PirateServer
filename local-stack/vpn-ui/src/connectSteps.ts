import type { ConnectStep, ConnectStepId } from "./components/ConnectProgressModal";
import { isMobileSync } from "./platform";

const DESKTOP_STEPS: ConnectStepId[] = ["auth", "singbox", "tun", "grpc"];
const MOBILE_STEPS: ConnectStepId[] = ["auth", "singbox", "permission", "grpc"];

export function connectStepOrder(): ConnectStepId[] {
  return isMobileSync() ? MOBILE_STEPS : DESKTOP_STEPS;
}

function stepOrderFrom(steps: ConnectStep[]): ConnectStepId[] {
  return steps
    .filter((s) => s.id !== "done" && s.id !== "error")
    .map((s) => s.id);
}

export function initialConnectSteps(
  labels: Record<ConnectStepId, string>,
  options?: { includeSetup?: boolean },
): ConnectStep[] {
  const base = connectStepOrder();
  const visible: ConnectStepId[] = options?.includeSetup
    ? ["setup", ...base]
    : base;
  const first = visible[0];
  return [
    ...visible.map((id) => ({
      id,
      label: labels[id],
      state: (id === first ? "active" : "pending") as ConnectStep["state"],
    })),
    { id: "done", label: labels.done, state: "pending" },
    { id: "error", label: labels.error, state: "pending" },
  ];
}

export function advanceConnectStep(steps: ConnectStep[], activeId: ConnectStepId): ConnectStep[] {
  const order = stepOrderFrom(steps);
  const idx = order.indexOf(activeId);
  return steps.map((s) => {
    if (s.id === "done" || s.id === "error") return s;
    const sidx = order.indexOf(s.id);
    if (sidx === -1) return s;
    if (sidx < idx) return { ...s, state: "done" as const };
    if (s.id === activeId) return { ...s, state: "active" as const };
    return { ...s, state: "pending" as const };
  });
}

export function markConnectSuccess(steps: ConnectStep[]): ConnectStep[] {
  const order = stepOrderFrom(steps);
  return steps.map((s) => {
    if (s.id === "done") return { ...s, state: "done" as const };
    if (s.id === "error") return s;
    if (order.includes(s.id)) return { ...s, state: "done" as const };
    return s;
  });
}

export function markConnectError(steps: ConnectStep[], failedAt: ConnectStepId): ConnectStep[] {
  const order = stepOrderFrom(steps);
  const idx = order.indexOf(failedAt);
  return steps.map((s) => {
    if (s.id === failedAt) return { ...s, state: "error" as const };
    if (order.includes(s.id)) {
      const sidx = order.indexOf(s.id);
      if (sidx < idx) return { ...s, state: "done" as const };
    }
    return s;
  });
}

export async function waitForVpnRunning(
  check: () => Promise<{ running: boolean; lastError: string | null }>,
  timeoutMs = 45000,
  intervalMs = 500,
): Promise<{ ok: true } | { ok: false; error: string }> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const s = await check();
    if (s.lastError?.trim()) return { ok: false, error: s.lastError };
    if (s.running) return { ok: true };
    await new Promise((r) => setTimeout(r, intervalMs));
  }
  return { ok: false, error: "tunnel start timeout" };
}
