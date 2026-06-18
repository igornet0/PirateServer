import { Loader2, X } from "lucide-react";
import { useAppSettings } from "../appSettings";

type Props = {
  open: boolean;
  busy: boolean;
  value: string;
  onChange: (value: string) => void;
  onClose: () => void;
  onApply: () => void;
};

export function ManualImportModal({ open, busy, value, onChange, onClose, onApply }: Props) {
  const { t } = useAppSettings();
  if (!open) return null;

  return (
    <div className="modal-overlay">
      <div role="dialog" aria-modal="true" className="modal-panel">
        <div className="flex items-center justify-between gap-2">
          <h2 className="text-on-surface text-lg font-semibold">{t("addManually")}</h2>
          <button
            type="button"
            onClick={onClose}
            className="icon-btn !border-0 !bg-transparent !p-1.5 !shadow-none"
            aria-label={t("close")}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <textarea
          value={value}
          onChange={(e) => onChange(e.target.value)}
          rows={6}
          placeholder={t("importPlaceholder")}
          className="input-surface mt-4 w-full px-3 py-2 font-mono text-[11px]"
        />

        <button
          type="button"
          onClick={onApply}
          disabled={busy || !value.trim()}
          className="btn-gold mt-4"
        >
          {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : null}
          {t("applyBundle")}
        </button>
      </div>
    </div>
  );
}
