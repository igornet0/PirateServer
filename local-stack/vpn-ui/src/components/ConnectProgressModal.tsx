import { CheckCircle2, Loader2, XCircle } from "lucide-react";
import { useAppSettings } from "../appSettings";
import type { SetupLogLine } from "../hooks/useSetupLog";

export type ConnectStepId =
  | "setup"
  | "auth"
  | "singbox"
  | "tun"
  | "permission"
  | "grpc"
  | "done"
  | "error";

export type ConnectStep = {
  id: ConnectStepId;
  label: string;
  state: "pending" | "active" | "done" | "error";
};

type Props = {
  open: boolean;
  steps: ConnectStep[];
  errorMessage?: string | null;
  setupLogLines?: SetupLogLine[];
  onClose: () => void;
};

function StepIcon({ state }: { state: ConnectStep["state"] }) {
  if (state === "active") {
    return <Loader2 className="h-4 w-4 shrink-0 animate-spin text-emerald-600 dark:text-emerald-400" />;
  }
  if (state === "done") {
    return <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-600 dark:text-emerald-400" />;
  }
  if (state === "error") {
    return <XCircle className="h-4 w-4 shrink-0 text-rose-500 dark:text-rose-400" />;
  }
  return <span className="h-4 w-4 shrink-0 rounded-full border border-stone-300 dark:border-slate-600" />;
}

function logLineClass(level: string): string {
  if (level === "warn") return "text-amber-600 dark:text-amber-300";
  if (level === "error") return "text-rose-600 dark:text-rose-300";
  return "text-stone-600 dark:text-slate-400";
}

export function ConnectProgressModal({
  open,
  steps,
  errorMessage,
  setupLogLines = [],
  onClose,
}: Props) {
  const { t } = useAppSettings();
  if (!open) return null;

  const finished = steps.some((s) => s.id === "done" && s.state === "done");
  const failed = steps.some((s) => s.state === "error");
  const showSetupLog = setupLogLines.length > 0 || steps.some((s) => s.id === "setup");

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-stone-900/45 p-4 backdrop-blur-sm dark:bg-black/60">
      <div
        role="dialog"
        aria-modal="true"
        className="w-full max-w-sm rounded-2xl border border-amber-200/60 bg-cream-panel p-5 shadow-glow-light dark:border-gold/20 dark:bg-[#0c0c0c] dark:shadow-2xl"
      >
        <h2 className="font-display text-lg font-semibold text-accent">
          {failed ? t("connectFailedTitle") : finished ? t("connectSuccessTitle") : t("connectProgressTitle")}
        </h2>
        <p className="mt-1 text-xs text-stone-500 dark:text-slate-400">
          {failed ? t("connectFailedHint") : finished ? t("connectSuccessHint") : t("connectProgressHint")}
        </p>

        <ul className="mt-4 space-y-3">
          {steps
            .filter((s) => s.id !== "done" && s.id !== "error")
            .map((step) => (
              <li key={step.id} className="flex items-center gap-3 text-sm">
                <StepIcon state={step.state} />
                <span
                  className={
                    step.state === "active"
                      ? "text-stone-900 dark:text-slate-100"
                      : step.state === "done"
                        ? "text-stone-600 dark:text-slate-300"
                        : "text-stone-400 dark:text-slate-500"
                  }
                >
                  {step.label}
                </span>
              </li>
            ))}
        </ul>

        {showSetupLog ? (
          <div className="mt-4">
            <p className="text-xs font-medium text-stone-600 dark:text-slate-400">{t("setupLogTitle")}</p>
            <pre className="input-surface mt-1 max-h-40 overflow-y-auto p-2 font-mono text-[10px] leading-relaxed">
              {setupLogLines.length === 0 ? (
                <span className="text-stone-400">{t("setupCheckingSingbox")}</span>
              ) : (
                setupLogLines.map((entry, i) => (
                  <div key={i} className={logLineClass(entry.level)}>
                    {entry.line}
                  </div>
                ))
              )}
            </pre>
          </div>
        ) : null}

        {errorMessage ? (
          <p className="mt-4 rounded-lg bg-rose-50 px-3 py-2 text-xs text-rose-700 ring-1 ring-rose-200/80 dark:bg-rose-950/30 dark:text-rose-300 dark:ring-0">
            {errorMessage}
          </p>
        ) : null}

        {(finished || failed) ? (
          <button
            type="button"
            onClick={onClose}
            className="btn-accent mt-5 w-full rounded-xl border px-4 py-2.5 text-sm font-semibold"
          >
            {t("close")}
          </button>
        ) : null}
      </div>
    </div>
  );
}
