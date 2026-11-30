import { lazy, Suspense, useState } from "react";
import { Tabs } from "@base-ui/react/tabs";
import { Link } from "@tanstack/react-router";
import { buttonVariants } from "./components/ui/button";
import { EventHistory } from "./history";
import MarkButton from "./history-mark";
import type { Character, CharacterDetails } from "./lib/api";
import { levelDuration } from "./lib/history-events";
import { display } from "./measurements";
import { HistoryCharts, LiveExperienceChart } from "./statistics";

const DashboardConsole = lazy(() => import("./dashboard-console"));

const tabs = ["Live", "History", "Events", "Drops"] as const;
type View = (typeof tabs)[number];

function percent(value: unknown) {
  return typeof value === "number"
    ? `${value.toLocaleString(undefined, { maximumFractionDigits: 2 })}%`
    : "—";
}

function duration(value: unknown) {
  return levelDuration(typeof value === "number" ? value : null) ?? "—";
}

function Live({ character }: { character: Character }) {
  const { session_events: counts, received_at: received } = character;
  const stats = [
    ["Level", display(character.level)],
    ["Job level", display(character.job_level)],
    ["EXP", percent(character.xp_percent)],
    ["SP", display(character.sp)],
    ["Kill count", display(character.kill_count)],
    ["Drops", display(counts?.drops)],
    ["Rare drops", display(counts?.rare_drops)],
    ["Botting time", duration(character.botting_seconds)],
    ["EXP per hour", percent(character.xp_percent_per_hour)],
    ["Time to level", duration(character.level_eta_seconds)],
    ["Deaths", display(counts?.deaths)],
  ];
  const { job_xp: jobXp, job_max_xp: maxJobXp, sp_per_hour: spRate, xp_percent_per_hour: xpRate } = character;
  const jobPercent = typeof jobXp === "number" && typeof maxJobXp === "number" && maxJobXp > 0
    ? 100 * jobXp / maxJobXp : undefined;
  const details = [
    ["HP", `${display(character.hp)} / ${display(character.hp_max)}`],
    ["MP", `${display(character.mp)} / ${display(character.mp_max)}`],
    ["EXP", `${display(character.xp)} / ${display(character.max_xp)}`],
    ["Job", display(character.job_type)],
    ["Job EXP", percent(jobPercent)],
    ["Carried gold", display(character.gold)],
    ["Position", typeof character.x === "number" && typeof character.y === "number"
      ? `${display(character.x)}, ${display(character.y)}` : "—"],
    ["EXP per minute", percent(typeof xpRate === "number" ? xpRate / 60 : undefined)],
    ["SP per minute", display(typeof spRate === "number" ? spRate / 60 : undefined)],
    ["SP per hour", display(spRate)],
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
      <dl>{details.map(([label, value]) => <div key={label}>
        <dt>{label}</dt><dd>{value}</dd>
      </div>)}</dl>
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
