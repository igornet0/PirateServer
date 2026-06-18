import { t } from "../i18n/index.js";

/** User-facing message for fetch failures (CORS, TLS, offline). */
export function formatNetworkError(e: unknown): string {
  if (e instanceof TypeError) {
    const msg = e.message.toLowerCase();
    if (
      msg.includes("failed to fetch") ||
      msg.includes("load failed") ||
      msg.includes("networkerror") ||
      msg.includes("access control")
    ) {
      return t("api.networkError");
    }
  }
  if (e instanceof Error && e.message) {
    const msg = e.message.toLowerCase();
    if (msg.includes("access control") || msg.includes("cors")) {
      return t("api.networkError");
    }
    return e.message;
  }
  return String(e);
}
