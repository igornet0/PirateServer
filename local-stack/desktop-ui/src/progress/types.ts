/** Payload from Tauri progress events (Rust serde, camelCase). */
export type OperationProgressPayload = {
  phase: string;
  label?: string;
  fileName?: string;
  uploadSent?: number;
  uploadTotal?: number;
  sent?: number;
  total?: number;
  fileIndex?: number;
  fileCount?: number;
  detail?: string;
};

export function deployUiPercent(ev: OperationProgressPayload): number {
  const p = ev.phase;
  if (p === "prepare") return 8;
  if (p === "archive") return 24;
  if (p === "upload") {
    const s = ev.uploadSent ?? ev.sent ?? 0;
    const t = ev.uploadTotal ?? ev.total ?? 0;
    if (t > 0) return 30 + Math.min(62, Math.round((62 * s) / t));
    return 34;
  }
  if (p === "apply") return 96;
  return 4;
}

export function storageDownloadUiPercent(ev: OperationProgressPayload): number {
  const p = ev.phase;
  if (p === "complete") return 100;
  if (p === "download") {
    const s = ev.sent ?? 0;
    const t = ev.total ?? 0;
    if (t > 0) return Math.min(99, Math.round((99 * s) / t));
    return 20;
  }
  return 4;
}

export function storageUploadUiPercent(ev: OperationProgressPayload): number {
  const fileIdx = ev.fileIndex ?? 0;
  const fileCount = Math.max(1, ev.fileCount ?? 1);
  const fileBase = (fileIdx / fileCount) * 100;
  const fileSpan = 100 / fileCount;
  const p = ev.phase;
  if (p === "hash") return fileBase + fileSpan * 0.05;
  if (p === "upload") {
    const s = ev.sent ?? 0;
    const t = ev.total ?? 0;
    if (t > 0) return fileBase + fileSpan * (0.1 + 0.85 * (s / t));
    return fileBase + fileSpan * 0.15;
  }
  if (p === "complete") return fileBase + fileSpan;
  return fileBase;
}

export const PIPELINE_PHASE_ORDER = [
  "init",
  "scan",
  "build",
  "test",
  "test_local",
  "deploy",
] as const;

const PIPELINE_PHASE_WEIGHT: Record<string, number> = {
  init: 5,
  scan: 12,
  build: 35,
  test: 55,
  test_local: 70,
  deploy: 75,
};

export function paasUiPercent(ev: OperationProgressPayload, deployPercent?: number): number {
  const p = ev.phase;
  if (p === "deploy" && deployPercent != null) {
    return 75 + Math.min(25, Math.round(deployPercent * 0.25));
  }
  if (p in PIPELINE_PHASE_WEIGHT) return PIPELINE_PHASE_WEIGHT[p];
  if (p === "running") return 50;
  if (p === "done") return 100;
  if (p === "prepare") return 8;
  return 4;
}
