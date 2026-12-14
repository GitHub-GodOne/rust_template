// Lightweight i18n: Chinese source text is the message key and English
// translations live in `en.json`. Missing translations fall back to the
// Chinese text. Switching language reloads the page so that every string,
// including ones computed at module load, is rebuilt in the new language.
import en from "./en.json";

export type Locale = "zh-CN" | "en-US";

export const LOCALES: { value: Locale; label: string; short: string }[] = [
  { value: "zh-CN", label: "简体中文", short: "中" },
  { value: "en-US", label: "English", short: "EN" },
];

const preferencePrefix = "gpt-images-admin-locale:";
const guestKey = preferencePrefix + "guest";
const english: Record<string, string> = en;

function asLocale(value: unknown): Locale | undefined {
  return value === "en-US" || value === "zh-CN" ? value : undefined;
}

export function browserLocale(): Locale {
  if (typeof navigator === "undefined") return "zh-CN";
  for (const language of [...(navigator.languages ?? []), navigator.language]) {
    if (/^zh(?:-|$)/i.test(language)) return "zh-CN";
    if (/^en(?:-|$)/i.test(language)) return "en-US";
  }
  return "en-US";
}

// A guest's deliberate choice belongs only to this login tab. It is consumed
// once by a successful login, never inferred from the browser default.
export function guestChoice(): Locale | undefined {
  return asLocale(sessionStorage.getItem(guestKey));
}

export function clearGuestChoice() {
  sessionStorage.removeItem(guestKey);
}

function detectLocale(): Locale {
  if (typeof window === "undefined") return "zh-CN";
  try {
    if (
      !["/login", "/setup"].includes(window.location.pathname) &&
      localStorage.getItem("gpt-images-admin-token")
    ) {
      const user = JSON.parse(
        localStorage.getItem("gpt-images-admin-user") ?? "null",
      );
      if (typeof user?.pid === "string")
        return (
          asLocale(localStorage.getItem(preferencePrefix + user.pid)) ??
          browserLocale()
        );
    }
    return guestChoice() ?? browserLocale();
  } catch {
    return browserLocale();
  }
}

export const locale: Locale = detectLocale();
export const isEnglish = locale === "en-US";

if (typeof document !== "undefined") {
  document.documentElement.lang = locale;
}

/**
 * Translates Chinese source text. Positional placeholders `{0}`, `{1}` are
 * filled from `args`, e.g. `t("剩余 {0} 天", days)`.
 */
export function t(text: string, ...args: unknown[]): string {
  const template = isEnglish ? (english[text] ?? text) : text;
  if (args.length === 0) {
    return template;
  }
  return template.replace(/\{(\d+)\}/g, (match, index: string) => {
    const value = args[Number(index)];
    return value === undefined || value === null ? "" : String(value);
  });
}

/** Translates text that comes from the server (menu titles, permission names). */
export function tData(text?: string | null): string {
  if (!text) {
    return "";
  }
  return isEnglish ? (english[text] ?? text) : text;
}

export function applyAccountLocale(pid: string, saved?: Locale | null) {
  const preference = asLocale(saved);
  if (preference) localStorage.setItem(preferencePrefix + pid, preference);
  else localStorage.removeItem(preferencePrefix + pid);
  if ((preference ?? browserLocale()) !== locale) window.location.reload();
}

export function chooseGuestLocale(next: Locale) {
  sessionStorage.setItem(guestKey, next);
  if (next !== locale) window.location.reload();
}
