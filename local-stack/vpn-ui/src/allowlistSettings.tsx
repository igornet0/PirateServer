import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "sonner";
import type { ru } from "./locales/ru";

type AutoAllowlistConfig = {
  enabled: boolean;
  probe_interval_sec: number;
  probe_timeout_ms: number;
  rtt_margin_ratio: number;
  min_observations: number;
  allowed_ports: number[];
  cache_ttl_sec: number;
  suggest_cooldown_sec: number;
};

export function AutoAllowlistSettingsPanel({
  t,
}: {
  t: (key: keyof typeof ru) => string;
}) {
  const [config, setConfig] = useState<AutoAllowlistConfig | null>(null);
  const [loading, setLoading] = useState(true);

  const reload = useCallback(async () => {
    try {
      const cfg = await invoke<AutoAllowlistConfig>("allowlist_get_config");
      setConfig(cfg);
    } catch {
      setConfig(null);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  const onToggle = async (enabled: boolean) => {
    if (!config) return;
    try {
      const next = { ...config, enabled };
      await invoke("allowlist_set_config", { config: next });
      setConfig(next);
      toast.success(enabled ? t("allowlistEnabled") : t("allowlistDisabled"));
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      toast.error(msg);
    }
  };

  return (
    <div className="mt-5 border-t border-stone-200/80 pt-5 dark:border-white/10">
      <p className="text-xs font-medium uppercase tracking-wide text-stone-500 dark:text-slate-400">
        {t("allowlistSettingsTitle")}
      </p>
      <p className="mt-1 text-xs text-stone-500 dark:text-slate-400">
        {t("allowlistSettingsHint")}
      </p>
      <label className="mt-3 flex cursor-pointer items-center gap-2 text-sm text-stone-700 dark:text-slate-200">
        <input
          type="checkbox"
          disabled={loading || !config}
          checked={config?.enabled ?? false}
          onChange={(e) => void onToggle(e.target.checked)}
          className="rounded border-stone-300"
        />
        {t("allowlistSettingsEnable")}
      </label>
    </div>
  );
}
