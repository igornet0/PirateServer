import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "sonner";
import type { Language } from "./appSettings";
import type { ru } from "./locales/ru";

type BypassGroupOption = {
  id: string;
  labelEn: string;
  labelRu: string;
};

type BypassGroupsConfig = {
  enabled_groups: string[];
  custom_rules: unknown[];
};

export function BypassGroupsSettingsPanel({
  t,
  language,
  boardId,
}: {
  t: (key: keyof typeof ru) => string;
  language: Language;
  boardId: string | null;
}) {
  const [options, setOptions] = useState<BypassGroupOption[]>([]);
  const [enabled, setEnabled] = useState<string[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);

  const reload = useCallback(async () => {
    try {
      const [opts, cfg] = await Promise.all([
        invoke<BypassGroupOption[]>("bypass_groups_list_options"),
        invoke<BypassGroupsConfig>("bypass_groups_get_config"),
      ]);
      setOptions(opts);
      setEnabled(cfg.enabled_groups ?? []);
    } catch {
      setOptions([]);
      setEnabled([]);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  const persist = async (nextEnabled: string[]) => {
    setBusy(true);
    try {
      const restarted = await invoke<boolean>("bypass_groups_set_config", {
        config: { enabled_groups: nextEnabled, custom_rules: [] },
        boardId,
      });
      setEnabled(nextEnabled);
      toast.success(
        restarted ? t("bypassGroupsSavedRestarted") : t("bypassGroupsSaved"),
      );
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      toast.error(msg);
    } finally {
      setBusy(false);
    }
  };

  const onToggle = (id: string, checked: boolean) => {
    const next = checked
      ? [...enabled.filter((g) => g !== id), id]
      : enabled.filter((g) => g !== id);
    void persist(next);
  };

  const labelFor = (opt: BypassGroupOption) =>
    language === "ru" ? opt.labelRu : opt.labelEn;

  return (
    <div className="mt-5 border-t border-stone-200/80 pt-5 dark:border-white/10">
      <p className="text-xs font-medium uppercase tracking-wide text-stone-500 dark:text-slate-400">
        {t("bypassGroupsTitle")}
      </p>
      <p className="mt-1 text-xs text-stone-500 dark:text-slate-400">
        {t("bypassGroupsHint")}
      </p>
      <div className="mt-3 space-y-2">
        {loading ? (
          <p className="text-xs text-stone-400">{t("rulesLoading")}</p>
        ) : (
          options.map((opt) => (
            <label
              key={opt.id}
              className="flex cursor-pointer items-center gap-2 text-sm text-stone-700 dark:text-slate-200"
            >
              <input
                type="checkbox"
                disabled={busy}
                checked={enabled.includes(opt.id)}
                onChange={(e) => onToggle(opt.id, e.target.checked)}
                className="rounded border-stone-300"
              />
              {labelFor(opt)}
            </label>
          ))
        )}
      </div>
    </div>
  );
}
