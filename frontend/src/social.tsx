import { useEffect, useId, useMemo, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Dialog } from "@base-ui/react/dialog";
import { Menu } from "@base-ui/react/menu";
import { ChevronRight } from "lucide-react";
import { Button } from "./components/ui/button";
import { api, readableQueryData, type Character } from "./lib/api";
import type { PartyMember } from "./lib/live-measurements";
import { useSession } from "./lib/session";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale, type Locale } from "./lib/locale";
import { academyRoleCopy, guildAuthorityCopy, partyVitalPercent, socialCopy, socialNumber } from "./lib/social-copy";
import { taxiObservationAge, taxiTimeLabel } from "./lib/taxi-time";
import { RequestErrorText } from "./request-error-text";

type Member = { name: string; level: number | null };
type Position = { region: number | null; x: number; y: number; estimated?: boolean };
type SocialLabel = keyof typeof socialCopy;
type SocialText = ReturnType<typeof useCopy<SocialLabel>>;
type GuildRole = "master" | "staff" | "member";
const guildRoles = { master: "guildMaster", staff: "guildStaff", member: "member" } as const satisfies Record<GuildRole, SocialLabel>;
type GuildMember = Member & {
  role?: GuildRole;
  online: boolean | null;
  region: number | null;
  zone?: string;
  donated_gp: number | null;
  authority: number | null;
  authorities?: Record<(typeof guildAuthorities)[number], boolean>;
};
const guildAuthorities = ["join", "withdraw", "union", "storage", "notice"] as const;
type UnionGuild = Member & { count: number | null; master: string | null };
type AcademyRole = "guardian" | "assistant" | "apprentice";
type AcademyMember = Member & { online: boolean | null; member_type: number | null; role?: AcademyRole };
type AcademyNotice = { title: string; body: string };
type PlayerGear = Member & { model: number | null; degree: number | null; plus: number | null };
type NearbyPlayer = Member & { guild: string | null; position: Position | null; gear: PlayerGear[] | null };
type NearbyPlayers = { source: "nearby" | "party" | "spawns"; rows: NearbyPlayer[] };
type TaxiPassenger = Member & { remaining: number | null; party: boolean | null; exchanging: boolean | null; dead: boolean | null };
type SocialObservationTime = {
  at: number | null;
  received_at: number | null;
  now: number;
  fresh: boolean;
};
type PartyFrame = SocialObservationTime & { party_live?: true; observations: { party: PartyMember[] | null } | null };
type TaxiFrame = SocialObservationTime & { taxi_live?: true; observations: { taxi: TaxiPassenger[] | null } | null };
type GuildFrame = SocialObservationTime & {
  guild_name?: string | null;
  guild_live?: true;
  observations: { guild: GuildMember[] | null; guild_union: UnionGuild[] | null } | null;
};
type AcademyFrame = SocialObservationTime & {
  academy_live?: true;
  observations: { academy: AcademyMember[] | null; academy_notice?: AcademyNotice } | null;
};
type PlayersFrame = SocialObservationTime & {
  players_live?: true;
  observations: { players: NearbyPlayers | null } | null;
};
type SocialFrame = SocialObservationTime & {
  observations: {
    party: PartyMember[] | null;
    guild: GuildMember[] | null;
    guild_union: UnionGuild[] | null;
    academy: AcademyMember[] | null;
    academy_notice?: AcademyNotice;
    players?: NearbyPlayers | null;
    taxi?: TaxiPassenger[] | null;
  } | null;
};

export function useSocial(id: string, enabled = true) {
  const scope = useSession(false).data?.cache_scope ?? null;
  const active = enabled && scope !== null;
  const queryKey = ["social", id, scope];
  const live = useLiveView({ topic: "social", character: Number(id) }, queryKey, active);
  return useQuery({
    queryKey,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<SocialFrame>(`/api/characters/${encodeURIComponent(id)}/social`, { signal, cacheScope: scope }),
    enabled: active,
    refetchInterval: live ? false : 12000,
    refetchOnWindowFocus: !live,
  });
}

const socialFilters = {
  party_roster: "party_only", taxi: "taxi_only", guild_roster: "guild_only", academy: "academy_only", nearby_players: "players_only",
} as const;

function useFocusedSocial<T extends SocialObservationTime>(id: string, topic: keyof typeof socialFilters) {
  const scope = useSession(false).data?.cache_scope ?? null;
  const queryKey = ["social", id, topic, scope];
  const live = useLiveView({ topic, character: Number(id) }, queryKey, scope !== null);
  return useQuery({
    queryKey,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<T>(`/api/characters/${encodeURIComponent(id)}/social?${socialFilters[topic]}=true`, { signal, cacheScope: scope }),
    enabled: scope !== null,
    refetchInterval: live ? false : 3000,
    refetchOnWindowFocus: !live,
  });
}

function SocialStatus({ result }: { result: Pick<ReturnType<typeof useSocial>, "error" | "isPending"> & {
  data: SocialObservationTime | undefined;
} }) {
  const t = useCopy(socialCopy);
  const locale = useLocale();
  const frame = readableQueryData(result);
  if (!frame && result.error) return <p role="alert"><RequestErrorText error={result.error} /></p>;
  if (result.isPending) return <p role="status">{t("loading")}</p>;
  if (frame?.at == null) return <p role="status">{t("waiting")}</p>;
  const time = new Date(frame.at * 1000);
  const [before, after] = t(frame.fresh && !result.error ? "observed" : "stale").split("{time}");
  return <p className="muted">{before}<time dateTime={time.toISOString()}>{time.toLocaleString(locale)}</time>{after}</p>;
}

function RosterTable<Row extends Member>({ rows, columns, nameLabel = "name", nameCell, onRowContextMenu }: {
  rows: Row[];
  columns: { label: SocialLabel; value: (row: Row) => ReactNode }[];
  nameLabel?: SocialLabel;
  nameCell?: (row: Row) => ReactNode;
  onRowContextMenu?: (event: MouseEvent<HTMLTableRowElement>, row: Row) => void;
}) {
  const t = useCopy(socialCopy);
  return <div className="table-scroll">
    <table>
      <thead><tr><th scope="col">{t(nameLabel)}</th>{columns.map(({ label }) =>
        <th key={label} scope="col">{t(label)}</th>)}</tr></thead>
      <tbody>{rows.map((row) => <tr key={row.name}
        onContextMenu={onRowContextMenu ? (event) => onRowContextMenu(event, row) : undefined}>
        <th scope="row">{nameCell ? nameCell(row) : row.name}</th>
        {columns.map((col) => <td key={col.label}>{col.value(row)}</td>)}
      </tr>)}</tbody>
    </table>
  </div>;
}

function socialPosition(position: Position, t: SocialText, locale: Locale) {
  const precision = { minimumFractionDigits: 1, maximumFractionDigits: 1 };
  const coordinates = t("coordinates", { x: socialNumber(position.x, locale, precision), y: socialNumber(position.y, locale, precision) });
  return position.region == null ? coordinates : t("regionPosition", {
    region: t("region", { id: String(position.region) }), position: coordinates,
  });
}

function NearbyPlayerRow({ player }: { player: NearbyPlayer }) {
  const t = useCopy(socialCopy);
  const locale = useLocale();
  const detailId = useId();
  const [expanded, setExpanded] = useState(false);
  const { gear, position } = player;
  const location = position ? socialPosition(position, t, locale) : null;

  return <>
    <tr>
      <th scope="row">
        <button type="button" className="item-name nearby-player-toggle" aria-expanded={expanded}
          aria-controls={expanded ? detailId : undefined} onClick={() => setExpanded((open) => !open)}>
          <ChevronRight size={14} aria-hidden="true" />{player.name}
        </button>
      </th>
      <td className="num">{socialNumber(player.level, locale)}</td>
      <td>{player.guild ?? "—"}</td>
      <td className="num">{gear === null ? t("unavailable") : socialNumber(gear.length, locale)}</td>
    </tr>
    {expanded && <tr className="nearby-player-details">
      <td colSpan={4}>
        <section id={detailId} aria-label={t("observedPlayer", { name: player.name })}>
          {location && <p>{position?.estimated ? t("estimatedPosition", { position: location }) : location}</p>}
          {gear === null ? <p>{t("gearUnavailable")}</p>
            : gear.length === 0 ? <p>{t("noGear")}</p>
            : <ul className="divided-list nearby-player-gear" aria-label={t("observedGear")}>
              {gear.map((item, index) => {
                const facts = [item.model == null ? null : t("model", { id: String(item.model) }),
                  item.level == null ? null : t("itemLevel", { number: socialNumber(item.level, locale) }),
                  item.degree == null ? null : t("degree", { number: socialNumber(item.degree, locale) })].filter(Boolean).join(" · ");
                return <li key={`${item.name}:${index}`} className="row">
                  <span>{item.name}{item.plus != null && <strong> +{socialNumber(item.plus, locale)}</strong>}</span>
                  {facts && <span className="muted">{facts}</span>}
                </li>;
              })}
            </ul>}
        </section>
      </td>
    </tr>}
  </>;
}

export function PlayersRoster({ id }: { id: string }) {
  const t = useCopy(socialCopy);
  const locale = useLocale();
  const result = useFocusedSocial<PlayersFrame>(id, "nearby_players");
  const frame = readableQueryData(result);
  const players = frame?.observations?.players;
  const observation = useMemo(() => players ? JSON.stringify(players) : null, [players]);
  const [clearedObservation, setClearedObservation] = useState<string | null>(null);
  const cleared = clearedObservation !== null && clearedObservation === observation;
  useEffect(() => {
    setClearedObservation((previous) => previous === observation ? previous : null);
  }, [observation]);
  const rows = !cleared ? players?.rows : undefined;

  return <section className="panel">
    <div className="row">
      <h2>{t(players?.source === "party" ? "nearbyParty" : "nearbyPlayers")}</h2>
      <div className="actions">
        <Button variant="outline" disabled={result.isFetching} onClick={() => {
          setClearedObservation(null);
          void result.refetch();
        }}>{t("refresh")}</Button>
        <Button variant="outline" disabled={!rows?.length} onClick={() => {
          setClearedObservation(observation);
        }}>{t("clear")}</Button>
      </div>
    </div>
    {!result.error && frame?.players_live ? <p className="muted">{t("live")}</p> : <SocialStatus result={result} />}
    {players?.source === "spawns" && <p className="muted">{t("spawnCoverage")}</p>}
    {frame?.at != null && (
      !players ? <p>{t("nearbyUnavailable")}</p>
      : cleared ? <p>{t("nearbyCleared")}</p>
      : !rows?.length ? <p>{t(players.source === "spawns" ? "noSpawnPlayers"
        : players.source === "party" ? "noNearbyParty" : "noNearbyPlayers")}</p>
      : <>
        <p className="muted">{t(rows.length === 1 ? "onePlayer" : "players", { count: socialNumber(rows.length, locale) })}</p>
        <div className="table-scroll">
          <table className="nearby-players-table">
            <thead><tr><th scope="col">{t("player")}</th><th scope="col" className="num">{t("level")}</th><th scope="col">{t("guild")}</th><th scope="col" className="num">{t("gear")}</th></tr></thead>
            <tbody>{rows.map((player) => <NearbyPlayerRow key={player.name} player={player} />)}</tbody>
          </table>
        </div>
      </>
    )}
  </section>;
}

function MemberOnline({ value }: { value: boolean | null }) {
  const t = useCopy(socialCopy);
  if (value == null) return "—";
  return <span className="badge" data-tone={value ? "ok" : undefined} data-dot>{t(value ? "online" : "offline")}</span>;
}

function PartyVital({ kind, decile }: { kind: "hp" | "mp"; decile: number | null }) {
  const locale = useLocale();
  if (decile == null) return "—";
  return <div className="min-w-16 tabular-nums">
    {partyVitalPercent(decile, locale)}
    <div className="vital-bar" data-vital={kind} aria-hidden="true"><span style={{ width: `${decile * 10}%` }} /></div>
  </div>;
}

function partyLocation(row: PartyMember, t: SocialText, locale: Locale) {
  if (row.remote_region != null) return row.zone ?? t("region", { id: String(row.remote_region) });
  const position = row.position;
  if (position == null) return row.nearby === false ? t("noNearbySpawn") : "—";
  const location = row.zone ?? socialPosition(position, t, locale);
  return row.distance == null ? location : t("distance", {
    location, number: socialNumber(row.distance, locale, { maximumFractionDigits: 1 }),
  });
}

export function PartyRoster({ character, compact = false, reportedCount, memberActions }: {
  character: Pick<Character, "id" | "online">;
  compact?: boolean;
  reportedCount?: number;
  memberActions?: (name: string, open: boolean, setOpen: (open: boolean) => void) => ReactNode;
}) {
  const id = String(character.id);
  const result = useFocusedSocial<PartyFrame>(id, "party_roster");
  const t = useCopy(socialCopy);
  const locale = useLocale();
  const frame = readableQueryData(result);
  const rows = frame?.observations?.party;
  const [openMember, setOpenMember] = useState<string | null>(null);
  const actions = !compact && character.online && frame?.fresh && !result.error ? memberActions : undefined;
  useEffect(() => {
    if (openMember !== null && (!actions || !rows?.some((row) => row.name === openMember))) setOpenMember(null);
  }, [actions, rows, openMember]);
  const showingLive = !result.error && frame?.party_live === true;
  return <section className="panel">
    <h2>{t("party")}</h2>
    {showingLive ? <p className="muted">{t("live")}</p> : <SocialStatus result={result} />}
    {frame && rows == null && reportedCount != null && <p>{t("partySize", { count: socialNumber(reportedCount, locale) })}</p>}
    {frame?.at != null && (
      rows == null ? <p>{t("partyUnavailable")}</p>
      : rows.length === 0 ? <p>{t("noParty")}</p>
      : compact ? <ul className="divided-list">{rows.map((row) => <li key={row.name}>
        <strong>{row.name}</strong>{row.leader && ` · ${t("leader")}`}{row.hp != null && ` · ${t("hp")} ${partyVitalPercent(row.hp, locale)}`}
        {(row.remote_region != null || row.zone || row.distance != null) && ` · ${partyLocation(row, t, locale)}`}
      </li>)}</ul>
      : <RosterTable rows={rows} onRowContextMenu={actions ? (event, row) => {
        event.preventDefault();
        setOpenMember(row.name);
      } : undefined} columns={[
        { label: "level", value: (row) => socialNumber(row.level, locale) },
        { label: "guild", value: (row) => row.guild ?? "—" },
        { label: "hp", value: (row) => <PartyVital kind="hp" decile={row.hp} /> },
        { label: "mp", value: (row) => <PartyVital kind="mp" decile={row.mp} /> },
        { label: "partyRole", value: (row) => row.leader == null ? "—" : t(row.leader ? "leader" : "member") },
        { label: "location", value: (row) => partyLocation(row, t, locale) },
        ...(actions ? [{
          label: "actions" as const, value: (row: PartyMember) => actions(row.name, openMember === row.name, (open) => {
            setOpenMember((current) => open ? row.name : current === row.name ? null : current);
          }),
        }] : []),
      ]} />
    )}
    {compact && <Link to="/characters/$id" params={{ id }} search={{ panel: "party" }}>{t("openParty")}</Link>}
  </section>;
}

function GuildMemberMenu({ player, open, onOpenChange, onView }: {
  player: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onView: (source: HTMLButtonElement | null) => void;
}) {
  const t = useCopy(socialCopy);
  const id = useId();
  const source = useRef<HTMLButtonElement>(null);
  return <Menu.Root open={open} triggerId={id} onOpenChange={onOpenChange} modal={false}>
    <Menu.Trigger id={id} ref={source} className="item-name" aria-label={t("playerActions", { name: player })}>{player}</Menu.Trigger>
    <Menu.Portal>
      <Menu.Positioner className="theme-positioner" sideOffset={5}>
        <Menu.Popup className="theme-menu" aria-label={t("guildMemberActions", { name: player })}>
          <Menu.Item className="theme-menu-item" onClick={() => onView(source.current)}>{t("viewAuthority")}</Menu.Item>
        </Menu.Popup>
      </Menu.Positioner>
    </Menu.Portal>
  </Menu.Root>;
}

export function GuildRoster({ id, reporter, name, canInvite }: { id: string; reporter: string; name?: string; canInvite?: boolean }) {
  const t = useCopy(socialCopy);
  const authority = useCopy(guildAuthorityCopy);
  const locale = useLocale();
  const [tab, setTab] = useState<"guild" | "guild_union">("guild");
  const [menu, setMenu] = useState<string | null>(null);
  const [selected, setSelected] = useState<{ guild: string | undefined | null; name: string } | null>(null);
  const authorityTrigger = useRef<HTMLButtonElement>(null);
  const result = useFocusedSocial<GuildFrame>(id, "guild_roster");
  const frame = readableQueryData(result);
  const guildName = frame?.guild_name === undefined ? name : frame.guild_name;
  const guild = frame?.observations?.guild;
  const union = frame?.observations?.guild_union;
  const reportedInviteAuthority = guildName === name ? canInvite : undefined;
  const inviteAuthority = frame?.guild_live
    ? guild?.find((row) => row.name === reporter)?.authorities?.join
    : reportedInviteAuthority;
  const member = tab === "guild" && selected && selected.guild === guildName
    ? guild?.find((row) => row.name === selected.name) : undefined;
  return <section className="panel">
    <div className="row">
      <div className="actions">
        <h2>{guildName ? t("guildNamed", { name: guildName }) : t("guild")}</h2>
        {guildName && <span className="badge" data-tone={inviteAuthority === true ? "ok" : undefined}>
          {t(inviteAuthority == null ? "inviteUnavailable" : inviteAuthority ? "inviteAllowed" : "inviteRestricted")}
        </span>}
      </div>
      <div className="actions">
        <div className="segmented" role="group" aria-label={t("guildSections")}>
          <Button type="button" size="sm" variant="ghost" aria-pressed={tab === "guild"} onClick={() => setTab("guild")}>{t("members")}</Button>
          <Button type="button" size="sm" variant="ghost" aria-pressed={tab === "guild_union"} onClick={() => setTab("guild_union")}>{t("guildUnion")}</Button>
        </div>
        <Link to="/characters/$id" params={{ id }} search={{ panel: "guild-storage" }}>{t("guildStorage")}</Link>
      </div>
    </div>
    {!result.error && frame?.guild_live && frame.fresh
      ? <p className="muted">{t("live")}</p>
      : <SocialStatus result={result} />}
    {frame?.at != null && (tab === "guild" ? (
      guild == null ? <p>{t("guildUnavailable")}</p>
      : guild.length === 0 ? <p>{t("noGuildMembers")}</p>
      : <RosterTable rows={guild} onRowContextMenu={(event, row) => {
        event.preventDefault();
        setMenu(row.name);
      }} nameCell={(row) => <GuildMemberMenu player={row.name} open={menu === row.name}
        onOpenChange={(open) => setMenu((current) => open ? row.name : current === row.name ? null : current)}
        onView={(source) => {
          authorityTrigger.current = source;
          setMenu(null);
          setSelected({ guild: guildName, name: row.name });
        }} />} columns={[
        { label: "level", value: (row) => socialNumber(row.level, locale) },
        { label: "type", value: (row) => row.role ? t(guildRoles[row.role]) : "—" },
        { label: "online", value: (row) => <MemberOnline value={row.online} /> },
        { label: "location", value: (row) => {
          const region = row.region == null ? undefined : t("region", { id: String(row.region) });
          return row.zone ? <span title={region}>{row.zone}</span> : region ?? "—";
        } },
        { label: "donatedGp", value: (row) => socialNumber(row.donated_gp, locale) },
        { label: "authorityFlags", value: (row) => row.authority == null ? "—" : `0x${row.authority.toString(16)}` },
      ]} />
    ) : (
      union == null ? <p>{t("unionUnavailable")}</p>
      : union.length === 0 ? <p>{t("noUnionGuilds")}</p>
      : <RosterTable rows={union} columns={[
        { label: "guildLevel", value: (row) => socialNumber(row.level, locale) },
        { label: "guildMaster", value: (row) => row.master ?? "—" },
        { label: "members", value: (row) => socialNumber(row.count, locale) },
      ]} />
    ))}
    <Dialog.Root open={member !== undefined} onOpenChange={(open) => { if (!open) setSelected(null); }}>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog stack" finalFocus={authorityTrigger}>
          {member && <>
            <Dialog.Title>{t("guildAuthority", { name: member.name })}</Dialog.Title>
            <Dialog.Description>{t(member.authorities
              ? frame?.fresh ? "authorityFresh" : "authorityStale"
              : "authorityUnavailable")}</Dialog.Description>
            {member.authorities && <dl className="guild-authority-facts">
              {guildAuthorities.map((key) => <div key={key} className="contents">
                <dt>{authority(key)}</dt><dd>{t(member.authorities?.[key] ? "allowed" : "restricted")}</dd>
              </div>)}
            </dl>}
            <Dialog.Close render={<Button variant="outline" />}>{t("close")}</Dialog.Close>
          </>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  </section>;
}

export function TaxiRoster({ id }: { id: string }) {
  const t = useCopy(socialCopy);
  const locale = useLocale();
  const result = useFocusedSocial<TaxiFrame>(id, "taxi");
  const frame = readableQueryData(result);
  const rows = frame?.observations?.taxi;
  const [tick, setTick] = useState(Date.now);
  const age = frame
    ? taxiObservationAge(frame.received_at, frame.now, (tick - result.dataUpdatedAt) / 1000)
    : null;
  const estimate = !result.error && frame?.fresh === true && !frame.taxi_live && age !== null && age <= 90;
  const counting = estimate && rows?.some((row) => row.party === true && row.exchanging === false
    && (row.remaining ?? 0) > 0) === true;
  useEffect(() => {
    if (!counting) return;
    const timer = window.setInterval(() => setTick(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [counting]);

  return <section className="panel">
    <h2>{t("taxiPassengers")}</h2>
    <SocialStatus result={result} />
    {frame?.at != null && (
      rows == null ? <p>{t("taxiUnavailable")}</p>
      : rows.length === 0 ? <p>{t("noTaxiPassengers")}</p>
      : <RosterTable rows={rows} nameLabel="passenger" columns={[
        { label: "level", value: (row) => socialNumber(row.level, locale) },
        { label: "remaining", value: (row) => {
          const elapsed = estimate && row.party === true && row.exchanging === false
            && row.remaining !== null && row.remaining > 0 ? age : null;
          const time = taxiTimeLabel(row.remaining, elapsed, locale);
          return <span title={t(elapsed === null ? "taxiTimeObserved" : "taxiTimeEstimated")}>
            {elapsed !== null && (row.remaining ?? 0) > elapsed ? t("taxiTimeEstimate", { time }) : time}
          </span>;
        } },
        { label: "party", value: (row) => row.party == null ? "—" : t(row.party ? "inParty" : "outsideParty") },
        { label: "exchange", value: (row) => row.exchanging == null ? "—" : t(row.exchanging ? "exchanging" : "idle") },
        { label: "status", value: (row) => row.dead == null ? "—" : t(row.dead ? "dead" : "alive") },
      ]} />
    )}
  </section>;
}

export function AcademyRoster({ id }: { id: string }) {
  const t = useCopy(socialCopy);
  const role = useCopy(academyRoleCopy);
  const locale = useLocale();
  const result = useFocusedSocial<AcademyFrame>(id, "academy");
  const frame = readableQueryData(result);
  const rows = frame?.observations?.academy;
  const notice = frame?.observations?.academy_notice;
  return <section className="panel">
    <div className="row">
      <h2>{t("academy")}</h2>
      {!!rows?.length && <Dialog.Root>
        <Dialog.Trigger render={<Button variant="outline" />}>{t("viewNotice")}</Dialog.Trigger>
        <Dialog.Portal>
          <Dialog.Backdrop className="pin-backdrop" />
          <Dialog.Popup className="panel pin-dialog stack">
            <Dialog.Title>{t("academyNotice")}</Dialog.Title>
            <Dialog.Description>{t(notice ? frame?.fresh && !result.error ? "noticeFresh" : "noticeStale" : "noticeUnknown")}</Dialog.Description>
            {notice && (notice.title || notice.body ? <>
              {notice.title && <h3>{notice.title}</h3>}
              {notice.body && <p className="academy-notice">{notice.body}</p>}
            </> : <p>{t("noNotice")}</p>)}
            <Dialog.Close render={<Button variant="outline" />}>{t("close")}</Dialog.Close>
          </Dialog.Popup>
        </Dialog.Portal>
      </Dialog.Root>}
    </div>
    {!result.error && frame?.academy_live && frame.fresh
      ? <p className="muted">{t("live")}</p>
      : <SocialStatus result={result} />}
    {frame?.at != null && (
      rows == null ? <p>{t("academyUnavailable")}</p>
      : rows.length === 0 ? <p>{t("noAcademyMembers")}</p>
      : <RosterTable rows={rows} columns={[
        { label: "level", value: (row) => socialNumber(row.level, locale) },
        { label: "status", value: (row) => <MemberOnline value={row.online} /> },
        { label: "role", value: (row) => row.role ? role(row.role)
          : row.member_type == null ? "—" : t("nativeType", { id: String(row.member_type) }) },
      ]} />
    )}
  </section>;
}
