import { lazy, Suspense, useState } from "react";
import { Tabs } from "@base-ui/react/tabs";
import { Link } from "@tanstack/react-router";
import { buttonVariants } from "./components/ui/button";
import { EventHistory } from "./history";
import MarkButton from "./history-mark";
import type { Character, CharacterDetails } from "./lib/api";
import { goldAmount } from "./lib/gold";
import { levelDuration } from "./lib/history-events";
import { copyFor, useLocale } from "./lib/locale";
import { useOverviewMetrics } from "./lib/overview-metrics";
import { statisticsCopy } from "./lib/statistics-copy";
import { formatPing, formatStatistics } from "./lib/statistics-format";
import { HistoryCharts, LiveExperienceChart } from "./statistics";
import { PremiumTimer, VipTimer } from "./premium-timer";

const DashboardConsole = lazy(() => import("./dashboard-console"));

const tabs = { Live: "live", History: "history", Events: "events", Drops: "drops" } as const;
type View = keyof typeof tabs;

function activity(character: Character) {
  if (character.trading === true) return "trading";
  if (character.tracing === true) return "tracing";
  if (character.botting === true) return "botting";
  if (character.botting === false) return "idle";
}

function Live({ character }: { character: Character }) {
  const locale = useLocale();
  const t = copyFor(statisticsCopy, locale);
  const { number, percent } = formatStatistics(locale, 1);
  const duration = (value: unknown) => levelDuration(typeof value === "number" ? value : null, locale) ?? "—";
  const currentActivity = activity(character);
  const status = !character.online ? t("stale") : currentActivity
    ? `${t("connected")} · ${t(currentActivity)}` : t("connected");
  const { session_events: counts, received_at: received } = character;
  const stats = [
    ["level", number(character.level)],
    ["jobLevel", number(character.job_level)],
    ["exp", percent(character.xp_percent)],
    ["sp", number(character.sp)],
    ["killCount", number(character.kill_count)],
    ["drops", number(counts?.drops)],
    ["rareDrops", number(counts?.rare_drops)],
    ["botTime", duration(character.botting_seconds)],
    ["xpHour", percent(character.xp_percent_per_hour)],
    ["levelEta", duration(character.level_eta_seconds)],
    ["deaths", number(counts?.deaths)],
  ] as const;
  const { job_xp: jobXp, job_max_xp: maxJobXp, sp_per_hour: spRate, xp_percent_per_hour: xpRate, native_sp: nativeSp } = character;
  const jobPercent = typeof jobXp === "number" && typeof maxJobXp === "number" && maxJobXp > 0 && jobXp <= maxJobXp
    ? 100 * jobXp / maxJobXp : undefined;
  const run = useOverviewMetrics(character.id);
  const gains = run.isError ? null : run.data?.values;
  const now = Math.floor(Date.now() / 1000);
  function skillPointReading(native: number | undefined, observed: unknown) {
    const value = native ?? observed;
    if (typeof value !== "number" || !Number.isFinite(value)) return "—";
    return <>{number(value)} <small className="muted">{t(native === undefined ? "fromReports" : "fromPhBot")}</small></>;
  }
  const details = [
    ["hp", `${number(character.hp)} / ${number(character.hp_max)}`],
    ["mp", `${number(character.mp)} / ${number(character.mp_max)}`],
    ["exp", percent(character.xp_percent)],
    ["job", typeof character.job_type === "string" ? character.job_type : "—"],
    ["jobXp", percent(jobPercent)],
    ["carriedGold", number(character.gold)],
    ["position", typeof character.x === "number" && typeof character.y === "number"
      ? `X ${number(character.x)} · Y ${number(character.y)}` : "—"],
    ["goldPerLoop", goldAmount(character.gold_per_loop, locale)],
    ["gameTime", duration(gains?.in_game_time)],
    ["vip", character.vip ? <VipTimer vip={character.vip} now={now} /> : "—"],
    ["premium", character.premium ? <PremiumTimer premium={character.premium} now={now} /> : "—"],
    ["status", status],
    ["ping", character.ping ? <span title={t("gameHostRoundTrip")}>{formatPing(character.ping.ms, locale)}</span> : "—"],
    ["xpMinute", percent(typeof xpRate === "number" ? xpRate / 60 : undefined)],
    ["spMinute", skillPointReading(nativeSp?.per_minute, typeof spRate === "number" ? spRate / 60 : undefined)],
    ["spHour", skillPointReading(nativeSp?.per_hour, spRate)],
    ["jobXpHour", percent(gains?.job_xp_percent_per_hour)],
    ["xpGained", percent(gains?.xp_percent_gained)],
    ["spGained", skillPointReading(nativeSp?.gained, gains?.sp_gained)],
    ["jobXpGained", percent(gains?.job_xp_percent_gained)],
    ["xpRatio", percent(typeof character.exp_ratio === "number" ? character.exp_ratio * 100 : undefined)],
    ["goldGained", goldAmount(gains?.gold_gained, locale)],
  ] as const;
  const seen = new Date(received * 1000);
  return <>
    <section className="panel" lang={locale} aria-label={t("liveStatistics")}>
      <p><span className={character.online ? "online" : "stale"}>{t(character.online ? "online" : "stale")}</span>
        {" · "}{t("lastReport")} <time dateTime={seen.toISOString()}>{seen.toLocaleString(locale)}</time>
      </p>
      <dl className="statistics-metrics">{stats.map(([label, value]) => <div key={label}>
        <dt>{t(label)}</dt><dd>{value}</dd>
      </div>)}</dl>
      {counts && <small>{t("eventsSince", { time: new Date(counts.started_at * 1000).toLocaleString(locale) })}</small>}
    </section>
    <LiveExperienceChart id={character.id} />
    <section className="panel" lang={locale}>
      <h2>{t("details")}</h2>
      {run.error && <p role="alert" lang="en">{run.error.message}</p>}
      <dl>{details.map(([label, value]) => <div key={label}>
        <dt>{t(label)}</dt><dd>{value}</dd>
      </div>)}</dl>
      {gains && run.data?.start != null && <small>{t("gainsSince", { time: new Date(run.data.start * 1000).toLocaleString(locale) })}</small>}
    </section>
  </>;
}

export default function CharacterStatistics({ character, access, csrf, unlocked }: {
  character: Character;
  access: CharacterDetails["access"];
  csrf: string;
  unlocked: boolean;
}) {
  const locale = useLocale();
  const t = copyFor(statisticsCopy, locale);
  const [view, setView] = useState<View>("Live");
  const [mark, setMark] = useState<string>();
  const id = character.id;
  return <>
    <Tabs.Root value={view} onValueChange={setView}>
      <Tabs.List className="segmented" lang={locale} aria-label={t("characterStatistics")}>
        {(Object.keys(tabs) as View[]).map((tab) => <Tabs.Tab key={tab} value={tab}
          className={buttonVariants({ variant: view === tab ? "default" : "outline", size: "lg" })}>
          {t(tabs[tab])}
        </Tabs.Tab>)}
      </Tabs.List>
      <Tabs.Panel value="Live"><Live character={character} /></Tabs.Panel>
      <Tabs.Panel value="History" keepMounted>
        <section className="panel" lang={locale} aria-label={t("statisticsHistory")}>
          <HistoryCharts id={id} markSelection={{ id: mark, onChange: setMark }} active={view === "History"} />
        </section>
      </Tabs.Panel>
      {(["Events", "Drops"] as const).map((journal) => <Tabs.Panel key={journal} value={journal} keepMounted>
        <EventHistory view={journal} characterId={id} mark={mark} onMarkChange={setMark} active={view === journal} />
      </Tabs.Panel>)}
    </Tabs.Root>
    <div className="actions" lang={locale}>
      {unlocked && <MarkButton characters={[id]} csrf={csrf} onView={(next) => {
        setMark(next);
        setView("History");
      }} />}
      <Link to="/history" search={{ view: "gold", character: id }}>{t("goldHistory")}</Link>
    </div>
    <Suspense fallback={<p role="status" lang={locale}>{t("openingConsole")}</p>}>
      <DashboardConsole character={id} members={[{ ...character, access }]} />
    </Suspense>
  </>;
}
