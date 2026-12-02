import type { HistoryEvent } from "./history-events";

const rangeSeconds: Record<string, number> = { "24h": 86_400, "7d": 604_800, "30d": 2_592_000 };
export const minJournalRefreshMs = 250;
export type JournalPage = {
  events: HistoryEvent[];
  total?: number;
  next: string | null;
  now?: number;
  expires_at?: number | null;
};

type PageTiming = Pick<JournalPage, "now" | "expires_at"> & {
  receivedAt: number;
  events: readonly Pick<HistoryEvent, "at">[];
};

export function journalRefreshDelay(
  pages: readonly PageTiming[], range: string, marked = false, clientNow = Date.now(),
): number | false {
  const seconds = Object.hasOwn(rangeSeconds, range) ? rangeSeconds[range] : undefined;
  if (marked || seconds === undefined) return false;
  let delay = Infinity;
  for (const page of pages) {
    if (page.now == null) continue;
    const oldest = page.events.at(-1);
    // Older receivers report server time but omit the lookahead deadline.
    const expires = page.expires_at === undefined && oldest ? oldest.at + seconds + 1 : page.expires_at;
    if (expires == null) continue;
    const elapsed = Math.max(0, clientNow - page.receivedAt);
    delay = Math.min(delay, (expires - page.now) * 1000 - elapsed);
  }
  return Number.isFinite(delay) ? Math.max(minJournalRefreshMs, Math.min(3_600_000, delay)) : false;
}
