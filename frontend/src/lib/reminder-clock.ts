import type { Locale } from "./locale";

type ClockOccurrences =
  | { status: "empty" | "invalid" | "skipped" }
  | { status: "ready"; timestamps: number[] };

const day = 86_400_000;

function wallTime(date: Date) {
  const utc = new Date(0);
  utc.setUTCFullYear(date.getFullYear(), date.getMonth(), date.getDate());
  utc.setUTCHours(date.getHours(), date.getMinutes(), date.getSeconds());
  return utc.getTime();
}

export function reminderClockOccurrences(value: string): ClockOccurrences {
  if (!value) return { status: "empty" };
  if (!/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(?::\d{2})?$/.test(value)) return { status: "invalid" };
  const entered = value.length === 16 ? `${value}:00` : value;
  const wall = new Date(`${entered}Z`);
  if (!Number.isFinite(wall.getTime()) || wall.toISOString() !== `${entered}.000Z`) return { status: "invalid" };

  // Probe offsets on both sides of a transition and keep only exact wall-clock matches.
  const local = new Date(entered).getTime();
  const offsets = new Set([-day, 0, day].map((delta) => {
    const probe = local + delta;
    return probe - wallTime(new Date(probe));
  }));
  const matches = [...offsets].map((offset) => wall.getTime() + offset)
    .filter((instant) => wallTime(new Date(instant)) === wall.getTime());
  if (!matches.length) return { status: "skipped" };
  const timestamps = matches.map((instant) => instant / 1000)
    .filter((at) => at > 0 && at <= 253402300799).sort((a, b) => a - b);
  return timestamps.length ? { status: "ready", timestamps } : { status: "invalid" };
}

export function formatReminderClock(at: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, {
    year: "numeric", month: "short", day: "numeric",
    hour: "numeric", minute: "2-digit", second: "2-digit", timeZoneName: "shortOffset",
  }).format(at * 1000);
}
