import { lazy, Suspense } from "react";
const WorldMap = lazy(() =>
  import("./map").then(({ WorldMap }) => ({ default: WorldMap })),
);
const CharacterStall = lazy(() =>
  import("./market").then((m) => ({ default: m.CharacterStall })),
);
const Statistics = lazy(() => import("./statistics"));
const MarkButton = lazy(() => import("./history-mark"));
const DashboardLayout = lazy(() => import("./dashboard-layout"));
const DashboardConsole = lazy(() => import("./dashboard-console"));
const GameChat = lazy(() => import("./chat"));
const TodayPanel = lazy(() =>
  import("./daily-summary").then((m) => ({ default: m.TodayPanel })),
);
const CharacterGold = lazy(() =>
  import("./daily-summary").then((m) => ({ default: m.CharacterGold })),
);
import { SavedProtection } from "./protection";
import { OrganizedRoster } from "./roster-organization";
import { Gameplay } from "./gameplay";
import { display, CharacterInventory } from "./measurements";
import { CharacterLinks } from "./management";
import { Link } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import {
  api,
  type Character,
  type CharacterDetails,
  type Party,
} from "./lib/api";

export function Status({ online }: { online: boolean }) {
  return (
    <span className={online ? "online" : "stale"}>
      {online ? "Online" : "Stale"}
    </span>
  );
}

export function PartyView({ csrf }: { csrf: string }) {
  const roster = useQuery({
    queryKey: ["party"],
    queryFn: () => api<Party>("/api/party"),
    refetchInterval: 15000,
  });
  if (roster.isPending) return <p role="status">Loading character reports…</p>;
  if (roster.error) return <p role="alert">{roster.error.message}</p>;
  const { online, members, mean_rate, now } = roster.data;
  return (
    <>
      <h1>Party roster</h1>
      {members.length ? (
        <p className="summary">
          {online} of {members.length} online
          {mean_rate != null && (
            <> · Average {display(Math.round(mean_rate))} XP/min</>
          )}
        </p>
      ) : (
        <section className="panel empty">
          <h2>Waiting for character reports</h2>
          <p>
            Connect a phBot installation to see its characters here. The roster
            shows the last 24 hours.
          </p>
        </section>
      )}
      <Suspense fallback={<p role="status">Loading dashboard layout…</p>}>
        <DashboardLayout
          csrf={csrf}
          panels={{
            today: (
              <Suspense fallback={<p role="status">Loading today’s totals…</p>}>
                <TodayPanel />
              </Suspense>
            ),
            characters: (
              <section aria-label="Characters">
                <OrganizedRoster members={members} now={now} csrf={csrf} />
              </section>
            ),
            live: (
              <section className="roster-live-panel" aria-label="Live panel">
                <Suspense fallback={<p role="status">Loading map…</p>}>
                  <WorldMap embedded />
                </Suspense>
              </section>
            ),
            console: (
              <Suspense fallback={<p role="status">Loading activity…</p>}>
                <DashboardConsole members={members} />
              </Suspense>
            ),
          }}
        />
      </Suspense>
    </>
  );
}
const groups: Record<string, Record<string, string>> = {
  Character: {
    level: "Level",
    hp: "HP",
    hp_max: "Max HP",
    mp: "MP",
    mp_max: "Max MP",
    dead: "Dead",
    xp: "XP",
    max_xp: "Next level",
    xp_rate: "XP/min",
    sp: "SP",
  },
  Job: {
    job_type: "Type",
    job_name: "Nickname",
    job_level: "Level",
    job_xp: "EXP",
    job_max_xp: "Next level",
  },
  "Equipment and skills": {
    weapon: "Weapon",
    shield: "Shield",
    durability: "Lowest durability",
    masteries: "Masteries",
    buffs: "Active buffs",
  },
  Training: {
    profile: "Profile",
    zone: "Zone",
    x: "X",
    y: "Y",
    camp: "Camp",
    radius: "Radius",
    pick_radius: "Pickup radius",
    party_size: "Party size",
    mobs: "Nearby monsters",
  },
  Supplies: {
    gold: "Gold",
    bank_gold: "Storage gold",
    free_slots: "Free slots",
    potions: "Potions",
    scrolls: "Scrolls",
  },
};
export function CharacterView({ id, csrf }: { id: string; csrf: string }) {
  const result = useQuery({
    meta: { characterAccess: true },
    queryKey: ["character", id],
    queryFn: () =>
      api<CharacterDetails>(`/api/characters/${encodeURIComponent(id)}`),
    refetchInterval: 10000,
    retry: false,
  });
  if (result.isError) return <p role="alert">{result.error.message}</p>;
  if (!result.data) return <p role="status">Loading character…</p>;
  const m: Character = result.data.character;
  return (
    <>
      <Link to="/" className="back">
        ← Party roster
      </Link>
      <p className="eyebrow">
        {m.server}
        {m.role && ` · ${m.role}`}
      </p>
      <h1>{m.name}</h1>
      <p>
        <Status online={m.online} /> · Last report{" "}
        {new Date(m.received_at * 1000).toLocaleString()}
      </p>
      <Link to="/map" search={{ character: m.id }}>
        Open character map
      </Link>
      <Link to="/history" search={{ view: "gold", character: m.id }}>
        View character gold history
      </Link>
      <div className="columns">
        {Object.entries(groups).map(([heading, fields]) => (
          <section className="panel" key={heading}>
            <h2>{heading}</h2>
            <dl>
              {Object.entries(fields).map(([key, label]) => (
                <div key={key}>
                  <dt>{label}</dt>
                  <dd>{display(m[key])}</dd>
                </div>
              ))}
              {heading === "Supplies" && (
                <Suspense fallback={null}><CharacterGold id={m.id} /></Suspense>
              )}
            </dl>
          </section>
        ))}
      </div>
      <Suspense fallback={null}>
        <MarkButton key={id} characters={[m.id]} csrf={csrf} />
      </Suspense>
      <Gameplay
        key={id}
        id={id}
        csrf={csrf}
        canWrite={result.data.access !== "read" && m.bot_controls === true}
        character={m}
      />
      <Suspense fallback={null}>
        <Statistics key={id} id={m.id} />
      </Suspense>
      <SavedProtection key={id} id={id} />
      <Suspense fallback={null}>
        <CharacterStall key={id} id={m.id} csrf={csrf} />
      </Suspense>
      <CharacterInventory
        key={id}
        id={id}
        bag={m.inventory}
        receivedAt={m.received_at}
        canSort={
          result.data.access !== "read" &&
          m.online &&
          m.bot_controls === true &&
          m.sort_controls === true
        }
      />
      {result.data.access === "owner" && (
        <>
          <Suspense fallback={<p role="status">Opening game chat…</p>}>
            <GameChat character={id} />
          </Suspense>
          <CharacterLinks id={id} csrf={csrf} />
        </>
      )}
    </>
  );
}
