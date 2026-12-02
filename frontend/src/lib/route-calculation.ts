export type NativeRouteAttempt = { key: string; id: string; startedAt: number };

// A route occupies its slot for up to 45 seconds. The server also enforces a
// five-second interval from dispatch and applies it across browser sessions.
export const slotRetryDelay = 5_000;
const slotWaitLimit = 50_000;

export function routeReceiptInFlight(status: string | undefined, httpStatus?: number) {
  if (httpStatus !== undefined && httpStatus !== 429 && httpStatus < 500) return false;
  return status === undefined || status === "queued" || status === "running";
}

export function nextRouteDispatch({ key, lastDispatched, native, active, blocked, rateLimited, attempt, slotAvailableAt, now }: {
  key: string | null;
  lastDispatched: string | null;
  native: boolean;
  active: boolean;
  blocked: boolean;
  rateLimited: boolean;
  attempt: NativeRouteAttempt | null;
  slotAvailableAt: number;
  now: number;
}): { delay: number; retry?: NativeRouteAttempt } | null {
  if (!key || !active || blocked) return null;
  if (!native) return key !== lastDispatched ? { delay: 160 } : null;
  const wait = Math.max(0, slotAvailableAt - now);
  if (key !== lastDispatched) return { delay: Math.max(320, wait) };
  if (rateLimited && attempt?.key === key && now + wait <= attempt.startedAt + slotWaitLimit) {
    return { delay: wait, retry: attempt };
  }
  return null;
}
