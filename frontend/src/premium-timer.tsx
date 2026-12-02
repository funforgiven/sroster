import { TriangleAlert } from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
import { useSyncExternalStore } from "react";
import type { Party, Premium, Vip } from "./lib/api";
import { entitlementWarningStyle, remainingEntitlementSeconds } from "./lib/entitlement-clock";
import { premiumCopy } from "./lib/expiry-warning-copy";
import { useExpiryWarnings } from "./lib/expiry-warnings";
import { useCopy, useLocale, type Locale } from "./lib/locale";
import { partyKey } from "./lib/party";
import { useSession } from "./lib/session";

const countdowns = new Set<() => void>();
let interval: number | undefined;
let sampledBrowserMs: number | undefined;

function notifyCountdowns() {
  if (document.hidden) return;
  sampledBrowserMs = Date.now();
  for (const update of countdowns) update();
}

function subscribeCountdown(update: () => void) {
  countdowns.add(update);
  if (interval === undefined) {
    sampledBrowserMs = Date.now();
    interval = window.setInterval(notifyCountdowns, 1000);
    document.addEventListener("visibilitychange", notifyCountdowns);
  }
  return () => {
    countdowns.delete(update);
    if (countdowns.size === 0 && interval !== undefined) {
      window.clearInterval(interval);
      interval = undefined;
      sampledBrowserMs = undefined;
      document.removeEventListener("visibilitychange", notifyCountdowns);
    }
  };
}

const noCountdown = () => () => {};

function duration(seconds: number, locale: Locale) {
  const unit = (value: number, measure: "day" | "hour" | "minute" | "second") =>
    value.toLocaleString(locale, { style: "unit", unit: measure, unitDisplay: "narrow" });
  if (seconds >= 86400) return `${unit(Math.floor(seconds / 86400), "day")} ${unit(Math.floor(seconds / 3600) % 24, "hour")}`;
  if (seconds >= 3600) return `${unit(Math.floor(seconds / 3600), "hour")} ${unit(Math.floor(seconds / 60) % 60, "minute")}`;
  if (seconds >= 60) return unit(Math.floor(seconds / 60), "minute");
  return unit(seconds, "second");
}

function EntitlementTimer({ reading, label, inactive }: {
  reading: Pick<Premium, "period_ends_at" | "observed_at">;
  label: string;
  inactive?: string;
}) {
  const t = useCopy(premiumCopy);
  const locale = useLocale();
  const client = useQueryClient();
  const { data: session } = useSession(false);
  const scope = session?.cache_scope ?? null;
  const remaining = useSyncExternalStore(reading.period_ends_at === null ? noCountdown : subscribeCountdown, () => {
    if (reading.period_ends_at === null) return 0;
    const roster = scope === null ? undefined : client.getQueryState<Party>(partyKey(scope));
    const receiver = roster?.data && { now: roster.data.now, receivedMs: roster.dataUpdatedAt };
    return remainingEntitlementSeconds(reading.period_ends_at, sampledBrowserMs ?? Date.now(), receiver);
  });
  const { query } = useExpiryWarnings(scope, !!session?.user && remaining > 0);
  const warning = entitlementWarningStyle(remaining, query.data?.settings);
  return <span className="premium-timer" data-warning={warning}
    title={`${label} · ${t("observed", {
      time: new Date(reading.observed_at * 1000).toLocaleString(locale),
    })}`}>
    {warning && <><TriangleAlert size={14} aria-hidden="true" /><span className="sr-only">{t("endingSoon")} </span></>}
    {remaining > 0 ? duration(remaining, locale) : reading.period_ends_at == null && inactive ? inactive : t("ended")}
  </span>;
}

export function PremiumTimer({ premium }: { premium: Premium }) {
  const t = useCopy(premiumCopy);
  return <EntitlementTimer reading={premium} label={premium.name ?? t("title")} />;
}

export function VipTimer({ vip }: { vip: Vip }) {
  const t = useCopy(premiumCopy);
  return <EntitlementTimer reading={vip} label={t("vip")} inactive={t("vipInactive")} />;
}

export function VipSummary({ vip }: { vip: Vip }) {
  const t = useCopy(premiumCopy);
  return <section className="panel">
    <h2 className="card-label">{t("vip")}</h2>
    <dl>
      <div><dt>{t("remaining")}</dt><dd><VipTimer vip={vip} /></dd></div>
    </dl>
  </section>;
}

export function PremiumSummary({ premium }: { premium: Premium }) {
  const t = useCopy(premiumCopy);
  const locale = useLocale();
  return <section className="panel">
    <h2 className="card-label">{t("title")}</h2>
    {premium.name && <p className="muted">{premium.name}</p>}
    <dl>
      <div><dt>{t("remaining")}</dt><dd><PremiumTimer premium={premium} /></dd></div>
      <div><dt>{t("goldTime")}</dt><dd>{duration(premium.quota_seconds, locale)}{premium.paused && ` · ${t("paused")}`}</dd></div>
    </dl>
  </section>;
}
