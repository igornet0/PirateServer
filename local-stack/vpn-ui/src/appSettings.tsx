import { invoke } from "@tauri-apps/api/core";
import React, {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
} from "react";
import { en } from "./locales/en";
import { ru } from "./locales/ru";

export type Language = "ru" | "en";
export type Theme = "dark" | "light";
type Dict = typeof ru;

const STORAGE_KEY = "pirate-vpn-ui-settings";

type StoredSettings = {
  language?: Language;
  theme?: Theme;
};

type AppSettingsContextValue = {
  language: Language;
  theme: Theme;
  setLanguage: (lang: Language) => void;
  setTheme: (theme: Theme) => void;
  t: (key: keyof Dict) => string;
  tr: (ruText: string, enText: string) => string;
};

const AppSettingsContext = createContext<AppSettingsContextValue | null>(null);

function loadStored(): StoredSettings {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    return JSON.parse(raw) as StoredSettings;
  } catch {
    return {};
  }
}

function saveStored(language: Language, theme: Theme) {
  localStorage.setItem(STORAGE_KEY, JSON.stringify({ language, theme }));
}

function applyThemeClass(theme: Theme) {
  const root = document.documentElement;
  root.classList.remove("dark", "light");
  root.classList.add(theme);
}

export function AppSettingsProvider({ children }: { children: React.ReactNode }) {
  const stored = loadStored();
  const [language, setLanguageState] = useState<Language>(
    stored.language ?? (navigator.language.startsWith("ru") ? "ru" : "en"),
  );
  const [theme, setThemeState] = useState<Theme>(stored.theme ?? "dark");

  useEffect(() => {
    applyThemeClass(theme);
    saveStored(language, theme);
  }, [language, theme]);

  useEffect(() => {
    void invoke("vpn_tray_set_locale", { locale: language }).catch(() => {});
  }, [language]);

  const setLanguage = useCallback((lang: Language) => setLanguageState(lang), []);
  const setTheme = useCallback((t: Theme) => setThemeState(t), []);

  const dict = language === "ru" ? ru : en;
  const t = useCallback((key: keyof Dict) => dict[key], [dict]);
  const tr = useCallback(
    (ruText: string, enText: string) => (language === "ru" ? ruText : enText),
    [language],
  );

  const value = useMemo(
    () => ({ language, theme, setLanguage, setTheme, t, tr }),
    [language, theme, setLanguage, setTheme, t, tr],
  );

  return (
    <AppSettingsContext.Provider value={value}>{children}</AppSettingsContext.Provider>
  );
}

export function useAppSettings() {
  const ctx = useContext(AppSettingsContext);
  if (!ctx) throw new Error("useAppSettings outside provider");
  return ctx;
}

/** @deprecated use useAppSettings */
export const useI18n = useAppSettings;
