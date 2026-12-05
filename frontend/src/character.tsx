import { lazy, Suspense, useContext, useState, type ComponentProps } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import {
  Backpack, Bell, BookOpen, Bot, Building2, ChartNoAxesCombined, Coins, Crosshair, Filter,
  FlaskConical, GraduationCap, LayoutDashboard, ListChecks, Map, MessageCircle, Monitor,
  Package, PawPrint, ScrollText, Settings, Share2, Shield, Store, Swords, UserRound, Users, Wallet,
} from "lucide-react";
import { NavigationIcon } from "./components/navigation-icon";
import { api, readableQueryData, type Character, type CharacterDetails } from "./lib/api";
import { characterPresence } from "./lib/character-presence";
import { LiveMeasurementsContext, withLiveMeasurements } from "./lib/live-measurements";
import { useLiveView } from "./lib/live-views";
import { PremiumSummary, VipSummary } from "./premium-timer";
import { canPerform, grantAccessLabel, grantPermissionSummary, type GrantPermission } from "./lib/grant-permissions";
import { useAppearance, type CharacterPageStyle, type NavigationIconStyle } from "./lib/appearance";
import {
  canOpenPanel, characterGroups, selectedCharacterPanel, simpleCharacterPanels,
  type CharacterPanel, type CharacterSection,
} from "./lib/character-panels";
import { useSession } from "./lib/session";
import type { MapScriptDraft } from "./lib/route-draft";
import { display, CharacterInventory, ReportedBuffs } from "./measurements";
import { Gameplay } from "./gameplay";
import { CharacterProfileTabs, SavedProfileSettings } from "./profile-settings";
import { ProfileBackups } from "./profile-backups";
import { ProfileSwitch } from "./profile-switch";
import { CharacterLinks, GrantForm } from "./management";
import { OverviewLayout } from "./overview-layouts";
import { describe, type HistoryEvent } from "./lib/history-events";
import { GuildDonation } from "./guild-donation";
import { GuildInvite } from "./guild-invite";
import { useCopy, useLocale } from "./lib/locale";
import { characterCopy, jobSuitStatusLabel } from "./lib/character-copy";
import { equipmentHandValue } from "./lib/equipment-slot-copy";
import { shellCopy } from "./lib/shell-copy";
import { RequestErrorText } from "./request-error-text";

const CharacterMap = lazy(() => import("./map").then((m) => ({ default: m.CharacterMap })));
const CharacterStall = lazy(() => import("./character-stall"));
const CharacterTrade = lazy(() => import("./character-trade"));
const CharacterTown = lazy(() => import("./character-town"));
const CharacterPickFilter = lazy(() => import("./character-pick-filter"));
const CharacterParty = lazy(() => import("./character-party"));
const CharacterTraining = lazy(() => import("./character-training"));
const StandaloneConditions = lazy(() => import("./standalone-conditions").then((m) => ({ default: m.StandaloneConditions })));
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

const job = { job_type: "type", job_name: "nickname", job_level: "level", job_xp: "experience", job_max_xp: "nextLevel" } as const;
const equipment = {
  weapon: "weapon", shield: "shield", durability: "lowestDurability", masteries: "masteries", buffs: "activeBuffs",
} as const;
const training = {
  profile: "profile", zone: "zone", x: "X", y: "Y", camp: "camp",
  radius: "radius", pick_radius: "pickupRadius", party_size: "partySize", mobs: "nearbyMonsters",
} as const;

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

type RecentEvents = { drops: HistoryEvent[]; deaths: HistoryEvent[] };

function RecentCharacterEvents({ id, kind }: { id: number; kind: keyof RecentEvents }) {
  const locale = useLocale();
  const t = useCopy(characterCopy);
  const drops = kind === "drops";
  const queryKey = ["overview-events", id];
  const streaming = useLiveView({ topic: "recent_events", character: id }, queryKey, true);
  const result = useQuery({
    queryKey, meta: { characterAccess: true },
    queryFn: ({ signal }) => api<RecentEvents>(`/api/characters/${id}/recent-events`, { signal }),
    refetchInterval: streaming ? false : 15000,
    refetchOnWindowFocus: !streaming,
  });
  const events = readableQueryData(result)?.[kind];
  return <section className="panel">
    <h2 className="card-label">{t(drops ? "recentDrops" : "recentDeaths")}</h2>
    {!events && result.error ? <p role="alert"><RequestErrorText error={result.error} /></p>
      : !events ? <p role="status">{t("recentLoading")}</p>
      : events.length ? <ul className="divided-list">{events.map((event) => {
        const at = new Date(event.at * 1000);
        return <li key={event.id}>
          <time dateTime={at.toISOString()}>{at.toLocaleString(locale)}</time>
          {drops && ` · ${event.label ?? describe(event, locale)}`}
        </li>;
      })}</ul> : <p>{t(drops ? "dropsEmpty" : "deathsEmpty")}</p>}
  </section>;
}

function Fields({ title, character, fields }: {
  title: string; character: Character; fields: Record<string, keyof typeof characterCopy | "X" | "Y">;
}) {
  const t = useCopy(characterCopy);
  const locale = useLocale();
  return (
    <section className="panel">
      <h2 className="card-label">{title}</h2>
      <dl>
        {Object.entries(fields).map(([field, label]) => {
          if (field === "buffs") return <ReportedBuffs key={field} character={character} />;
          const value = field === "weapon" || field === "shield"
            ? equipmentHandValue(character[field], locale) : display(character[field], locale);
          return <div key={field}><dt>{label === "X" || label === "Y" ? label : t(label)}</dt><dd>{value}</dd></div>;
        })}
      </dl>
    </section>
  );
}

function Supplies({ character }: { character: Character }) {
  const t = useCopy(characterCopy);
  const locale = useLocale();
  const rows = [
    ["hpPotions", character.potions?.hp],
    ["mpPotions", character.potions?.mp],
    ["vigorPotions", character.potions?.vigor],
    ["returnScrolls", character.scrolls],
    ["freeSlots", character.free_slots],
    ["lowestDurability", character.durability],
    ["gold", character.gold],
    ["storageGold", character.bank_gold],
  ] as const;

  return <section className="panel">
    <h2 className="card-label">{t("supplies")}</h2>
    <dl>
      {rows.map(([label, value]) => <div key={label}><dt>{t(label)}</dt><dd>{display(value, locale)}</dd></div>)}
      <Suspense fallback={null}><CharacterGold id={character.id} /></Suspense>
    </dl>
  </section>;
}

function PanelLinks({ id, active, panels }: { id: string; active: CharacterPanel; panels: readonly CharacterPanel[] }) {
  const t = useCopy(characterCopy);
  return panels.map((panel) => (
    <Link key={panel} to="/characters/$id" params={{ id }} search={{ panel }}
      activeOptions={{ exact: true, includeSearch: true }}
      aria-current={active === panel ? "page" : undefined}>
      <NavigationIcon {...panelIcons[panel]} />
      {t(panel)}
    </Link>
  ));
}

function CharacterNavigation({ id, active, style, iconStyle, owner }: {
  id: string; active: CharacterPanel; style: CharacterPageStyle;
  iconStyle: NavigationIconStyle; owner: boolean;
}) {
  const t = useCopy(characterCopy);
  const allowed = (panel: CharacterPanel) => canOpenPanel(panel, owner);
  const groups = characterGroups.map((group) => ({ ...group, panels: group.panels.filter(allowed) }));
  if (style === "simple") {
    const direct = simpleCharacterPanels(active, owner);
    return (
      <div className="character-navigation" data-icon-style={iconStyle}>
        <nav aria-label={t("panels")}>
          <PanelLinks id={id} active={active} panels={direct} />
        </nav>
        <details key={`${id}:${active}`} className="character-more" onKeyDown={(event) => {
          if (event.key !== "Escape" || !event.currentTarget.open) return;
          event.preventDefault();
          event.currentTarget.open = false;
          event.currentTarget.querySelector("summary")?.focus();
        }}>
          <summary>{t("morePanels")}</summary>
          {groups.map((group) => {
            const extras = group.panels.filter((panel) => !direct.includes(panel));
            return extras.length > 0 && (
              <nav key={group.label} aria-label={t(group.label)}>
                <span>{t(group.label)}</span>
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
      <nav className="character-sections segmented" aria-label={t("sections")}>
        {groups.map((group) => (
          <Link key={group.label} to="/characters/$id" params={{ id }} search={{ panel: group.panels[0] }}
            data-selected={section.label === group.label}
            activeOptions={{ exact: true, includeSearch: true }}
            aria-current={section.label === group.label ? "location" : undefined}>
            <NavigationIcon {...sectionIcons[group.label]} />
            {t(group.label)}
          </Link>
        ))}
      </nav>
      <nav aria-label={t("sectionPanels", { section: t(section.label) })}>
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
  const t = useCopy(characterCopy);
  const shell = useCopy(shellCopy);
  const [mapDraft, setMapDraft] = useState<MapScriptDraft>({ applied: "" });
  const draftText = mapDraft.pasted || mapDraft.applied;
  function updateMapDraft(change: Partial<MapScriptDraft>) {
    setMapDraft((previous) => ({ ...previous, ...change }));
  }
  const scope = session.data?.cache_scope ?? null;
  const queryKey = ["character", id, scope];
  const streaming = useLiveView({ topic: "character", character: Number(id) }, queryKey, scope !== null);
  const result = useQuery({
    meta: { characterAccess: true, liveCharacter: streaming },
    queryKey,
    queryFn: ({ signal }) => api<CharacterDetails>(`/api/characters/${encodeURIComponent(id)}`, { signal, cacheScope: scope }),
    enabled: scope !== null,
    refetchInterval: streaming ? false : 10000,
    refetchOnWindowFocus: !streaming,
  });
  const details = readableQueryData(result);
  if (!details && result.isError) return (
    <>
      <p role="alert"><RequestErrorText error={result.error} /></p>
      {draftText && <label>{t("draft")}<textarea readOnly value={draftText} rows={5} /></label>}
      <Link to="/">{shell("backToRoster")}</Link>
    </>
  );
  if (!details) return <p role="status">{t("loading")}</p>;
  const { access, character: report } = details;
  const character = withLiveMeasurements(report, measurements.get(Number(id)));
  const presence = characterPresence(character);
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
  const jobSuitStatus = jobSuitStatusLabel(character.job_suit_worn, character.job_suit_name, locale);

  function renderPanel() {
    switch (active) {
      case "overview": return <OverviewLayout character={character} cards={{
        map: <Suspense fallback={<p role="status">{t("loadingMap")}</p>}>
          <CharacterMap member={member} draft={mapDraft} onDraft={updateMapDraft} />
        </Suspense>,
        drops: <RecentCharacterEvents id={character.id} kind="drops" />,
        deaths: <RecentCharacterEvents id={character.id} kind="deaths" />,
        controls: <section className="panel">
          <div className="overview-controls-heading">
            <h2 className="card-label">{t("controls")}</h2>
            <small className="overview-job-suit-status" title={jobSuitStatus}>{jobSuitStatus}</small>
          </div>
          {(canOperate || canUseItems) && <Gameplay key={id} {...gameplay("run_bot")} canUseItems={canUseItems} variant="overview" />}
          <div className="actions">
            <Link to="/characters/$id" params={{ id }} search={{ panel: "training" }}>{t("openBot")}</Link>
            <Link to="/characters/$id" params={{ id }} search={{ panel: "players" }}>{t("nearbyPlayers")}</Link>
          </div>
        </section>,
        supplies: <Supplies character={character} />,
        training: <Fields title={t("training")} character={character} fields={training} />,
        party: <Suspense fallback={<p role="status">{t("loadingPanel", { panel: t("party") })}</p>}>
          <PartyRoster character={character} reportedCount={partyCount} compact />
        </Suspense>,
        stall: <Suspense fallback={<p role="status">{t("loadingPanel", { panel: t("stall") })}</p>}>
          <CharacterStall {...gameplay("economy_settings")} canPublish={owner && unlocked} compact />
        </Suspense>,
        pets: <Suspense fallback={<p role="status">{t("loadingPanel", { panel: t("pet") })}</p>}>
          <CharacterPets key={id} id={id} compact />
        </Suspense>,
        details: <div className="stack">
          {character.premium && <PremiumSummary premium={character.premium} />}
          {character.vip && <VipSummary vip={character.vip} />}
          <Fields title={t("job")} character={character} fields={job} />
          <Fields title={t("equipment")} character={character} fields={equipment} />
        </div>,
        console: <Suspense fallback={<p role="status">{t("loadingPanel", { panel: t("console") })}</p>}>
          <DashboardConsole character={character.id} members={[member]} />
        </Suspense>,
      }} />;
      case "statistics": return <CharacterStatistics key={character.id} character={character} access={access} csrf={csrf} unlocked={unlocked} />;
      case "map": return <CharacterMap member={member} draft={mapDraft} onDraft={updateMapDraft} />;
      case "inventory": return <CharacterInventory key={id} {...gameplay("use_items")}
        character={report}
        canEditExchange={canWrite("other_settings")} canEditPickRules={canEditPickRules} />;
      case "chat": return <GameChat character={id} />;
      case "training": return <CharacterTraining key={`${id}:${canWrite("training_area")}`} {...gameplay("training_area")}>
        <Fields title={t("activeTraining")} character={character} fields={training} />
        <Gameplay {...gameplay("training_area")} canOperate={canOperate} variant="training" />
      </CharacterTraining>;
      case "attack": case "protection": return <CharacterProfileTabs key={`${active}:${id}:${canWrite(active)}`}
        {...gameplay(active)} panel={active} />;
      case "town": return <CharacterTown key={`${id}:${canWrite("town")}`} {...gameplay("town")} />;
      case "pick-filter": return <CharacterPickFilter key={id} {...gameplay("pick_filter")}
        canEditRules={canEditPickRules} canEditGold={canWrite("town")} />;
      case "conditions": return <StandaloneConditions key={`${id}:${canWrite("conditions")}`} {...gameplay("conditions")} canRun={canOperate} />;
      case "auto-configure": return <div className="stack">
        <div className="columns">
          <ProfileSwitch key={`profile:${id}:${canOperate}`} {...gameplay("run_bot")} />
          <ProfileBackups key={`backups:${id}:${canWrite("other_settings")}`} {...gameplay("other_settings")} />
        </div>
        <SavedProfileSettings key={`options:${id}:${canWrite("other_settings")}`} {...gameplay("other_settings")} panel="auto_configure" section="Options" />
      </div>;
      case "notifications": return <div className="stack">
        <p className="muted">{t("notificationHelp")} <Link to="/alerts">{t("notificationLink")}</Link></p>
        <CharacterProfileTabs key={`${id}:${canWrite("notifications")}`} {...gameplay("notifications")} panel="bot_notifications" />
      </div>;
      case "party": {
        const social = gameplay("social");
        const attack = canWrite("attack");
        return <CharacterParty key={`${id}:${social.canWrite}:${attack}`} {...social}
          canEditAttack={attack} reportedCount={partyCount} />;
      }
      case "union-party": return <SavedProfileSettings key={`${id}:${canWrite("social")}`} {...gameplay("social")}
        panel="party" section="Union party" />;
      case "players": return <div className="workspace-main-side">
        <PlayersRoster key={id} id={id} />
        <div className="stack">
          <Gameplay key={`trace:${id}`} {...gameplay("run_bot")} variant="players" />
          <SavedProfileSettings key={`${id}:${canWrite("attack")}`} {...gameplay("attack")} panel="trace" section="Options" />
          {canWrite("social") && <GuildInvite key={`invite:${id}`} id={id} csrf={csrf} character={character} />}
        </div>
      </div>;
      case "guild": return <div className="stack">
        <GuildRoster key={`${id}:${character.guild ?? ""}`} id={id} reporter={character.name} name={typeof character.guild === "string" ? character.guild : undefined}
          canInvite={character.online ? character.guild_can_invite : undefined} />
        {canWrite("social") && (
          <div className={canUseItems ? "columns" : "stack"}>
            <GuildInvite key={`invite:${id}`} id={id} csrf={csrf} character={character} />
            {canUseItems && <GuildDonation key={`donation:${id}`} id={id} csrf={csrf} character={character} />}
          </div>
        )}
        <h2 className="card-label">{t("guildInvitations")}</h2>
        <SavedProfileSettings key={`${id}:${canWrite("social")}`} {...gameplay("social")} panel="guild" section="Invitations" />
      </div>;
      case "academy": return <CharacterAcademy key={`${id}:${canWrite("social")}`} {...gameplay("social")} />;
      case "guild-storage": return <GuildStorage character={id} />;
      case "sharing": return <div className={unlocked ? "columns" : "stack"}>
        {unlocked && <GrantForm scope="character" targets={[character]} csrf={csrf} fromRoster />}
        <fieldset className="character-link-controls" disabled={!unlocked}>
          <CharacterLinks key={id} id={id} csrf={csrf} />
        </fieldset>
      </div>;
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
      <Link to="/" className="back"><span aria-hidden="true">← </span>{shell("backToRoster")}</Link>
      <div className="panel character-heading">
        <div className="character-identity">
          <span className="character-avatar" data-online={character.online || undefined} aria-hidden="true">
            {character.name.slice(0, 1).toUpperCase()}
          </span>
          <div>
            <div className="character-title">
              <h1>{character.name}</h1>
              <span className="badge">{t("levelBadge", { level: character.level.toLocaleString(locale) })}</span>
              <span className="badge" data-tone={character.online ? "ok" : "warn"} data-dot>
                {presence === "stale" ? t("stale") : shell(presence)}
              </span>
              {access === "read" && <span className="badge" title={grantPermissionSummary(locale, character.permissions)}>
                {grantAccessLabel(locale, access, character.permissions)}
              </span>}
            </div>
            <p className="character-meta">
              {character.server}{character.role && ` · ${character.role}`}
            </p>
          </div>
        </div>
        <div className="character-actions">
          {(canOperate || owner) && <Gameplay key={id} {...gameplay("run_bot")} variant="compact"
            ownerActions={owner ? { unlocked } : undefined} />}
          {owner && <Link to="/characters/$id" params={{ id }} search={{ panel: "sharing" }}>{t("share")}</Link>}
        </div>
      </div>
      <CharacterNavigation id={id} active={active} owner={owner}
        style={appearance.data?.character_page ?? "full"}
        iconStyle={appearance.data?.icon_style ?? "standard"} />
      {panel && panel !== active && <p role="status">{t("panelUnavailable")}</p>}
      <section aria-label={t(active)} className="stack">
        <Suspense fallback={<p role="status">{t("loadingPanel", { panel: t(active) })}</p>}>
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
