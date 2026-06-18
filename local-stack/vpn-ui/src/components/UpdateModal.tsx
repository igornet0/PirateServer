import { invoke } from "@tauri-apps/api/core";
import { Download, Loader2 } from "lucide-react";
import { useCallback, useState } from "react";
import type { en } from "../locales/en";
import { isMobileSync } from "../platform";

type UpdateRelease = {
  id: number;
  version: string;
  downloadUrl: string;
  sha256: string;
  sizeBytes: number;
  artifactKind: string;
  notes?: string | null;
};

type UpdateCheck = {
  updateRequired: boolean;
  minVersion: string;
  currentVersion: string;
  release?: UpdateRelease | null;
  vpnClientUpdateUrl: string;
};

type Props = {
  check: UpdateCheck;
  t: (key: keyof typeof en) => string;
  onApplied?: () => void;
};

export function UpdateModal({ check, t, onApplied }: Props) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState<string | null>(null);

  const onUpdate = useCallback(async () => {
    if (isMobileSync()) {
      setError(t("updateMobileHint"));
      return;
    }
    if (!check.release) {
      setError(t("updateNoRelease"));
      return;
    }
    setBusy(true);
    setError(null);
    setProgress(t("updateDownloading"));
    try {
      await invoke("vpn_apply_update", {
        releaseJson: JSON.stringify({
          id: check.release.id,
          version: check.release.version,
          download_url: check.release.downloadUrl,
          sha256: check.release.sha256,
          size_bytes: check.release.sizeBytes,
          artifact_kind: check.release.artifactKind,
          notes: check.release.notes ?? null,
        }),
      });
      onApplied?.();
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      setError(msg);
      setProgress(null);
    } finally {
      setBusy(false);
    }
  }, [check.release, onApplied, t]);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm">
      <div className="panel-surface w-full max-w-md space-y-4 p-6 shadow-glow">
        <h2 className="text-lg font-bold text-ink-900 dark:text-cream-50">{t("updateRequiredTitle")}</h2>
        <p className="text-sm text-ink-700 dark:text-cream-200">
          {t("updateRequiredBody")
            .replace("{current}", check.currentVersion)
            .replace("{min}", check.minVersion)}
        </p>
        {check.release?.notes ? (
          <p className="text-xs text-ink-600 dark:text-cream-300">{check.release.notes}</p>
        ) : null}
        {progress ? <p className="text-sm text-emerald-700 dark:text-emerald-300">{progress}</p> : null}
        {error ? <p className="text-sm text-red-600 dark:text-red-400">{error}</p> : null}
        <button
          type="button"
          className="btn-accent inline-flex w-full items-center justify-center gap-2"
          disabled={busy || !check.release}
          onClick={() => void onUpdate()}
        >
          {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : <Download className="h-4 w-4" />}
          {check.release
            ? t("updateInstallNow").replace("{version}", check.release.version)
            : t("updateInstallNowGeneric")}
        </button>
      </div>
    </div>
  );
}
