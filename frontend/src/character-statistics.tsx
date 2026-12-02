import { useContext, useRef, useState } from "react";
import { Tabs } from "@base-ui/react/tabs";
import { Link } from "@tanstack/react-router";
import { Activity, ChartNoAxesCombined, Gauge, History, Package } from "lucide-react";
import CombatStatistics, { useCurrentCombat } from "./combat-statistics";
import { Button, buttonVariants } from "./components/ui/button";
import { EventHistory } from "./history";
import MarkButton from "./history-mark";
import type { Character, CharacterDetails } from "./lib/api";
import { characterPresence } from "./lib/character-presence";
import { combatCopy } from "./lib/combat-copy";
import { goldAmount } from "./lib/gold";
import { levelDuration } from "./lib/history-events";
import { copyFor, useLocale } from "./lib/locale";
import { LiveMeasurementsContext, matchingLiveFrame } from "./lib/live-measurements";
import { useOverviewMetrics } from "./lib/overview-metrics";
import { statisticsCopy } from "./lib/statistics-copy";
import { formatPing, formatStatistics } from "./lib/statistics-format";
import { useCharacterTab } from "./lib/use-character-tab";
import { HistoryCharts, LiveExperienceChart } from "./statistics";
import { PremiumTimer, VipTimer } from "./premium-timer";
import { RequestErrorText } from "./request-error-text";

const tabs = { Live: "live", DPS: "dps", History: "history", Events: "events", Drops: "drops" } as const;
const tabIcons = { Live: Activity, DPS: Gauge, History: ChartNoAxesCombined, Events: History, Drops: Package } as const;
type View = keyof typeof tabs;

function StatMeter({ kind, percent, label }: { kind: "hp" | "mp" | "xp" | "job"; percent?: number; label: string }) {
  const clamped = typeof percent === "number" && Number.isFinite(percent) ? Math.max(0, Math.min(100, percent)) : 0;
  return (
    <div className="stat-meter" data-kind={kind}>
      <span className="stat-meter-fill" style={{ width: `${clamped}%` }} aria-hidden="true" />
      <span className="stat-meter-text">{label}</span>
    </div>
  );
}

function activity(character: Character) {
  if (character.trading === true) return "trading";
  if (character.tracing === true) return "tracing";
  if (character.botting === true) return "botting";
  if (character.botting === false) return "idle";
}

function Live({ character, showCombat }: { character: Character; showCombat: () => void }) {
  const locale = useLocale();
  const frames = useContext(LiveMeasurementsContext);
  const position = matchingLiveFrame(character, frames.get(character.id))?.position ?? character;
  const t = copyFor(statisticsCopy, locale);
  const combatText = copyFor(combatCopy, locale);
  const averageDps = useCurrentCombat(character).reading?.direct_dps?.average;
  const { number, percent } = formatStatistics(locale, 1);
  const duration = (value: unknown) => levelDuration(typeof value === "number" ? value : null, locale) ?? "—";
  const currentActivity = activity(character);
  const presence = characterPresence(character);
  const status = presence !== "online" ? t(presence) : currentActivity
    ? `${t("connected")} · ${t(currentActivity)}` : t("connected");
  const { session_events: counts, ping_average: pingAverage } = character;
  const stats = [
    ["level", number(character.level), undefined],
    ["jobLevel", number(character.job_level), undefined],
    ["exp", percent(character.xp_percent), "ok"],
    ["sp", number(character.sp), undefined],
    ["killCount", number(character.kill_count), undefined],
    ["drops", number(counts?.drops), undefined],
    ["rareDrops", number(counts?.rare_drops), counts?.rare_drops ? "warn" : undefined],
    ["botTime", duration(character.botting_seconds), undefined],
    ["xpHour", percent(character.xp_percent_per_hour), "ok"],
    ["levelEta", duration(character.level_eta_seconds), undefined],
    ["deaths", number(counts?.deaths), counts?.deaths ? "danger" : undefined],
    ["ping", character.ping ? formatPing(character.ping.ms, locale) : "—", undefined],
  ] as const;
  const { job_xp: jobXp, job_max_xp: maxJobXp, sp_per_hour: spRate, xp_percent_per_hour: xpRate, native_sp: nativeSp } = character;
  const hpPercent = typeof character.hp === "number" && typeof character.hp_max === "number" && character.hp_max > 0
    ? (character.hp / character.hp_max) * 100 : undefined;
  const mpPercent = typeof character.mp === "number" && typeof character.mp_max === "number" && character.mp_max > 0
    ? (character.mp / character.mp_max) * 100 : undefined;
  const xpPercentValue = typeof character.xp_percent === "number" ? character.xp_percent : undefined;
  const jobPercent = typeof jobXp === "number" && typeof maxJobXp === "number" && maxJobXp > 0 && jobXp <= maxJobXp
    ? 100 * jobXp / maxJobXp : undefined;
  const run = useOverviewMetrics(character.id, true, character.online);
  const gains = run.isError ? null : run.data?.values;
  const now = Math.floor(Date.now() / 1000);
  function skillPointReading(native: number | undefined, observed: unknown) {
    const value = native ?? observed;
    if (typeof value !== "number" || !Number.isFinite(value)) return "—";
    return <>{number(value)} <small className="muted">{t(native === undefined ? "fromReports" : "fromPhBot")}</small></>;
  }
  const leftDetails = [
    ["hp", <StatMeter kind="hp" percent={hpPercent} label={`${number(character.hp)} / ${number(character.hp_max)}`} />],
    ["mp", <StatMeter kind="mp" percent={mpPercent} label={`${number(character.mp)} / ${number(character.mp_max)}`} />],
    ["exp", <StatMeter kind="xp" percent={xpPercentValue} label={percent(character.xp_percent)} />],
    ["job", typeof character.job_type === "string" ? character.job_type : "—"],
    ["jobXp", <StatMeter kind="job" percent={jobPercent} label={percent(jobPercent)} />],
    ["carriedGold", number(character.gold)],
    ["position", typeof position.x === "number" && typeof position.y === "number"
      ? `X ${number(position.x)} · Y ${number(position.y)}` : "—"],
    ["goldPerLoop", goldAmount(character.gold_per_loop, locale)],
    ["gameTime", duration(gains?.in_game_time)],
    ["vip", character.vip ? <VipTimer vip={character.vip} now={now} /> : "—"],
    ["premium", character.premium ? <PremiumTimer premium={character.premium} now={now} /> : "—"],
  ] as const;
  const rightDetails = [
    ["dps", <span className="actions">
      {averageDps != null && <span><span className="sr-only">{combatText("averageDirectDps")}{" "}</span>{number(averageDps)}</span>}
      <Button variant="link" size="sm" type="button" onClick={showCombat}>{combatText("view")}</Button>
    </span>],
    ["pingAverage", pingAverage ? <span title={t("pingAverageWindow", { count: number(pingAverage.samples) })}>
      {formatPing(pingAverage.ms, locale)}
    </span> : "—"],
    ["status", status],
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
  return <div className="stack" lang={locale}>
    <div className="row">
      <div className="actions">
        <span className="badge" data-tone={character.online ? "ok" : "warn"} data-dot>
          {t(presence)}
        </span>
      </div>
      {counts && <small className="muted">{t("eventsSince", { time: new Date(counts.started_at * 1000).toLocaleString(locale) })}</small>}
    </div>
    <dl className="kpi-grid" aria-label={t("liveStatistics")}>
      {stats.map(([label, value, tone]) => (
        <div className="kpi" key={label} data-tone={tone}>
          <dt className="kpi-label">{t(label)}</dt>
          <dd className="kpi-value">{value}</dd>
        </div>
      ))}
    </dl>
    <LiveExperienceChart id={character.id} />
    <section className="panel">
      <div className="row">
        <h2>{t("details")}</h2>
        {gains && run.data?.start != null && (
          <small className="muted">{t("gainsSince", { time: new Date(run.data.start * 1000).toLocaleString(locale) })}</small>
        )}
      </div>
      {run.error && <p role="alert"><RequestErrorText error={run.error} /></p>}
      <div className="stats-details-grid">
        <dl>
          {leftDetails.map(([label, value]) => (
            <div key={label}><dt>{t(label)}</dt><dd>{value}</dd></div>
          ))}
        </dl>
        <dl>
          {rightDetails.map(([label, value]) => (
            <div key={label}><dt>{t(label)}</dt><dd>{value}</dd></div>
          ))}
        </dl>
      </div>
    </section>
  </div>;
}

export default function CharacterStatistics({ character, csrf, unlocked }: {
  character: Character;
  access: CharacterDetails["access"];
  csrf: string;
  unlocked: boolean;
}) {
  const locale = useLocale();
  const t = copyFor(statisticsCopy, locale);
  const [view, setView] = useCharacterTab(String(character.id), "statistics");
  const [mark, setMark] = useState<string>();
  const dpsTab = useRef<HTMLButtonElement>(null);
  const id = character.id;
  return <div className="stack">
    <Tabs.Root value={view} onValueChange={setView} className="stack">
      <Tabs.List className="tab-strip" lang={locale} aria-label={t("characterStatistics")}>
        {(Object.keys(tabs) as View[]).map((tab) => {
          const Icon = tabIcons[tab];
          return (
            <Tabs.Tab key={tab} value={tab} ref={tab === "DPS" ? dpsTab : undefined}
              className={buttonVariants({ variant: "ghost" })}>
              <Icon aria-hidden="true" />
              {t(tabs[tab])}
            </Tabs.Tab>
          );
        })}
      </Tabs.List>
      <Tabs.Panel value="Live"><Live character={character} showCombat={() => {
        setView("DPS");
        dpsTab.current?.focus();
      }} /></Tabs.Panel>
      <Tabs.Panel value="DPS">{view === "DPS" && <CombatStatistics character={character} />}</Tabs.Panel>
      <Tabs.Panel value="History" keepMounted>
        <section className="panel" lang={locale} aria-label={t("statisticsHistory")}>
          <HistoryCharts id={id} markSelection={{ id: mark, onChange: setMark }} active={view === "History"} />
        </section>
      </Tabs.Panel>
      {(["Events", "Drops"] as const).map((journal) => <Tabs.Panel key={journal} value={journal} keepMounted>
        <EventHistory view={journal} characterId={id} mark={mark} onMarkChange={setMark} active={view === journal} />
      </Tabs.Panel>)}
    </Tabs.Root>
    <div className="row" lang={locale}>
      <Link to="/history" search={{ view: "gold", character: id }}>{t("goldHistory")}</Link>
      {unlocked && <MarkButton targets={[character]} csrf={csrf} draft={`statistics:${id}`} onView={(next) => {
        setMark(next);
        setView("History");
      }} />}
    </div>
  </div>;
}
