export type NativeSearchLocale = "tr" | null;

export function nativeNameMatcher(search: string, searchLocale?: NativeSearchLocale) {
  const lower = searchLocale === "tr" ? (value: string) => value.toLocaleLowerCase("tr") : (value: string) => value.toLowerCase();
  const term = lower(search.trim());
  return (name: string) => lower(name).includes(term);
}
