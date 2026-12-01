import { createContext, useContext, useSyncExternalStore } from "react";

export type Locale = "en" | "tr" | "de" | "es" | "pt-BR";

export const localeNames: Record<Locale, string> = {
  en: "English", tr: "Türkçe", de: "Deutsch", es: "Español", "pt-BR": "Português (Brasil)",
};
const index: Record<Locale, number> = { en: 0, tr: 1, de: 2, es: 3, "pt-BR": 4 };
export type Translation = readonly [en: string, tr: string, de: string, es: string, ptBr: string];

function supportedLocale(tag: string): Locale | undefined {
  const base = tag.trim().split("-")[0]?.toLowerCase();
  if (base === "pt") return "pt-BR";
  if (base === "en" || base === "tr" || base === "de" || base === "es") return base;
}

function browserLocale(): Locale {
  for (const tag of navigator.languages ?? [navigator.language]) {
    const locale = supportedLocale(tag);
    if (locale) return locale;
  }
  return "en";
}

function subscribeBrowserLocale(update: () => void) {
  window.addEventListener("languagechange", update);
  return () => window.removeEventListener("languagechange", update);
}

export function useBrowserLocale(): Locale {
  return useSyncExternalStore<Locale>(subscribeBrowserLocale, browserLocale, () => "en");
}

export const LocaleContext = createContext<Locale>("en");

export function useLocale(): Locale {
  return useContext(LocaleContext);
}

export function copyFor<Key extends string>(messages: Record<Key, Translation>, locale: Locale) {
  return (key: Key, values?: Record<string, string>) => {
    const message = messages[key][index[locale]];
    return values ? message.replace(/\{([a-zA-Z]+)\}/g,
      (token, name: string) => Object.hasOwn(values, name) ? values[name] : token) : message;
  };
}

export function useCopy<Key extends string>(messages: Record<Key, Translation>) {
  return copyFor(messages, useLocale());
}

export function relativeAge(at: number, now: number, locale: Locale) {
  const relative = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  const seconds = Math.max(0, now - at);
  if (seconds < 60) return relative.format(-seconds, "second");
  if (seconds < 3600) return relative.format(-Math.floor(seconds / 60), "minute");
  if (seconds < 86400) return relative.format(-Math.floor(seconds / 3600), "hour");
  return relative.format(-Math.floor(seconds / 86400), "day");
}
