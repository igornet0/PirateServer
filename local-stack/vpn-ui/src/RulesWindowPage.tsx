import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Ban,
  ChevronDown,
  Globe,
  Loader2,
  Network,
  Route,
  Shield,
  Sparkles,
  Regex,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import { useAppSettings } from "./appSettings";
import type { ru } from "./locales/ru";
import { inferPresetFromMeta, PRESET_IDS, type PresetId } from "./rules/inferPreset";
import { RULES_RELOAD_EVENT } from "./rules/openRulesWindow";
import type { DefaultRulesBundlesForm, DefaultRulesMeta, RulesTab } from "./rules/types";

function linesToArr(s: string): string[] {
  return s
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean);
}

function snapshotForm(
  form: DefaultRulesBundlesForm,
  categoriesOurText: string,
): string {
  let categoriesOur: unknown = undefined;
  const t = categoriesOurText.trim();
  if (t) {
    try {
      categoriesOur = JSON.parse(t) as unknown;
    } catch {
      categoriesOur = "__invalid__";
    }
  }
  return JSON.stringify({
    ...form,
    our: { ...form.our, categoriesOur },
  });
}

const TAB_CONFIG: Record<
  RulesTab,
  { icon: typeof Ban; labelKey: keyof typeof ru; descKey: keyof typeof ru }
> = {
  block: { icon: Ban, labelKey: "rulesTabBlock", descKey: "rulesTabBlockDesc" },
  pass: { icon: Route, labelKey: "rulesTabPass", descKey: "rulesTabPassDesc" },
  our: { icon: Shield, labelKey: "rulesTabOur", descKey: "rulesTabOurDesc" },
};

function RulesField({
  icon: Icon,
  label,
  hint,
  countLabel,
  value,
  placeholder,
  onChange,
}: {
  icon: typeof Globe;
  label: string;
  hint: string;
  countLabel: string;
  value: string;
  placeholder: string;
  onChange: (value: string) => void;
}) {
  return (
    <div className="rules-field">
      <div className="flex items-start justify-between gap-2 border-b border-stone-200/60 px-3.5 py-2.5 dark:border-white/8">
        <div className="flex min-w-0 items-center gap-2">
          <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-amber-100/80 text-amber-800 dark:bg-gold/12 dark:text-gold">
            <Icon className="h-3.5 w-3.5" />
          </span>
          <div className="min-w-0">
            <p className="text-sm font-medium text-stone-700 dark:text-slate-200">{label}</p>
            <p className="text-[11px] leading-snug text-stone-400 dark:text-slate-500">{hint}</p>
          </div>
        </div>
        <span className="shrink-0 rounded-full bg-stone-100 px-2 py-0.5 text-[10px] font-medium text-stone-500 dark:bg-white/8 dark:text-slate-400">
          {countLabel}
        </span>
      </div>
      <textarea
        className="rules-textarea"
        value={value}
        placeholder={placeholder}
        onChange={(e) => onChange(e.target.value)}
        spellCheck={false}
      />
    </div>
  );
}

function RulesSkeleton() {
  return (
    <div className="mt-5 grid gap-3 md:grid-cols-3">
      {[0, 1, 2].map((i) => (
        <div
          key={i}
          className="rules-field animate-pulse"
          style={{ animationDelay: `${i * 80}ms` }}
        >
          <div className="h-14 border-b border-stone-200/60 dark:border-white/8" />
          <div className="min-h-[148px] bg-stone-100/40 dark:bg-white/3" />
        </div>
      ))}
    </div>
  );
}

export function RulesWindowPage() {
  const { t, tr } = useAppSettings();
  const [bundlesForm, setBundlesForm] = useState<DefaultRulesBundlesForm | null>(null);
  const [savedSnapshot, setSavedSnapshot] = useState("");
  const [categoriesOurText, setCategoriesOurText] = useState("");
  const [rulesTab, setRulesTab] = useState<RulesTab>("block");
  const [preset, setPreset] = useState<PresetId>("custom");
  const [meta, setMeta] = useState<DefaultRulesMeta | null>(null);
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);

  const presetLabels: Record<PresetId, string> = useMemo(
    () => ({
      combined: tr(
        "Все три: anti-adw + ru-full + ru-block-domain",
        "All three: anti-adw + ru-full + ru-block-domain",
      ),
      "anti-adw-only": tr("Блокировка рекламы (anti-adw)", "Ad blocking (anti-adw)"),
      "ru-full-only": tr("Все домены .ru напрямую (ru-full)", "All .ru domains direct (ru-full)"),
      "ru-block-domain-only": tr(
        "Заблокированные домены через VPN (ru-block-domain)",
        "Blocked domains via VPN (ru-block-domain)",
      ),
      custom: tr("Свои правила (пустой шаблон)", "Custom rules (empty template)"),
    }),
    [tr],
  );

  const dirty = useMemo(() => {
    if (!bundlesForm) return false;
    return snapshotForm(bundlesForm, categoriesOurText) !== savedSnapshot;
  }, [bundlesForm, categoriesOurText, savedSnapshot]);

  const entriesLabel = useCallback(
    (count: number) => t("rulesEntries").replace("{count}", String(count)),
    [t],
  );

  const loadForm = useCallback(async () => {
    setLoadError(null);
    setLoading(true);
    try {
      const [f, m] = await Promise.all([
        invoke<DefaultRulesBundlesForm>("vpn_load_rules_form"),
        invoke<DefaultRulesMeta>("vpn_load_rules_meta"),
      ]);
      setBundlesForm(f);
      setMeta(m);
      setPreset(inferPresetFromMeta(m));
      const cat =
        f.our.categoriesOur != null ? JSON.stringify(f.our.categoriesOur, null, 2) : "";
      setCategoriesOurText(cat);
      setSavedSnapshot(snapshotForm(f, cat));
    } catch (e) {
      setLoadError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadForm();
  }, [loadForm]);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void listen(RULES_RELOAD_EVENT, () => {
      void loadForm();
    }).then((fn) => {
      if (cancelled) void fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [loadForm]);

  const patchBundle = useCallback(
    (
      which: RulesTab,
      patch: Partial<Pick<DefaultRulesBundlesForm["block"], "domains" | "domainPatterns" | "ips">>,
    ) => {
      setBundlesForm((prev) => {
        if (!prev) return prev;
        return { ...prev, [which]: { ...prev[which], ...patch } };
      });
    },
    [],
  );

  const onPresetChange = async (next: PresetId) => {
    setPreset(next);
    setBusy(true);
    try {
      const f = await invoke<DefaultRulesBundlesForm>("vpn_load_rules_preset", { preset: next });
      setBundlesForm(f);
      const cat =
        f.our.categoriesOur != null ? JSON.stringify(f.our.categoriesOur, null, 2) : "";
      setCategoriesOurText(cat);
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(false);
    }
  };

  const resolveBoardId = async (): Promise<string | null> => {
    try {
      const raw = await invoke<string>("vpn_list_profiles");
      const file = JSON.parse(raw) as {
        profiles?: { id: string; board_label?: string }[];
        active_id?: string | null;
      };
      const profiles = file.profiles ?? [];
      const activeId = file.active_id?.trim() || profiles[0]?.id || "";
      const profile = profiles.find((p) => p.id === activeId) ?? profiles[0];
      const label = profile?.board_label?.trim();
      return label || null;
    } catch {
      return null;
    }
  };

  const onConfirm = async () => {
    if (!bundlesForm) return;
    const categoriesText = categoriesOurText.trim();
    let categoriesOur: unknown = undefined;
    if (categoriesText) {
      try {
        categoriesOur = JSON.parse(categoriesText) as unknown;
      } catch {
        toast.error(t("rulesCategoriesInvalid"));
        return;
      }
    }
    const form: DefaultRulesBundlesForm = {
      ...bundlesForm,
      our: { ...bundlesForm.our, categoriesOur },
    };

    setBusy(true);
    try {
      await invoke("vpn_save_rules_form", { form });
      const boardId = await resolveBoardId();
      const restarted = await invoke<boolean>("vpn_restart_if_running", { boardId });
      setSavedSnapshot(snapshotForm(form, categoriesText));
      const m = await invoke<DefaultRulesMeta>("vpn_load_rules_meta");
      setMeta(m);
      setPreset(inferPresetFromMeta(m));
      if (restarted) {
        toast.success(t("rulesSavedRestarted"));
      } else {
        toast.success(t("rulesSaved"));
      }
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(false);
    }
  };

  const curBundle = bundlesForm?.[rulesTab];

  return (
    <div className="rules-shell flex min-h-screen flex-col text-stone-800 dark:text-slate-200">
      <header className="border-b border-amber-200/40 px-5 py-5 dark:border-gold/12">
        <div className="mx-auto max-w-4xl">
          <div className="flex items-start justify-between gap-3">
            <div className="flex items-start gap-3">
              <span className="flex h-11 w-11 shrink-0 items-center justify-center rounded-2xl border border-amber-200/70 bg-cream-panel shadow-panel dark:border-gold/20 dark:bg-black/40">
                <Shield className="h-5 w-5 text-accent" />
              </span>
              <div>
                <h1 className="font-display text-xl font-semibold text-stone-800 dark:text-slate-100">
                  {t("rulesWindowTitle")}
                </h1>
                <p className="mt-1 max-w-lg text-sm leading-relaxed text-stone-500 dark:text-slate-400">
                  {t("rulesWindowHint")}
                </p>
              </div>
            </div>
            {dirty ? (
              <span className="shrink-0 rounded-full border border-amber-300/60 bg-amber-50 px-2.5 py-1 text-[11px] font-medium text-amber-800 dark:border-gold/30 dark:bg-gold/10 dark:text-gold">
                {t("rulesUnsaved")}
              </span>
            ) : null}
          </div>

          {meta ? (
            <details className="mt-4 group">
              <summary className="cursor-pointer list-none text-xs font-medium text-stone-400 transition-colors hover:text-stone-600 dark:text-slate-500 dark:hover:text-slate-300 [&::-webkit-details-marker]:hidden">
                <span className="inline-flex items-center gap-1.5">
                  <ChevronDown className="h-3.5 w-3.5 transition-transform group-open:rotate-180" />
                  {t("rulesMetaToggle")}
                </span>
              </summary>
              <p className="mt-2 rounded-xl border border-stone-200/60 bg-cream-50/80 px-3 py-2 font-mono text-[10px] leading-relaxed text-stone-400 dark:border-white/8 dark:bg-black/30 dark:text-slate-500">
                block={meta.blockJson ?? "—"} · pass={meta.passJson ?? "—"} · our=
                {meta.ourJson ?? "—"} · source={meta.trafficRuleSource}
              </p>
            </details>
          ) : null}
        </div>
      </header>

      <div className="flex-1 overflow-y-auto px-5 py-5">
        <div className="mx-auto max-w-4xl space-y-5">
          {loadError ? (
            <p className="rounded-2xl border border-red-300/60 bg-red-50 px-4 py-3 text-sm text-red-800 dark:border-red-900/50 dark:bg-red-950/30 dark:text-red-200">
              {loadError}
            </p>
          ) : null}

          <section className="panel-surface">
            <div className="flex items-center gap-2 text-accent">
              <Sparkles className="h-4 w-4" />
              <h2 className="text-sm font-semibold text-stone-700 dark:text-slate-200">
                {t("rulesPreset")}
              </h2>
            </div>
            <p className="mt-1 text-xs leading-relaxed text-stone-500 dark:text-slate-500">
              {t("rulesPresetHint")}
            </p>
            <div className="relative mt-3">
              <select
                className="rules-select"
                value={preset}
                onChange={(e) => void onPresetChange(e.target.value as PresetId)}
                disabled={busy || loading}
              >
                {PRESET_IDS.map((id) => (
                  <option key={id} value={id}>
                    {presetLabels[id]}
                  </option>
                ))}
              </select>
              <ChevronDown className="pointer-events-none absolute right-3 top-1/2 h-4 w-4 -translate-y-1/2 text-stone-400 dark:text-slate-500" />
              {busy ? (
                <Loader2 className="absolute right-9 top-1/2 h-4 w-4 -translate-y-1/2 animate-spin text-accent" />
              ) : null}
            </div>
          </section>

          <section>
            <div className="flex gap-1 rounded-2xl border border-stone-200/80 bg-cream-100/60 p-1 dark:border-white/10 dark:bg-black/25">
              {(["block", "pass", "our"] as const).map((tab) => {
                const { icon: TabIcon, labelKey, descKey } = TAB_CONFIG[tab];
                const active = rulesTab === tab;
                return (
                  <button
                    key={tab}
                    type="button"
                    onClick={() => setRulesTab(tab)}
                    className={`rules-tab ${active ? "rules-tab--active" : ""}`}
                  >
                    <TabIcon className={`h-4 w-4 ${active ? "text-accent" : ""}`} />
                    <span className="text-xs font-semibold">{t(labelKey)}</span>
                    <span className="hidden text-[10px] leading-tight opacity-70 sm:block">
                      {t(descKey)}
                    </span>
                  </button>
                );
              })}
            </div>
          </section>

          {loading ? (
            <RulesSkeleton />
          ) : curBundle ? (
            <div className="grid gap-3 md:grid-cols-3">
              <RulesField
                icon={Globe}
                label={t("rulesDomains")}
                hint={t("rulesDomainsHint")}
                countLabel={entriesLabel(curBundle.domains.length)}
                value={curBundle.domains.join("\n")}
                placeholder="example.com"
                onChange={(v) => patchBundle(rulesTab, { domains: linesToArr(v) })}
              />
              <RulesField
                icon={Regex}
                label={t("rulesPatterns")}
                hint={t("rulesPatternsHint")}
                countLabel={entriesLabel(curBundle.domainPatterns.length)}
                value={curBundle.domainPatterns.join("\n")}
                placeholder="*.example.com"
                onChange={(v) => patchBundle(rulesTab, { domainPatterns: linesToArr(v) })}
              />
              <RulesField
                icon={Network}
                label={t("rulesIps")}
                hint={t("rulesIpsHint")}
                countLabel={entriesLabel(curBundle.ips.length)}
                value={curBundle.ips.join("\n")}
                placeholder="10.0.0.0/8"
                onChange={(v) => patchBundle(rulesTab, { ips: linesToArr(v) })}
              />
            </div>
          ) : null}

          {!loading && rulesTab === "our" ? (
            <div className="rules-field">
              <div className="flex items-center gap-2 border-b border-stone-200/60 px-3.5 py-2.5 dark:border-white/8">
                <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-amber-100/80 text-amber-800 dark:bg-gold/12 dark:text-gold">
                  <Sparkles className="h-3.5 w-3.5" />
                </span>
                <div>
                  <p className="text-sm font-medium text-stone-700 dark:text-slate-200">
                    {t("rulesCategoriesLabel")}
                  </p>
                  <p className="text-[11px] text-stone-400 dark:text-slate-500">
                    {tr("Расширенные категории для sing-box", "Advanced sing-box categories")}
                  </p>
                </div>
              </div>
              <textarea
                className="rules-textarea min-h-[100px]"
                value={categoriesOurText}
                onChange={(e) => setCategoriesOurText(e.target.value)}
                placeholder='{ "geosite": ["category-ads-all"] }'
                spellCheck={false}
              />
            </div>
          ) : null}

          {loading ? (
            <p className="flex items-center justify-center gap-2 text-sm text-stone-400 dark:text-slate-500">
              <Loader2 className="h-4 w-4 animate-spin" />
              {t("rulesLoading")}
            </p>
          ) : null}
        </div>
      </div>

      {dirty ? (
        <div className="sticky bottom-0 border-t border-amber-200/50 bg-cream-panel/95 px-5 py-4 backdrop-blur-md dark:border-gold/15 dark:bg-[#0c0c0c]/95">
          <div className="mx-auto max-w-4xl">
            <button
              type="button"
              onClick={() => void onConfirm()}
              disabled={busy || !bundlesForm}
              className="inline-flex w-full items-center justify-center gap-2 rounded-xl bg-emerald-700 px-4 py-3.5 text-sm font-semibold text-white shadow-lg shadow-emerald-900/20 transition hover:bg-emerald-600 disabled:opacity-50 dark:bg-emerald-800 dark:shadow-emerald-950/40 dark:hover:bg-emerald-700"
            >
              {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : <Shield className="h-4 w-4" />}
              {t("rulesConfirm")}
            </button>
            <p className="mt-2 text-center text-xs text-stone-500 dark:text-slate-500">
              {t("rulesConfirmHint")}
            </p>
          </div>
        </div>
      ) : null}
    </div>
  );
}
