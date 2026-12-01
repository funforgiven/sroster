import type { Locale } from "./locale";

export function formatStatistics(locale?: Locale, maximumFractionDigits = 2) {
  const number = new Intl.NumberFormat(locale, { maximumFractionDigits });
  const percent = new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 2 });
  return {
    number: (value: unknown) => typeof value === "number" && Number.isFinite(value) ? number.format(value) : "—",
    percent: (value: unknown) => typeof value === "number" && Number.isFinite(value) ? percent.format(value / 100) : "—",
  };
}

export function formatPing(value: unknown, locale?: Locale) {
  if (typeof value !== "number" || !Number.isFinite(value)) return "—";
  return new Intl.NumberFormat(locale, {
    style: "unit",
    unit: "millisecond",
    unitDisplay: "short",
    maximumFractionDigits: 1,
  }).format(value);
}

export function formatStatisticsHour(at: number, locale: Locale, timeZone: string): string {
  return new Date(at * 1000).toLocaleTimeString(locale, {
    hour: "2-digit", minute: "2-digit", timeZone, timeZoneName: "shortOffset",
  });
}
