import { lazy, Suspense, useState } from "react";
import { Tabs } from "@base-ui/react/tabs";
import { Link } from "@tanstack/react-router";
import { buttonVariants } from "./components/ui/button";
import { EventHistory } from "./history";
import MarkButton from "./history-mark";
import type { Character, CharacterDetails } from "./lib/api";
import { goldAmount } from "./lib/gold";
import { levelDuration } from "./lib/history-events";
import { displayPercent, useOverviewMetrics } from "./lib/overview-metrics";
import { display } from "./measurements";
import { HistoryCharts, LiveExperienceChart } from "./statistics";

const DashboardConsole = lazy(() => import("./dashboard-console"));

const tabs = ["Live", "History", "Events", "Drops"] as const;
type View = (typeof tabs)[number];

function duration(value: unknown) {
  return levelDuration(typeof value === "number" ? value : null) ?? "—";
}

function status(character: Character) {
  if (!character.online) return "Stale";
  if (character.trading === true) return "Connected · Trading";
  if (character.tracing === true) return "Connected · Tracing";
  if (character.botting === true) return "Connected · Botting";
  if (character.botting === false) return "Connected · Idle";
  return "Connected";
}

function Live({ character }: { character: Character }) {
  const { session_events: counts, received_at: received } = character;
  const stats = [
    ["Level", display(character.level)],
    ["Job level", display(character.job_level)],
    ["EXP", displayPercent(character.xp_percent)],
    ["SP", display(character.sp)],
    ["Kill count", display(character.kill_count)],
    ["Drops", display(counts?.drops)],
    ["Rare drops", display(counts?.rare_drops)],
    ["Botting time", duration(character.botting_seconds)],
    ["EXP per hour", displayPercent(character.xp_percent_per_hour)],
    ["Time to level", duration(character.level_eta_seconds)],
    ["Deaths", display(counts?.deaths)],
  ];
  const { job_xp: jobXp, job_max_xp: maxJobXp, sp_per_hour: spRate, xp_percent_per_hour: xpRate } = character;
  const jobPercent = typeof jobXp === "number" && typeof maxJobXp === "number" && maxJobXp > 0 && jobXp <= maxJobXp
    ? 100 * jobXp / maxJobXp : undefined;
  const run = useOverviewMetrics(character.id);
  const gains = run.isError ? null : run.data?.values;
  const details = [
    ["HP", `${display(character.hp)} / ${display(character.hp_max)}`],
    ["MP", `${display(character.mp)} / ${display(character.mp_max)}`],
    ["EXP", displayPercent(character.xp_percent)],
    ["Job", display(character.job_type)],
    ["Job EXP", displayPercent(jobPercent)],
    ["Carried gold", display(character.gold)],
    ["Position", typeof character.x === "number" && typeof character.y === "number"
      ? `${display(character.x)}, ${display(character.y)}` : "—"],
    ["In-game time", duration(gains?.in_game_time)],
    ["Status", status(character)],
    ["EXP per minute", displayPercent(typeof xpRate === "number" ? xpRate / 60 : undefined)],
    ["SP per minute", display(typeof spRate === "number" ? spRate / 60 : undefined)],
    ["SP per hour", display(spRate)],
    ["Job EXP per hour", displayPercent(gains?.job_xp_percent_per_hour)],
    ["EXP gained", displayPercent(gains?.xp_percent_gained)],
    ["SP gained", display(gains?.sp_gained)],
    ["Job EXP gained", displayPercent(gains?.job_xp_percent_gained)],
    ["EXP ratio", displayPercent(typeof character.exp_ratio === "number" ? character.exp_ratio * 100 : undefined)],
    ["Gold gained", goldAmount(gains?.gold_gained)],
  ];
  const seen = new Date(received * 1000);
  return <>
    <section className="panel" aria-label="Live statistics">
      <p><span className={character.online ? "online" : "stale"}>{character.online ? "Online" : "Stale"}</span>
        {" · Last report "}<time dateTime={seen.toISOString()}>{seen.toLocaleString()}</time>
      </p>
      <dl className="statistics-metrics">{stats.map(([label, value]) => <div key={label}>
        <dt>{label}</dt><dd>{value}</dd>
      </div>)}</dl>
      {counts && <small>Drops and deaths observed since {new Date(counts.started_at * 1000).toLocaleString()}.</small>}
    </section>
    <LiveExperienceChart id={character.id} />
    <section className="panel">
      <h2>Details</h2>
      {run.error && <p role="alert">{run.error.message}</p>}
      <dl>{details.map(([label, value]) => <div key={label}>
        <dt>{label}</dt><dd>{value}</dd>
      </div>)}</dl>
      {gains && run.data?.start != null && <small>Elapsed time and gains observed since {new Date(run.data.start * 1000).toLocaleString()}.</small>}
    </section>
  </>;
}

export default function CharacterStatistics({ character, access, csrf, unlocked }: {
  character: Character;
  access: CharacterDetails["access"];
  csrf: string;
  unlocked: boolean;
}) {
  const [view, setView] = useState<View>("Live");
  const [mark, setMark] = useState<string>();
  const id = character.id;
  return <>
    <Tabs.Root value={view} onValueChange={setView}>
      <Tabs.List className="actions" aria-label="Character statistics">
        {tabs.map((tab) => <Tabs.Tab key={tab} value={tab}
          className={buttonVariants({ variant: view === tab ? "default" : "outline", size: "lg" })}>
          {tab}
        </Tabs.Tab>)}
      </Tabs.List>
      <Tabs.Panel value="Live"><Live character={character} /></Tabs.Panel>
      <Tabs.Panel value="History" keepMounted>
        <section className="panel" aria-label="Statistics history">
          <HistoryCharts id={id} markSelection={{ id: mark, onChange: setMark }} active={view === "History"} />
        </section>
      </Tabs.Panel>
      {(["Events", "Drops"] as const).map((journal) => <Tabs.Panel key={journal} value={journal} keepMounted>
        <EventHistory view={journal} characterId={id} mark={mark} onMarkChange={setMark} active={view === journal} />
      </Tabs.Panel>)}
    </Tabs.Root>
    <div className="actions">
      {unlocked && <MarkButton characters={[id]} csrf={csrf} onView={(next) => {
        setMark(next);
        setView("History");
      }} />}
      <Link to="/history" search={{ view: "gold", character: id }}>View character gold history</Link>
    </div>
    <Suspense fallback={<p role="status">Opening console…</p>}>
      <DashboardConsole character={id} members={[{ ...character, access }]} />
    </Suspense>
  </>;
}
