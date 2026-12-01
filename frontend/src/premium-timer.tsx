import { TriangleAlert } from "lucide-react";
import type { Premium, Vip } from "./lib/api";
import { premiumCopy } from "./lib/expiry-warning-copy";
import { useExpiryWarnings } from "./lib/expiry-warnings";
import { useCopy, useLocale, type Locale } from "./lib/locale";
import { useSession } from "./lib/session";

function duration(seconds: number, locale: Locale) {
  const unit = (value: number, measure: "day" | "hour" | "minute" | "second") =>
    value.toLocaleString(locale, { style: "unit", unit: measure, unitDisplay: "narrow" });
  if (seconds >= 86400) return `${unit(Math.floor(seconds / 86400), "day")} ${unit(Math.floor(seconds / 3600) % 24, "hour")}`;
  if (seconds >= 3600) return `${unit(Math.floor(seconds / 3600), "hour")} ${unit(Math.floor(seconds / 60) % 60, "minute")}`;
  if (seconds >= 60) return unit(Math.floor(seconds / 60), "minute");
  return unit(seconds, "second");
}

function EntitlementTimer({ reading, label, inactive, now }: {
  reading: Pick<Premium, "period_ends_at" | "observed_at">;
  label: string;
  inactive?: string;
  now: number;
}) {
  const t = useCopy(premiumCopy);
  const locale = useLocale();
  const remaining = Math.max(0, (reading.period_ends_at ?? now) - now);
  const { data: session } = useSession();
  const { query } = useExpiryWarnings(session?.cache_scope, !!session?.user && remaining > 0);
  const settings = query.data?.settings;
  const warning = settings && remaining > 0 && remaining <= settings.days * 86400 ? settings.style : undefined;
  return <span className="premium-timer" data-warning={warning}
    title={`${label} · ${t("observed", {
      time: new Date(reading.observed_at * 1000).toLocaleString(locale),
    })}`}>
    {warning && <><TriangleAlert size={14} aria-hidden="true" /><span className="sr-only">{t("endingSoon")} </span></>}
    {remaining > 0 ? duration(remaining, locale) : reading.period_ends_at == null && inactive ? inactive : t("ended")}
  </span>;
}

export function PremiumTimer({ premium, now }: { premium: Premium; now: number }) {
  const t = useCopy(premiumCopy);
  return <EntitlementTimer reading={premium} label={premium.name ?? t("title")} now={now} />;
}

export function VipTimer({ vip, now }: { vip: Vip; now: number }) {
  const t = useCopy(premiumCopy);
  return <EntitlementTimer reading={vip} label={t("vip")} inactive={t("vipInactive")} now={now} />;
}

export function VipSummary({ vip }: { vip: Vip }) {
  const t = useCopy(premiumCopy);
  return <section className="panel">
    <h2>{t("vip")}</h2>
    <dl>
      <dt>{t("remaining")}</dt>
      <dd><VipTimer vip={vip} now={Math.floor(Date.now() / 1000)} /></dd>
    </dl>
  </section>;
}

export function PremiumSummary({ premium }: { premium: Premium }) {
  const t = useCopy(premiumCopy);
  const locale = useLocale();
  return <section className="panel">
    <h2>{t("title")}</h2>
    {premium.name && <p>{premium.name}</p>}
    <dl>
      <dt>{t("remaining")}</dt>
      <dd><PremiumTimer premium={premium} now={Math.floor(Date.now() / 1000)} /></dd>
      <dt>{t("goldTime")}</dt>
      <dd>{duration(premium.quota_seconds, locale)}{premium.paused && ` · ${t("paused")}`}</dd>
    </dl>
  </section>;
}
