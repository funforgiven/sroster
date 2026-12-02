import type { ExpirySettings } from "./expiry-warning-options.ts";

export function remainingEntitlementSeconds(
  endsAt: number | null,
  browserMs: number,
  receiver?: { now: number; receivedMs: number },
): number {
  if (endsAt === null) return 0;
  const now = receiver
    ? receiver.now + Math.max(0, Math.floor((browserMs - receiver.receivedMs) / 1000))
    : Math.floor(browserMs / 1000);
  return Math.max(0, endsAt - now);
}

export function entitlementWarningStyle(seconds: number, settings: ExpirySettings | undefined) {
  return settings && seconds > 0 && seconds <= settings.days * 86_400 ? settings.style : undefined;
}
