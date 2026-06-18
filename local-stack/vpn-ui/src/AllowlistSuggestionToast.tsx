import { invoke } from "@tauri-apps/api/core";
import { X } from "lucide-react";
import type { ru } from "./locales/ru";

export type AllowlistSuggestion = {
  id: string;
  domain: string;
  pattern: string;
  tunnelRttMs: number;
  directRttMs: number;
};

type Props = {
  suggestion: AllowlistSuggestion;
  boardId: string | null;
  onDismiss: () => void;
  onAccepted: () => void;
  t: (key: keyof typeof ru, vars?: Record<string, string>) => string;
  busy: boolean;
};

export function AllowlistSuggestionToast({
  suggestion,
  boardId,
  onDismiss,
  onAccepted,
  t,
  busy,
}: Props) {
  const onAccept = async () => {
    try {
      await invoke<boolean>("allowlist_accept", {
        id: suggestion.id,
        boardId,
      });
      onAccepted();
    } catch (e) {
      console.error(e);
    }
  };

  return (
    <div className="fixed bottom-4 left-4 right-4 z-50 mx-auto max-w-md rounded-2xl border border-amber-300/60 bg-cream-panel p-4 shadow-lg dark:border-gold/30 dark:bg-[#141414]">
      <div className="flex items-start justify-between gap-2">
        <div>
          <p className="text-sm font-semibold text-stone-800 dark:text-slate-100">
            {t("allowlistSuggestTitle", { domain: suggestion.domain })}
          </p>
          <p className="mt-1 text-xs text-stone-600 dark:text-slate-400">
            {t("allowlistSuggestBody", {
              pattern: suggestion.pattern,
              direct: suggestion.directRttMs.toFixed(0),
              tunnel: suggestion.tunnelRttMs.toFixed(0),
            })}
          </p>
        </div>
        <button
          type="button"
          onClick={onDismiss}
          className="rounded-lg p-1 text-stone-400 hover:bg-stone-100 dark:hover:bg-white/10"
          aria-label={t("close")}
        >
          <X className="h-4 w-4" />
        </button>
      </div>
      <div className="mt-3 flex gap-2">
        <button
          type="button"
          disabled={busy}
          onClick={() => void onAccept()}
          className="flex-1 rounded-xl bg-amber-600 px-3 py-2 text-sm font-semibold text-white hover:bg-amber-700 disabled:opacity-50 dark:bg-gold dark:text-black"
        >
          {t("allowlistAccept")}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={onDismiss}
          className="flex-1 rounded-xl border border-stone-200 px-3 py-2 text-sm font-medium text-stone-700 dark:border-white/10 dark:text-slate-300"
        >
          {t("allowlistDismiss")}
        </button>
      </div>
    </div>
  );
}

export async function fetchPendingSuggestions(): Promise<AllowlistSuggestion[]> {
  try {
    const raw = await invoke<string>("allowlist_list_suggestions");
    const parsed = JSON.parse(raw) as Array<Record<string, unknown>>;
    return parsed.map((row) => ({
      id: String(row.id ?? ""),
      domain: String(row.domain ?? ""),
      pattern: String(row.pattern ?? ""),
      tunnelRttMs: Number(row.tunnelRttMs ?? row.tunnel_rtt_ms ?? 0),
      directRttMs: Number(row.directRttMs ?? row.direct_rtt_ms ?? 0),
    }));
  } catch {
    return [];
  }
}
