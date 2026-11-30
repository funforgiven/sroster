import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { api, type Character, type CharacterDetails } from "./lib/api";
import { useAppearance, type CharacterPageStyle } from "./lib/appearance";
import {
  canOpenPanel, characterGroups, characterPanels, selectedCharacterPanel, simplePanels, type CharacterPanel,
} from "./lib/character-panels";
import { useSession } from "./lib/session";
import { display, CharacterInventory } from "./measurements";
import { Gameplay } from "./gameplay";
import { SavedProtection } from "./protection";
import { CharacterLinks, GrantForm } from "./management";
import { OverviewLayout } from "./overview-layouts";
import { describe, type HistoryEvent } from "./lib/history-events";

const CharacterMap = lazy(() => import("./map").then((m) => ({ default: m.CharacterMap })));
const CharacterStall = lazy(() => import("./market").then((m) => ({ default: m.CharacterStall })));
const CharacterTrade = lazy(() => import("./character-trade"));
const CharacterGold = lazy(() => import("./daily-summary").then((m) => ({ default: m.CharacterGold })));
const Statistics = lazy(() => import("./statistics"));
const MarkButton = lazy(() => import("./history-mark"));
const GuildStorage = lazy(() => import("./guild-storage"));
const GameChat = lazy(() => import("./chat"));
const DashboardConsole = lazy(() => import("./dashboard-console"));
const PartyRoster = lazy(() => import("./social").then((m) => ({ default: m.PartyRoster })));
const GuildRoster = lazy(() => import("./social").then((m) => ({ default: m.GuildRoster })));
const AcademyRoster = lazy(() => import("./social").then((m) => ({ default: m.AcademyRoster })));

const vitals = {
  hp: "HP", hp_max: "Max HP", mp: "MP", mp_max: "Max MP", dead: "Dead",
  xp: "XP", max_xp: "Next level", xp_rate: "XP/min", sp: "SP",
};
const job = { job_type: "Type", job_name: "Nickname", job_level: "Level", job_xp: "EXP", job_max_xp: "Next level" };
const equipment = {
  weapon: "Weapon", shield: "Shield", durability: "Lowest durability", masteries: "Masteries", buffs: "Active buffs",
};
const training = {
  profile: "Profile", zone: "Zone", x: "X", y: "Y", camp: "Camp",
  radius: "Radius", pick_radius: "Pickup radius", party_size: "Party size", mobs: "Nearby monsters",
};
const supplies = { gold: "Gold", bank_gold: "Storage gold", free_slots: "Free slots", potions: "Potions", scrolls: "Scrolls" };
const pace = { xp_per_hour: "XP per hour", sp_per_hour: "SP per hour", gold_per_hour: "Gold per hour", kills_per_hour: "Kills per hour" };

function RecentCharacterEvents({ id, kind }: { id: number; kind: "drops" | "death" }) {
  const drops = kind === "drops";
  const params = new URLSearchParams({ character: String(id), kind, range: "24h" });
  const result = useQuery({
    queryKey: ["overview-events", id, kind], meta: { characterAccess: true },
    queryFn: () => api<{ events: HistoryEvent[] }>("/api/history?" + params),
    refetchInterval: 15000,
  });
  const events = result.data?.events;
  return <section className="panel">
    <h2>{drops ? "Last drops" : "Last deaths"}</h2>
    {result.error ? <p role="alert">{result.error.message}</p>
      : !events ? <p role="status">Loading recent events…</p>
      : events.length ? <ul>{events.slice(0, 5).map((event) => {
        const at = new Date(event.at * 1000);
        return <li key={event.id}>
          <time dateTime={at.toISOString()}>{at.toLocaleString()}</time>
          {drops && ` · ${event.label ?? describe(event)}`}
        </li>;
      })}</ul> : <p>No {drops ? "drops" : "deaths"} recorded in the last 24 hours.</p>}
  </section>;
}

function PetOverview({ id }: { id: string }) {
  const result = useQuery({
    queryKey: ["containers", id], meta: { characterAccess: true },
    queryFn: () => api<{ containers: Partial<Record<"pickup_pet" | "transport", {
      contents: { items: unknown[] } | null;
    }>> }>(`/api/characters/${encodeURIComponent(id)}/containers`),
    refetchInterval: 15000,
  });
  const containers = result.data?.containers;
  return <section className="panel">
    <h2>Pet and transport</h2>
    {result.error ? <p role="alert">{result.error.message}</p>
      : !containers ? <p role="status">Loading pet and transport…</p>
      : <dl>{([["pickup_pet", "Pickup pet"], ["transport", "Transport"]] as const).map(([kind, label]) => {
        const count = containers[kind]?.contents?.items.length;
        return <div key={kind}><dt>{label}</dt><dd>{count == null ? "Unavailable" : `${count} occupied slots`}</dd></div>;
      })}</dl>}
    <Link to="/characters/$id" params={{ id }} search={{ panel: "inventory" }}>Open inventory</Link>
  </section>;
}

function Fields({ title, character, fields, showGold = false }: {
  title: string; character: Character; fields: Record<string, string>; showGold?: boolean;
}) {
  return (
    <section className="panel">
      <h2>{title}</h2>
      <dl>
        {Object.entries(fields).map(([field, label]) => (
          <div key={field}><dt>{label}</dt><dd>{display(character[field])}</dd></div>
        ))}
        {showGold && <Suspense fallback={null}><CharacterGold id={character.id} /></Suspense>}
      </dl>
    </section>
  );
}

function PanelLinks({ id, active, panels }: { id: string; active: CharacterPanel; panels: readonly CharacterPanel[] }) {
  return panels.map((panel) => (
    <Link key={panel} to="/characters/$id" params={{ id }} search={{ panel }}
      activeOptions={{ exact: true, includeSearch: true }}
      aria-current={active === panel ? "page" : undefined}>
      {characterPanels[panel]}
    </Link>
  ));
}

function CharacterNavigation({ id, active, style, owner }: {
  id: string; active: CharacterPanel; style: CharacterPageStyle; owner: boolean;
}) {
  const more = useRef<HTMLDetailsElement>(null);
  useEffect(() => {
    if (style === "simple" && !simplePanels.includes(active) && more.current) {
      more.current.open = true;
    }
  }, [style, active]);
  const allowed = (panel: CharacterPanel) => canOpenPanel(panel, owner);
  const groups = characterGroups.map((group) => ({ ...group, panels: group.panels.filter(allowed) }));
  if (style === "simple") {
    return (
      <div className="character-navigation">
        <nav aria-label="Character panels">
          <PanelLinks id={id} active={active} panels={simplePanels} />
        </nav>
        <details className="character-more" ref={more}>
          <summary>More character panels</summary>
          {groups.map((group) => {
            const extras = group.panels.filter((panel) => !simplePanels.includes(panel));
            return extras.length > 0 && (
              <nav key={group.label} aria-label={group.label}>
                <span>{group.label}</span>
                <PanelLinks id={id} active={active} panels={extras} />
              </nav>
            );
          })}
        </details>
      </div>
    );
  }
  const section = groups.find((group) => group.panels.includes(active)) ?? groups[0];
  return (
    <div className="character-navigation">
      <nav className="character-sections" aria-label="Character sections">
        {groups.map((group) => (
          <Link key={group.label} to="/characters/$id" params={{ id }} search={{ panel: group.panels[0] }}
            data-selected={section.label === group.label}
            activeOptions={{ exact: true, includeSearch: true }}
            aria-current={section.label === group.label ? "location" : undefined}>
            {group.label}
          </Link>
        ))}
      </nav>
      <nav aria-label={`${section.label} panels`}>
        <PanelLinks id={id} active={active} panels={section.panels} />
      </nav>
    </div>
  );
}

export function CharacterView({ id, panel }: { id: string; panel?: CharacterPanel }) {
  const session = useSession();
  const appearance = useAppearance();
  const [mapDraft, setMapDraft] = useState("");
  const result = useQuery({
    meta: { characterAccess: true },
    queryKey: ["character", id],
    queryFn: () => api<CharacterDetails>(`/api/characters/${encodeURIComponent(id)}`),
    refetchInterval: 10000,
  });
  if (result.isError) return (
    <>
      <p role="alert">{result.error.message}</p>
      {mapDraft && <label>Your route script draft<textarea readOnly value={mapDraft} rows={5} /></label>}
      <Link to="/">Back to roster</Link>
    </>
  );
  if (!result.data) return <p role="status">Loading character…</p>;
  const { character, access } = result.data;
  const owner = access === "owner";
  const csrf = session.data?.csrf_token ?? "";
  const unlocked = !!csrf && !session.data?.user?.locked;
  const canWrite = unlocked && access !== "read" && character.bot_controls === true;
  const active = selectedCharacterPanel(panel, owner);
  const gameplay = { id, csrf, canWrite, character };
  const partyCount = typeof character.party_size === "number" ? character.party_size : undefined;

  function renderPanel() {
    switch (active) {
      case "overview": return <OverviewLayout id={character.id} cards={{
        now: <Fields title="Now" character={character} fields={vitals} />,
        map: <Suspense fallback={<p role="status">Opening live map…</p>}>
          <CharacterMap member={{ ...character, access }} draft={mapDraft} onDraft={setMapDraft} />
        </Suspense>,
        pace: <Fields title="Pace" character={character} fields={pace} />,
        drops: <RecentCharacterEvents id={character.id} kind="drops" />,
        deaths: <RecentCharacterEvents id={character.id} kind="death" />,
        controls: <section className="panel">
          <h2>Controls</h2>
          {typeof character.job_suit_worn === "boolean" && <p>
            {character.job_suit_worn ? "Job suit equipped" : "Job suit not equipped"}
            {typeof character.job_suit_name === "string" && ` · ${character.job_suit_name}`}
          </p>}
          {canWrite && <Gameplay key={id} {...gameplay} variant="overview" />}
          <div className="actions">
            <Link to="/characters/$id" params={{ id }} search={{ panel: "training" }}>Open bot controls</Link>
            <Link to="/characters/$id" params={{ id }} search={{ panel: "players" }}>Nearby players</Link>
          </div>
        </section>,
        supplies: <Fields title="Supplies" character={character} fields={supplies} showGold />,
        training: <Fields title="Training area" character={character} fields={training} />,
        party: <Suspense fallback={<p role="status">Opening party…</p>}>
          <PartyRoster id={id} reportedCount={partyCount} compact />
        </Suspense>,
        stall: <Suspense fallback={<p role="status">Opening stall…</p>}>
          <CharacterStall id={character.id} csrf={csrf} canPublish={owner && unlocked} />
        </Suspense>,
        pets: <PetOverview id={id} />,
        details: <div className="stack">
          <Fields title="Job" character={character} fields={job} />
          <Fields title="Equipment and skills" character={character} fields={equipment} />
        </div>,
        console: <Suspense fallback={<p role="status">Opening console…</p>}>
          <DashboardConsole character={character.id} members={[{ ...character, access }]} />
        </Suspense>,
      }} />;
      case "statistics": return <>
        {unlocked && <MarkButton characters={[character.id]} csrf={csrf} />}
        <Statistics id={character.id} expanded />
        <Link to="/history" search={{ view: "gold", character: character.id }}>View character gold history</Link>
      </>;
      case "map": return <CharacterMap member={{ ...character, access }} draft={mapDraft} onDraft={setMapDraft} />;
      case "inventory": return <CharacterInventory id={id} bag={character.inventory}
        receivedAt={character.received_at} canSort={canWrite && character.online && character.sort_controls === true} />;
      case "chat": return <GameChat character={id} />;
      case "training": return <>
        <Fields title="Training area" character={character} fields={training} />
        <Gameplay {...gameplay} variant="training" />
      </>;
      case "protection": return <SavedProtection id={id} expanded />;
      case "party": return <>
        <PartyRoster id={id} reportedCount={partyCount} />
        {canWrite && <Gameplay key={id} {...gameplay} variant="party" />}
      </>;
      case "players": return <Gameplay {...gameplay} variant="players" />;
      case "guild": return <GuildRoster id={id} name={typeof character.guild === "string" ? character.guild : undefined} />;
      case "academy": return <AcademyRoster id={id} />;
      case "guild-storage": return <GuildStorage character={id} />;
      case "sharing": return <>
        {unlocked && <section className="panel">
          <h2>Share with a friend</h2>
          <GrantForm scope="character" targets={[character]} csrf={csrf} fromRoster />
        </section>}
        <fieldset className="character-link-controls" disabled={!unlocked}>
          <CharacterLinks id={id} csrf={csrf} />
        </fieldset>
      </>;
      case "stall": return <CharacterStall id={character.id} csrf={csrf} canPublish={owner && unlocked} />;
      case "trade": return <CharacterTrade {...gameplay} />;
      case "masteries": return <Fields title="Equipment and skills" character={character} fields={equipment} />;
    }
  }

  return (
    <>
      <Link to="/" className="back">← Back to roster</Link>
      <div className="character-heading">
        <div>
          <p className="eyebrow">{character.server}{character.role && ` · ${character.role}`}</p>
          <h1>{character.name}</h1>
          <p>
            Level {character.level} · <span className={character.online ? "online" : "stale"}>
              {character.online ? "Online" : "Stale"}
            </span> · Last report {new Date(character.received_at * 1000).toLocaleString()}
          </p>
        </div>
        <div className="character-actions">
          {canWrite && <Gameplay {...gameplay} variant="compact" />}
          {owner && <Link to="/characters/$id" params={{ id }} search={{ panel: "sharing" }}>Share</Link>}
          {access === "read" && <span>Read-only access</span>}
        </div>
      </div>
      <CharacterNavigation id={id} active={active} style={appearance.data?.character_page ?? "full"} owner={owner} />
      {panel && panel !== active && <p role="status">That panel is unavailable for this character.</p>}
      <section aria-label={characterPanels[active]}>
        <Suspense fallback={<p role="status">Opening {characterPanels[active].toLowerCase()}…</p>}>
          {renderPanel()}
        </Suspense>
      </section>
    </>
  );
}
