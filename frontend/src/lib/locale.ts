export type Locale = "en" | "tr" | "de" | "es" | "pt-BR";
export type LocaleSearch = { locale?: string };

export function localeSearch(search: Record<string, unknown>): LocaleSearch {
  return typeof search.locale === "string" && search.locale.length <= 35
    && /^[a-z]{2,8}(-[a-z0-9]{1,8})*$/i.test(search.locale)
    ? { locale: search.locale } : {};
}
