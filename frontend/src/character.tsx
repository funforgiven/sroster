import { lazy, Suspense, useContext, useState, type ComponentProps } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import {
  Backpack, Bell, BookOpen, Bot, Building2, ChartNoAxesCombined, Coins, Crosshair, Filter,
  FlaskConical, GraduationCap, LayoutDashboard, ListChecks, Map, MessageCircle, Monitor,
  Package, PawPrint, ScrollText, Settings, Share2, Shield, Store, Swords, UserRound, Users, Wallet,
} from "lucide-react";
import { NavigationIcon } from "./components/navigation-icon";
import { api, type Character, type CharacterDetails } from "./lib/api";
import { LiveMeasurementsContext, withLiveMeasurements } from "./lib/live-measurements";
import { PremiumSummary, VipSummary } from "./premium-timer";
import { canPerform, grantAccessLabel, grantPermissionSummary, type GrantPermission } from "./lib/grant-permissions";
import { useAppearance, type CharacterPageStyle, type NavigationIconStyle } from "./lib/appearance";
import {
  canOpenPanel, characterGroups, characterPanels, selectedCharacterPanel, simpleCharacterPanels,
  type CharacterPanel, type CharacterSection,
} from "./lib/character-panels";
import { useSession } from "./lib/session";
import { display, CharacterInventory } from "./measurements";
import { Gameplay } from "./gameplay";
import { SavedProfileSettings } from "./profile-settings";
import { ProfileBackups } from "./profile-backups";
import { CharacterLinks, GrantForm } from "./management";
import { OverviewLayout } from "./overview-layouts";
import { describe, type HistoryEvent } from "./lib/history-events";
import { GuildDonation } from "./guild-donation";
import { GuildInvite } from "./guild-invite";
import { useLocale } from "./lib/locale";

const CharacterMap = lazy(() => import("./map").then((m) => ({ default: m.CharacterMap })));
const CharacterStall = lazy(() => import("./character-stall"));
const CharacterTrade = lazy(() => import("./character-trade"));
const CharacterTown = lazy(() => import("./character-town"));
const CharacterPickFilter = lazy(() => import("./character-pick-filter"));
const CharacterParty = lazy(() => import("./character-party"));
const CharacterTraining = lazy(() => import("./character-training"));
const CharacterAlchemy = lazy(() => import("./character-alchemy"));
const CharacterMasteries = lazy(() => import("./character-masteries"));
const CharacterQuests = lazy(() => import("./character-activity").then((m) => ({ default: m.CharacterQuests })));
const CharacterPets = lazy(() => import("./character-activity").then((m) => ({ default: m.CharacterPets })));
const CharacterGold = lazy(() => import("./daily-summary").then((m) => ({ default: m.CharacterGold })));
const CharacterStatistics = lazy(() => import("./character-statistics"));
const GuildStorage = lazy(() => import("./guild-storage"));
const GameChat = lazy(() => import("./chat"));
const DashboardConsole = lazy(() => import("./dashboard-console"));
const PartyRoster = lazy(() => import("./social").then((m) => ({ default: m.PartyRoster })));
const PlayersRoster = lazy(() => import("./social").then((m) => ({ default: m.PlayersRoster })));
const GuildRoster = lazy(() => import("./social").then((m) => ({ default: m.GuildRoster })));
const CharacterAcademy = lazy(() => import("./character-academy"));

const job = { job_type: "Type", job_name: "Nickname", job_level: "Level", job_xp: "EXP", job_max_xp: "Next level" };
const equipment = {
  weapon: "Weapon", shield: "Shield", durability: "Lowest durability", masteries: "Masteries", buffs: "Active buffs",
};
const training = {
  profile: "Profile", zone: "Zone", x: "X", y: "Y", camp: "Camp",
  radius: "Radius", pick_radius: "Pickup radius", party_size: "Party size", mobs: "Nearby monsters",
};
const supplies = { gold: "Gold", bank_gold: "Storage gold", free_slots: "Free slots", potions: "Potions", scrolls: "Scrolls" };

type IconProps = ComponentProps<typeof NavigationIcon>;
const sectionIcons = {
  Monitor: { icon: Monitor, tone: "sky" },
  Bot: { icon: Bot, tone: "mint" },
  Social: { icon: Users, tone: "lilac" },
  Economy: { icon: Wallet, tone: "gold" },
} satisfies Record<CharacterSection, IconProps>;
const panelIcons = {
  overview: { icon: LayoutDashboard, tone: "sky" },
  statistics: { icon: ChartNoAxesCombined, tone: "sky" },
  map: { icon: Map, tone: "sky" },
  inventory: { icon: Backpack, tone: "gold" },
  chat: { icon: MessageCircle, tone: "lilac" },
  training: { icon: Crosshair },
  attack: { icon: Swords },
  protection: { icon: Shield },
  town: { icon: Store },
  "pick-filter": { icon: Filter },
  conditions: { icon: ListChecks },
  "auto-configure": { icon: Settings },
  notifications: { icon: Bell },
  party: { icon: Users, tone: "lilac" },
  "union-party": { icon: Users, tone: "lilac" },
  players: { icon: UserRound, tone: "lilac" },
  guild: { icon: Building2, tone: "lilac" },
  academy: { icon: GraduationCap, tone: "lilac" },
  "guild-storage": { icon: Package, tone: "gold" },
  sharing: { icon: Share2, tone: "lilac" },
  stall: { icon: Store, tone: "gold" },
  trade: { icon: Coins, tone: "gold" },
  alchemy: { icon: FlaskConical, tone: "gold" },
  masteries: { icon: BookOpen, tone: "gold" },
  quest: { icon: ScrollText, tone: "gold" },
  pet: { icon: PawPrint, tone: "gold" },
} satisfies Record<CharacterPanel, IconProps>;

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
    <h2 className="card-label">{drops ? "Last drops" : "Last deaths"}</h2>
    {result.error ? <p role="alert">{result.error.message}</p>
      : !events ? <p role="status">Loading recent events…</p>
      : events.length ? <ul className="divided-list">{events.slice(0, 5).map((event) => {
        const at = new Date(event.at * 1000);
        return <li key={event.id}>
          <time dateTime={at.toISOString()}>{at.toLocaleString()}</time>
          {drops && ` · ${event.label ?? describe(event)}`}
        </li>;
      })}</ul> : <p>No {drops ? "drops" : "deaths"} recorded in the last 24 hours.</p>}
  </section>;
}

function Fields({ title, character, fields, showGold = false }: {
  title: string; character: Character; fields: Record<string, string>; showGold?: boolean;
}) {
  return (
    <section className="panel">
      <h2 className="card-label">{title}</h2>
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
      <NavigationIcon {...panelIcons[panel]} />
      {characterPanels[panel]}
    </Link>
  ));
}

function CharacterNavigation({ id, active, style, iconStyle, owner }: {
  id: string; active: CharacterPanel; style: CharacterPageStyle;
  iconStyle: NavigationIconStyle; owner: boolean;
}) {
  const allowed = (panel: CharacterPanel) => canOpenPanel(panel, owner);
  const groups = characterGroups.map((group) => ({ ...group, panels: group.panels.filter(allowed) }));
  if (style === "simple") {
    const direct = simpleCharacterPanels(active, owner);
    return (
      <div className="character-navigation" data-icon-style={iconStyle}>
        <nav aria-label="Character panels">
          <PanelLinks id={id} active={active} panels={direct} />
        </nav>
        <details key={`${id}:${active}`} className="character-more" onKeyDown={(event) => {
          if (event.key !== "Escape" || !event.currentTarget.open) return;
          event.preventDefault();
          event.currentTarget.open = false;
          event.currentTarget.querySelector("summary")?.focus();
        }}>
          <summary>More character panels</summary>
          {groups.map((group) => {
            const extras = group.panels.filter((panel) => !direct.includes(panel));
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
    <div className="character-navigation" data-icon-style={iconStyle}>
      <nav className="character-sections segmented" aria-label="Character sections">
        {groups.map((group) => (
          <Link key={group.label} to="/characters/$id" params={{ id }} search={{ panel: group.panels[0] }}
            data-selected={section.label === group.label}
            activeOptions={{ exact: true, includeSearch: true }}
            aria-current={section.label === group.label ? "location" : undefined}>
            <NavigationIcon {...sectionIcons[group.label]} />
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
  const measurements = useContext(LiveMeasurementsContext);
  const appearance = useAppearance();
  const locale = useLocale();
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
  const { access } = result.data;
  const character = withLiveMeasurements(result.data.character, measurements.get(Number(id)));
  const owner = access === "owner";
  const csrf = session.data?.csrf_token ?? "";
  const unlocked = !!csrf && !session.data?.user?.locked;
  const member = { ...character, access };
  const canWrite = (permission: GrantPermission) => unlocked && character.bot_controls === true && canPerform(member, permission);
  const canOperate = canWrite("run_bot");
  const canUseItems = canWrite("use_items");
  const canEditPickRules = unlocked && canPerform(member, "pick_filter");
  const active = selectedCharacterPanel(panel, owner);
  const gameplay = (permission: GrantPermission) => ({ id, csrf, character, canWrite: canWrite(permission) });
  const partyCount = typeof character.party_size === "number" ? character.party_size : undefined;

  function renderPanel() {
    switch (active) {
      case "overview": return <OverviewLayout character={character} cards={{
        map: <Suspense fallback={<p role="status">Opening live map…</p>}>
          <CharacterMap member={member} draft={mapDraft} onDraft={setMapDraft} />
        </Suspense>,
        drops: <RecentCharacterEvents id={character.id} kind="drops" />,
        deaths: <RecentCharacterEvents id={character.id} kind="death" />,
        controls: <section className="panel">
          <h2 className="card-label">Controls</h2>
          {typeof character.job_suit_worn === "boolean" && <p>
            {character.job_suit_worn ? "Job suit equipped" : "Job suit not equipped"}
            {typeof character.job_suit_name === "string" && ` · ${character.job_suit_name}`}
          </p>}
          {(canOperate || canUseItems) && <Gameplay key={id} {...gameplay("run_bot")} canUseItems={canUseItems} variant="overview" />}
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
          <CharacterStall {...gameplay("economy_settings")} canPublish={owner && unlocked} compact />
        </Suspense>,
        pets: <Suspense fallback={<p role="status">Opening pets…</p>}>
          <CharacterPets key={id} id={id} compact />
        </Suspense>,
        details: <div className="stack">
          {character.premium && <PremiumSummary premium={character.premium} />}
          {character.vip && <VipSummary vip={character.vip} />}
          <Fields title="Job" character={character} fields={job} />
          <Fields title="Equipment and skills" character={character} fields={equipment} />
        </div>,
        console: <Suspense fallback={<p role="status">Opening console…</p>}>
          <DashboardConsole character={character.id} members={[member]} />
        </Suspense>,
      }} />;
      case "statistics": return <CharacterStatistics key={character.id} character={character} access={access} csrf={csrf} unlocked={unlocked} />;
      case "map": return <CharacterMap member={member} draft={mapDraft} onDraft={setMapDraft} />;
      case "inventory": return <CharacterInventory key={id} {...gameplay("use_items")}
        canEditExchange={canWrite("other_settings")} canEditPickRules={canEditPickRules} />;
      case "chat": return <GameChat character={id} />;
      case "training": return <CharacterTraining key={`${id}:${canWrite("training_area")}`} {...gameplay("training_area")}>
        <Fields title="Active training area" character={character} fields={training} />
        <Gameplay {...gameplay("training_area")} canOperate={canOperate} variant="training" />
      </CharacterTraining>;
      case "attack": case "protection": return <SavedProfileSettings key={`${active}:${id}:${canWrite(active)}`}
        {...gameplay(active)} panel={active} expanded />;
      case "town": return <CharacterTown key={`${id}:${canWrite("town")}`} {...gameplay("town")} />;
      case "pick-filter": return <CharacterPickFilter key={id} {...gameplay("pick_filter")}
        canEditRules={canEditPickRules} canEditGold={canWrite("town")} />;
      case "conditions": return <div className="stack">
        <SavedProfileSettings key={`${id}:${canWrite("conditions")}`} {...gameplay("conditions")} panel="training" section="Conditions" />
      </div>;
      case "auto-configure": return <div className="stack">
        <div className="columns">
          <Gameplay key={`profile:${id}:${canOperate}`} {...gameplay("run_bot")} variant="profile" />
          <ProfileBackups key={`backups:${id}:${canWrite("other_settings")}`} {...gameplay("other_settings")} />
        </div>
        <SavedProfileSettings key={`options:${id}:${canWrite("other_settings")}`} {...gameplay("other_settings")} panel="auto_configure" section="Options" />
      </div>;
      case "notifications": return <div className="stack">
        <p className="muted">Manage phBot notifications and local logs for this profile. For Sroster delivery, open <Link to="/alerts">Alerts</Link>.</p>
        <SavedProfileSettings key={`${id}:${canWrite("notifications")}`} {...gameplay("notifications")} panel="bot_notifications" expanded />
      </div>;
      case "party": return <CharacterParty key={`${id}:${canWrite("social")}`} {...gameplay("social")} reportedCount={partyCount} />;
      case "union-party": return <SavedProfileSettings key={`${id}:${canWrite("social")}`} {...gameplay("social")}
        panel="party" section="Union party" />;
      case "players": return <div className="workspace-main-side">
        <PlayersRoster key={id} id={id} />
        <div className="stack">
          <Gameplay {...gameplay("run_bot")} variant="players" />
          <SavedProfileSettings key={`${id}:${canWrite("attack")}`} {...gameplay("attack")} panel="trace" section="Options" />
          {canWrite("social") && <GuildInvite key={`invite:${id}`} id={id} csrf={csrf} character={character} />}
        </div>
      </div>;
      case "guild": return <div className="stack">
        <GuildRoster key={`${id}:${character.guild ?? ""}`} id={id} name={typeof character.guild === "string" ? character.guild : undefined}
          canInvite={character.online ? character.guild_can_invite : undefined} />
        {canWrite("social") && (
          <div className={canUseItems ? "columns" : "stack"}>
            <GuildInvite key={`invite:${id}`} id={id} csrf={csrf} character={character} />
            {canUseItems && <GuildDonation key={`donation:${id}`} id={id} csrf={csrf} character={character} />}
          </div>
        )}
        <h2 className="card-label">Guild invitations</h2>
        <SavedProfileSettings key={`${id}:${canWrite("social")}`} {...gameplay("social")} panel="guild" section="Invitations" />
      </div>;
      case "academy": return <CharacterAcademy key={`${id}:${canWrite("social")}`} {...gameplay("social")} />;
      case "guild-storage": return <GuildStorage character={id} />;
      case "sharing": return <>
        {unlocked && <GrantForm scope="character" targets={[character]} csrf={csrf} fromRoster />}
        <fieldset className="character-link-controls" disabled={!unlocked}>
          <CharacterLinks id={id} csrf={csrf} />
        </fieldset>
      </>;
      case "stall": return <CharacterStall key={`${id}:${canWrite("economy_settings")}`} {...gameplay("economy_settings")} canPublish={owner && unlocked} />;
      case "trade": return <CharacterTrade {...gameplay("economy_settings")} canOperateTrade={canUseItems} />;
      case "alchemy": return <CharacterAlchemy key={`${id}:${canUseItems}`} {...gameplay("use_items")} />;
      case "quest": return <CharacterQuests key={`${id}:${canWrite("economy_settings")}`} {...gameplay("economy_settings")} />;
      case "pet": return <CharacterPets key={`${id}:${canWrite("other_settings")}`} {...gameplay("other_settings")} />;
      case "masteries": return <CharacterMasteries key={`${id}:${canWrite("economy_settings")}`} {...gameplay("economy_settings")} />;
    }
  }

  return (
    <>
      <Link to="/" className="back">← Back to roster</Link>
      <div className="panel character-heading">
        <div className="character-identity">
          <span className="character-avatar" data-online={character.online || undefined} aria-hidden="true">
            {character.name.slice(0, 1).toUpperCase()}
          </span>
          <div>
            <div className="character-title">
              <h1>{character.name}</h1>
              <span className="badge">Level {character.level}</span>
              <span className="badge" data-tone={character.online ? "ok" : "warn"} data-dot>
                {character.online ? "Online" : "Stale"}
              </span>
              {access === "read" && <span className="badge" title={grantPermissionSummary(locale, character.permissions)}>
                {grantAccessLabel(locale, access, character.permissions)}
              </span>}
            </div>
            <p className="character-meta">
              {character.server}{character.role && ` · ${character.role}`}
              {" · "}Last report {new Date(character.received_at * 1000).toLocaleString()}
            </p>
          </div>
        </div>
        <div className="character-actions">
          {canOperate && <Gameplay {...gameplay("run_bot")} variant="compact" />}
          {owner && <Link to="/characters/$id" params={{ id }} search={{ panel: "sharing" }}>Share</Link>}
        </div>
      </div>
      <CharacterNavigation id={id} active={active} owner={owner}
        style={appearance.data?.character_page ?? "full"}
        iconStyle={appearance.data?.icon_style ?? "standard"} />
      {panel && panel !== active && <p role="status">That panel is unavailable for this character.</p>}
      <section aria-label={characterPanels[active]} className="stack">
        <Suspense fallback={<p role="status">Opening {characterPanels[active].toLowerCase()}…</p>}>
          {renderPanel()}
        </Suspense>
        {active !== "overview" && (
          <Suspense fallback={null}>
            <DashboardConsole character={character.id} members={[member]} />
          </Suspense>
        )}
      </section>
    </>
  );
}
