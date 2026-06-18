import { Moon, Settings, Shield, Sun, X } from "lucide-react";
import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { AutoAllowlistSettingsPanel } from "../allowlistSettings";
import { BypassGroupsSettingsPanel } from "../bypassGroupsSettings";
import type { Language, Theme } from "../appSettings";
import { useAppSettings } from "../appSettings";
import { openRulesWindow } from "../rules/openRulesWindow";

type Props = {
  open: boolean;
  onClose: () => void;
};

function OptionButton({
  active,
  onClick,
  children,
}: {
  active: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`flex flex-1 items-center justify-center gap-2 rounded-xl border px-3 py-2.5 text-sm font-medium transition-colors ${
        active
          ? "border-amber-300/70 bg-amber-50 text-amber-900 dark:border-gold/40 dark:bg-gold/15 dark:text-gold"
          : "border-stone-200/90 bg-cream-50 text-stone-600 hover:bg-cream-100 dark:border-white/10 dark:bg-black/40 dark:text-slate-300 dark:hover:bg-black/55"
      }`}
    >
      {children}
    </button>
  );
}

export function SettingsModal({ open, onClose }: Props) {
  const { language, theme, setLanguage, setTheme, t } = useAppSettings();
  const [rulesBusy, setRulesBusy] = useState(false);
  const [activeBoardId, setActiveBoardId] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    void invoke<string>("vpn_list_profiles")
      .then((raw) => {
        const file = JSON.parse(raw) as { active_id?: string };
        setActiveBoardId(file.active_id?.trim() || null);
      })
      .catch(() => setActiveBoardId(null));
  }, [open]);
  if (!open) return null;

  const onOpenRules = async () => {
    setRulesBusy(true);
    try {
      const result = await openRulesWindow(t("rulesWindowTitle"));
      if (!result.ok) toast.error(result.error);
    } finally {
      setRulesBusy(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-stone-900/40 p-4 backdrop-blur-sm dark:bg-black/50">
      <div
        role="dialog"
        aria-modal="true"
        className="w-full max-w-sm rounded-2xl border border-amber-200/60 bg-cream-panel p-5 shadow-glow-light dark:border-gold/20 dark:bg-[#0c0c0c] dark:shadow-2xl"
      >
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2 text-accent">
            <Settings className="h-5 w-5" />
            <h2 className="font-display text-lg font-semibold">{t("settingsTitle")}</h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-stone-400 hover:bg-cream-100 hover:text-stone-700 dark:hover:bg-white/10 dark:hover:text-slate-200"
            aria-label={t("close")}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="mt-5">
          <p className="text-xs font-medium uppercase tracking-wide text-stone-500 dark:text-slate-400">
            {t("settingsTheme")}
          </p>
          <div className="mt-2 flex gap-2">
            <OptionButton active={theme === "dark"} onClick={() => setTheme("dark" as Theme)}>
              <Moon className="h-4 w-4" />
              {t("themeDark")}
            </OptionButton>
            <OptionButton active={theme === "light"} onClick={() => setTheme("light" as Theme)}>
              <Sun className="h-4 w-4" />
              {t("themeLight")}
            </OptionButton>
          </div>
        </div>

        <div className="mt-5">
          <p className="text-xs font-medium uppercase tracking-wide text-stone-500 dark:text-slate-400">
            {t("settingsTrafficRules")}
          </p>
          <button
            type="button"
            onClick={() => void onOpenRules()}
            disabled={rulesBusy}
            className="modal-action-btn mt-2 disabled:opacity-50"
          >
            <span className="modal-action-icon">
              <Shield className="h-4 w-4" />
            </span>
            <span className="min-w-0 flex-1">
              <span className="block font-medium">{t("settingsOpenRules")}</span>
              <span className="mt-0.5 block text-xs font-normal text-stone-500 dark:text-slate-400">
                {t("rulesWindowHint")}
              </span>
            </span>
          </button>
        </div>

        <div className="mt-5">
          <p className="text-xs font-medium uppercase tracking-wide text-stone-500 dark:text-slate-400">
            {t("settingsLanguage")}
          </p>
          <div className="mt-2 flex gap-2">
            <OptionButton active={language === "ru"} onClick={() => setLanguage("ru" as Language)}>
              {t("langRu")}
            </OptionButton>
            <OptionButton active={language === "en"} onClick={() => setLanguage("en" as Language)}>
              {t("langEn")}
            </OptionButton>
          </div>
        </div>

        <AutoAllowlistSettingsPanel t={t} />

        <BypassGroupsSettingsPanel t={t} language={language} boardId={activeBoardId} />
      </div>
    </div>
  );
}
