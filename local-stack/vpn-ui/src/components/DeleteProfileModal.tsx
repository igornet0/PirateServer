import { Loader2, Trash2, X } from "lucide-react";
import { useAppSettings } from "../appSettings";

type Props = {
  open: boolean;
  profileName: string;
  busy: boolean;
  onClose: () => void;
  onConfirm: () => void;
};

export function DeleteProfileModal({
  open,
  profileName,
  busy,
  onClose,
  onConfirm,
}: Props) {
  const { t } = useAppSettings();
  if (!open) return null;

  return (
    <div className="modal-overlay">
      <div role="dialog" aria-modal="true" className="modal-panel">
        <div className="flex items-center justify-between gap-2">
          <h2 className="text-on-surface text-lg font-semibold">{t("deleteProfile")}</h2>
          <button
            type="button"
            onClick={onClose}
            disabled={busy}
            className="icon-btn !border-0 !bg-transparent !p-1.5 !shadow-none"
            aria-label={t("close")}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <p className="text-muted mt-4 text-sm">
          {t("deleteProfileConfirm").replace("{name}", profileName)}
        </p>

        <div className="mt-5 flex gap-2">
          <button
            type="button"
            onClick={onClose}
            disabled={busy}
            className="modal-action-btn flex-1 justify-center"
          >
            {t("cancel")}
          </button>
          <button
            type="button"
            onClick={onConfirm}
            disabled={busy}
            className="flex flex-1 items-center justify-center gap-2 rounded-xl border border-rose-500/40 bg-rose-950/40 px-4 py-3 text-sm font-semibold text-rose-200 transition-opacity hover:opacity-90 disabled:opacity-50 dark:bg-rose-950/60"
          >
            {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : <Trash2 className="h-4 w-4" />}
            {t("deleteProfile")}
          </button>
        </div>
      </div>
    </div>
  );
}
