import { ClipboardPaste, PenLine, QrCode, X } from "lucide-react";
import { useAppSettings } from "../appSettings";

type Props = {
  open: boolean;
  onClose: () => void;
  onClipboard: () => void;
  onQr: () => void;
  onManual: () => void;
};

function ActionButton({
  icon,
  label,
  onClick,
}: {
  icon: React.ReactNode;
  label: string;
  onClick: () => void;
}) {
  return (
    <button type="button" onClick={onClick} className="modal-action-btn">
      <span className="modal-action-icon">{icon}</span>
      {label}
    </button>
  );
}

export function AddKeyModal({ open, onClose, onClipboard, onQr, onManual }: Props) {
  const { t } = useAppSettings();
  if (!open) return null;

  return (
    <div className="modal-overlay">
      <div role="dialog" aria-modal="true" className="modal-panel">
        <div className="flex items-center justify-between gap-2">
          <h2 className="text-on-surface text-lg font-semibold">{t("addKeyTitle")}</h2>
          <button
            type="button"
            onClick={onClose}
            className="icon-btn !border-0 !bg-transparent !p-1.5 !shadow-none"
            aria-label={t("close")}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="mt-4 flex flex-col gap-2">
          <ActionButton
            icon={<ClipboardPaste className="h-4 w-4" />}
            label={t("addFromClipboard")}
            onClick={onClipboard}
          />
          <ActionButton
            icon={<QrCode className="h-4 w-4" />}
            label={t("addFromQr")}
            onClick={onQr}
          />
          <ActionButton
            icon={<PenLine className="h-4 w-4" />}
            label={t("addManually")}
            onClick={onManual}
          />
        </div>
      </div>
    </div>
  );
}
