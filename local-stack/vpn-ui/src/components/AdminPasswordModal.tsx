import { KeyRound, Loader2 } from "lucide-react";
import { useState } from "react";
import { useAppSettings } from "../appSettings";

type Props = {
  open: boolean;
  onConfirm: (password: string) => Promise<void>;
  onClose: () => void;
};

export function AdminPasswordModal({ open, onConfirm, onClose }: Props) {
  const { t } = useAppSettings();
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  if (!open) return null;

  const onSubmit = async () => {
    if (!password.trim()) {
      setError(t("adminPasswordRequired"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await onConfirm(password);
      setPassword("");
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      setError(
        msg.toLowerCase().includes("incorrect") || msg.toLowerCase().includes("password")
          ? t("adminPasswordWrong")
          : msg,
      );
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="fixed inset-0 z-[60] flex items-center justify-center bg-stone-900/50 p-4 backdrop-blur-sm dark:bg-black/60">
      <div
        role="dialog"
        aria-modal="true"
        className="w-full max-w-sm rounded-2xl border border-amber-200/60 bg-cream-panel p-5 shadow-glow-light dark:border-gold/20 dark:bg-[#0c0c0c] dark:shadow-2xl"
      >
        <div className="flex items-center gap-2 text-accent">
          <KeyRound className="h-5 w-5" />
          <h2 className="font-display text-lg font-semibold">{t("adminPasswordTitle")}</h2>
        </div>
        <p className="mt-2 text-sm text-stone-600 dark:text-slate-400">{t("adminPasswordHint")}</p>
        <input
          type="password"
          autoComplete="current-password"
          className="mt-4 w-full rounded-xl border border-stone-200/90 bg-cream-50 px-3 py-2.5 text-sm focus:border-amber-300 focus:outline-none dark:border-white/10 dark:bg-black/40 dark:text-slate-100"
          placeholder={t("adminPasswordPlaceholder")}
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void onSubmit();
          }}
        />
        {error ? (
          <p className="mt-2 text-xs text-rose-600 dark:text-rose-400">{error}</p>
        ) : null}
        <div className="mt-4 flex gap-2">
          <button
            type="button"
            onClick={onClose}
            disabled={busy}
            className="flex-1 rounded-xl border border-stone-200/90 px-3 py-2.5 text-sm font-medium text-stone-600 hover:bg-cream-100 dark:border-white/10 dark:text-slate-300 dark:hover:bg-black/55"
          >
            {t("close")}
          </button>
          <button
            type="button"
            onClick={() => void onSubmit()}
            disabled={busy}
            className="inline-flex flex-1 items-center justify-center gap-2 rounded-xl bg-emerald-700 px-3 py-2.5 text-sm font-semibold text-white hover:bg-emerald-600 disabled:opacity-50 dark:bg-emerald-800"
          >
            {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : null}
            {t("adminPasswordConfirm")}
          </button>
        </div>
      </div>
    </div>
  );
}
