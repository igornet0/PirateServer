import type { ReactNode } from "react";

export function ProgressBar({
  ratio,
  className = "",
  mini = false,
  indeterminate = false,
}: {
  /** 0..1 */
  ratio: number;
  className?: string;
  mini?: boolean;
  indeterminate?: boolean;
}) {
  const w = Math.min(100, Math.max(0, ratio * 100));
  if (indeterminate) {
    const track = mini ? "h-1.5 bg-black/40" : "h-2.5 bg-black/25 dark:bg-white/10";
    return (
      <div className={`host-svc-progress-track w-full overflow-hidden rounded-full ${track} ${className}`}>
        <div className="host-svc-progress-bar h-full rounded-full bg-gradient-to-r from-red-800 via-orange-600 to-red-700" />
      </div>
    );
  }
  if (mini) {
    return (
      <div className={`h-1.5 w-full overflow-hidden rounded-full bg-black/40 ${className}`}>
        <div
          className="h-full rounded-full bg-gradient-to-r from-red-700 to-orange-600 transition-[width] duration-300 ease-out"
          style={{ width: `${w}%` }}
        />
      </div>
    );
  }
  return (
    <div
      className={`h-2.5 w-full overflow-hidden rounded-full bg-black/25 dark:bg-white/10 ${className}`}
    >
      <div
        className="h-full rounded-full bg-gradient-to-r from-red-800 via-orange-600 to-red-700 shadow-flame transition-[width] duration-500 ease-out"
        style={{ width: `${w}%` }}
      />
    </div>
  );
}

export function PhaseChips({
  phases,
  currentIndex,
  labelFor,
}: {
  phases: readonly string[];
  currentIndex: number;
  labelFor: (key: string) => string;
}) {
  return (
    <ol className="flex flex-wrap gap-1.5" aria-label="Stages">
      {phases.map((k, i) => {
        const done = currentIndex > i;
        const current = currentIndex === i;
        return (
          <li
            key={k}
            className={`rounded-md border px-2 py-0.5 text-[10px] font-medium ${
              current
                ? "border-red-600/55 bg-red-950/40 text-red-100"
                : done
                  ? "border-emerald-800/40 bg-emerald-950/25 text-emerald-200/90"
                  : "border-border-subtle bg-black/20 text-slate-500"
            }`}
          >
            {done && !current ? "✓ " : null}
            {labelFor(k)}
          </li>
        );
      })}
    </ol>
  );
}

export function OperationProgressBlock({
  title,
  percent,
  detail,
  phases,
  phaseKey,
  phaseLabel,
  footer,
  mini = true,
  indeterminate = false,
}: {
  title: string;
  percent: number;
  detail?: string | null;
  phases?: readonly string[];
  phaseKey?: string | null;
  phaseLabel?: (key: string) => string;
  footer?: ReactNode;
  mini?: boolean;
  indeterminate?: boolean;
}) {
  const phaseIndex =
    phases && phaseKey ? phases.indexOf(phaseKey as (typeof phases)[number]) : -1;

  return (
    <div className="space-y-2">
      <div className="flex justify-between text-[11px] text-slate-500">
        <span className="text-slate-300">{title}</span>
        {indeterminate ? null : <span>{Math.round(percent)}%</span>}
      </div>
      {detail ? (
        <p className="text-[10px] leading-snug text-slate-500" title={detail}>
          {detail}
        </p>
      ) : null}
      <ProgressBar ratio={percent / 100} mini={mini} indeterminate={indeterminate} />
      {phases && phaseLabel ? (
        <PhaseChips phases={phases} currentIndex={phaseIndex} labelFor={phaseLabel} />
      ) : null}
      {footer}
    </div>
  );
}

export function OperationProgressOverlay({
  open,
  title,
  percent,
  detail,
  onCancel,
  cancelLabel,
  children,
  indeterminate = false,
}: {
  open: boolean;
  title: string;
  percent: number;
  detail?: string | null;
  onCancel?: () => void;
  cancelLabel?: string;
  children?: ReactNode;
  indeterminate?: boolean;
}) {
  if (!open) return null;
  return (
    <div
      className="fixed inset-0 z-[80] flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm"
      role="dialog"
      aria-modal="true"
      aria-busy="true"
    >
      <div className="w-full max-w-md rounded-xl border border-border-subtle bg-panel-raised p-4 shadow-xl">
        <OperationProgressBlock
          title={title}
          percent={percent}
          detail={detail}
          mini={false}
          indeterminate={indeterminate}
        />
        {children}
        {onCancel && cancelLabel ? (
          <button
            type="button"
            onClick={onCancel}
            className="mt-3 w-full rounded-lg border border-border-subtle px-3 py-2 text-xs text-slate-300 hover:bg-black/30"
          >
            {cancelLabel}
          </button>
        ) : null}
      </div>
    </div>
  );
}
