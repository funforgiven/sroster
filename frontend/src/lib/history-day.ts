import type { Locale } from "./locale";

export function localDay(date: Date): string {
  return [
    String(date.getFullYear()).padStart(4, "0"),
    String(date.getMonth() + 1).padStart(2, "0"),
    String(date.getDate()).padStart(2, "0"),
  ].join("-");
}

export function historyDayParam(value: unknown): string | undefined {
  if (typeof value !== "string" || !/^\d{4}-\d{2}-\d{2}$/.test(value) || value.startsWith("0000")) return;
  const day = new Date(`${value}T00:00:00Z`);
  if (Number.isFinite(day.getTime()) && day.toISOString().slice(0, 10) === value) return value;
}

export function offsetHistoryDay(day: string, offset: number): string {
  const date = new Date(`${day}T00:00:00Z`);
  date.setUTCDate(date.getUTCDate() + offset);
  return date.toISOString().slice(0, 10);
}

export function observesDailySummary(day: string, today: string): boolean {
  return day === today || day === offsetHistoryDay(today, -1);
}

export function formatHistoryDay(day: string, locale: Locale): string {
  if (!historyDayParam(day)) return day;
  return new Date(`${day}T00:00:00Z`).toLocaleDateString(locale, { dateStyle: "medium", timeZone: "UTC" });
}

export function historySampleTime(timeZone: string, locale: Locale): (at: number) => string {
  const format = new Intl.DateTimeFormat(locale, {
    hour: "numeric", minute: "2-digit", second: "2-digit", timeZone, timeZoneName: "shortOffset",
  });
  return (at) => format.format(at * 1000);
}
