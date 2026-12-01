import { useContext, useEffect, useId, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Dialog } from "@base-ui/react/dialog";
import { Menu } from "@base-ui/react/menu";
import { ChevronRight } from "lucide-react";
import { Button } from "./components/ui/button";
import { api, ApiError } from "./lib/api";
import { LiveMeasurementsContext, type PartyMember } from "./lib/live-measurements";
import { useLiveView } from "./lib/live-views";
import { useLocale } from "./lib/locale";
import { taxiObservationAge, taxiTimeLabel } from "./lib/taxi-time";
import { display } from "./measurements";
import { RequestErrorText } from "./request-error-text";

type Member = { name: string; level: number | null };
type Position = { region: number | null; x: number; y: number; estimated?: boolean };
type GuildRole = "master" | "staff" | "member";
const guildRoles: Record<GuildRole, string> = { master: "Master", staff: "Staff", member: "Member" };
type GuildMember = Member & {
  role?: GuildRole;
  online: boolean | null;
  region: number | null;
  zone?: string;
  donated_gp: number | null;
  authority: number | null;
  authorities?: Record<(typeof guildAuthorityLabels)[number][0], boolean>;
};
const guildAuthorityLabels = [
  ["join", "Join"], ["withdraw", "Withdraw"], ["union", "Union"],
  ["storage", "Storage"], ["notice", "Notice"],
] as const;
type UnionGuild = Member & { count: number | null; master: string | null };
type AcademyRole = "guardian" | "assistant" | "apprentice";
type AcademyMember = Member & { online: boolean | null; member_type: number | null; role?: AcademyRole };
type AcademyNotice = { title: string; body: string };
const academyRoles: Record<AcademyRole, string> = {
  guardian: "Guardian",
  assistant: "Assistant guardian",
  apprentice: "Apprentice",
};
type PlayerGear = Member & { model: number | null; degree: number | null; plus: number | null };
type NearbyPlayer = Member & { guild: string | null; position: Position | null; gear: PlayerGear[] | null };
type TaxiPassenger = Member & { remaining: number | null; party: boolean | null; exchanging: boolean | null; dead: boolean | null };
type SocialFrame = {
  at: number | null;
  received_at: number | null;
  now: number;
  fresh: boolean;
  observations: {
    party: PartyMember[] | null;
    guild: GuildMember[] | null;
    guild_union: UnionGuild[] | null;
    academy: AcademyMember[] | null;
    academy_notice?: AcademyNotice;
    players?: { source: "nearby" | "party" | "spawns"; rows: NearbyPlayer[] } | null;
    taxi?: TaxiPassenger[] | null;
  } | null;
};

export function useSocial(id: string, enabled = true) {
  const queryKey = ["social", id];
  const live = useLiveView({ topic: "social", character: Number(id) }, queryKey, enabled);
  return useQuery({
    queryKey,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<SocialFrame>(`/api/characters/${encodeURIComponent(id)}/social`, { signal }),
    enabled,
    refetchInterval: live ? false : 12000,
    refetchOnWindowFocus: !live,
  });
}

function SocialStatus({ result }: { result: ReturnType<typeof useSocial> }) {
  if (result.error) return <p role="alert"><RequestErrorText error={result.error} /></p>;
  if (result.isPending) return <p role="status">Loading social observations…</p>;
  const frame = result.data;
  if (frame?.at == null) return <p role="status">Waiting for a social observation from this character.</p>;
  return <p className="muted">{frame.fresh ? "Observed" : "Last observed · stale"}{" "}
    <time dateTime={new Date(frame.at * 1000).toISOString()}>{new Date(frame.at * 1000).toLocaleString()}</time>
  </p>;
}

function RosterTable<Row extends Member>({ rows, columns, nameLabel = "Name", nameCell, onRowContextMenu }: {
  rows: Row[];
  columns: { label: string; value: (row: Row) => ReactNode }[];
  nameLabel?: string;
  nameCell?: (row: Row) => ReactNode;
  onRowContextMenu?: (event: MouseEvent<HTMLTableRowElement>, row: Row) => void;
}) {
  return <div className="table-scroll">
    <table>
      <thead><tr><th scope="col">{nameLabel}</th>{columns.map((col) => <th key={col.label} scope="col">{col.label}</th>)}</tr></thead>
      <tbody>{rows.map((row) => <tr key={row.name}
        onContextMenu={onRowContextMenu ? (event) => onRowContextMenu(event, row) : undefined}>
        <th scope="row">{nameCell ? nameCell(row) : row.name}</th>
        {columns.map((col) => <td key={col.label}>{col.value(row)}</td>)}
      </tr>)}</tbody>
    </table>
  </div>;
}

function NearbyPlayerRow({ player }: { player: NearbyPlayer }) {
  const detailId = useId();
  const [expanded, setExpanded] = useState(false);
  const { gear, position } = player;

  return <>
    <tr>
      <th scope="row">
        <button type="button" className="item-name nearby-player-toggle" aria-expanded={expanded}
          aria-controls={expanded ? detailId : undefined} onClick={() => setExpanded((open) => !open)}>
          <ChevronRight size={14} aria-hidden="true" />{player.name}
        </button>
      </th>
      <td>{display(player.level)}</td>
      <td>{display(player.guild)}</td>
      <td>{gear === null ? "Unavailable" : gear.length}</td>
    </tr>
    {expanded && <tr className="nearby-player-details">
      <td colSpan={4}>
        <section id={detailId} aria-label={`Observed player ${player.name}`}>
          {position && <p>{position.region == null ? "" : `Region ${position.region} · `}
            X {display(position.x)} · Y {display(position.y)}
            {position.estimated && " · Estimated position"}</p>}
          {gear === null ? <p>Gear observation unavailable.</p>
            : gear.length === 0 ? <p>Nothing worn.</p>
            : <ul className="divided-list nearby-player-gear" aria-label="Observed gear">
              {gear.map((item, index) => {
                const facts = [item.model == null ? null : `Model ${item.model}`,
                  item.level == null ? null : `Item level ${item.level}`,
                  item.degree == null ? null : `Degree ${item.degree}`].filter(Boolean).join(" · ");
                return <li key={`${item.name}:${index}`} className="row">
                  <span>{item.name}{item.plus != null && <strong> +{item.plus}</strong>}</span>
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
  const result = useSocial(id);
  const frame = result.data;
  const players = frame?.observations?.players;
  const [clearedAt, setClearedAt] = useState<number | null>(null);
  const cleared = clearedAt !== null && clearedAt === frame?.at;
  const rows = !result.error && !cleared ? players?.rows : undefined;

  return <section className="panel">
    <div className="row">
      <h2>{players?.source === "party" ? "Nearby party members" : "Players nearby"}</h2>
      <div className="actions">
        <Button variant="outline" disabled={result.isFetching} onClick={() => {
          setClearedAt(null);
          void result.refetch();
        }}>Refresh</Button>
        <Button variant="outline" disabled={!rows?.length} onClick={() => {
          setClearedAt(frame?.at ?? null);
        }}>Clear</Button>
      </div>
    </div>
    <SocialStatus result={result} />
    {players?.source === "spawns" && <p className="muted">Partial coverage from native player spawns.</p>}
    {!result.error && frame?.at != null && (
      !players ? <p>Nearby player observations are unavailable.</p>
      : cleared ? <p>Cleared from this view. Refresh to show the latest observation.</p>
      : !rows?.length ? <p>{players.source === "spawns" ? "No observed player spawns remain in view."
        : players.source === "party" ? "No nearby party members reported." : "No nearby players reported."}</p>
      : <>
        <p className="muted">{rows.length} {rows.length === 1 ? "player" : "players"}</p>
        <div className="table-scroll">
          <table>
            <thead><tr><th scope="col">Player</th><th scope="col">Level</th><th scope="col">Guild</th><th scope="col">Gear</th></tr></thead>
            <tbody>{rows.map((player) => <NearbyPlayerRow key={player.name} player={player} />)}</tbody>
          </table>
        </div>
      </>
    )}
  </section>;
}

function online(value: boolean | null) {
  if (value == null) return "—";
  return <span className="badge" data-tone={value ? "ok" : undefined} data-dot>{value ? "Online" : "Offline"}</span>;
}

function percent(value: number | null) {
  return value == null ? "—" : `${value * 10}%`;
}

function PartyVital({ kind, decile }: { kind: "hp" | "mp"; decile: number | null }) {
  if (decile == null) return "—";
  const value = percent(decile);
  return <div className="min-w-16 tabular-nums">
    {value}
    <div className="vital-bar" data-vital={kind} aria-hidden="true"><span style={{ width: value }} /></div>
  </div>;
}

function partyLocation(row: PartyMember, locale: string) {
  const position = row.position;
  if (position == null) return row.nearby === false ? "No nearby spawn reported" : "—";
  const coordinates = `${position.x.toFixed(1)}, ${position.y.toFixed(1)}`;
  const location = row.zone ?? (position.region == null ? coordinates : `Region ${position.region} · ${coordinates}`);
  const distance = row.distance?.toLocaleString(locale, { maximumFractionDigits: 1 });
  return distance === undefined ? location : `${location} · ${distance} units away`;
}

export function PartyRoster({ id, compact = false, reportedCount, memberActions }: {
  id: string;
  compact?: boolean;
  reportedCount?: number;
  memberActions?: (name: string) => ReactNode;
}) {
  const result = useSocial(id);
  const locale = useLocale();
  const frame = result.data;
  const liveFrame = useContext(LiveMeasurementsContext).get(Number(id));
  const denied = result.error instanceof ApiError && [401, 403, 404].includes(result.error.status);
  const liveRows = denied ? undefined : liveFrame?.party_members;
  const rows = liveRows ?? frame?.observations?.party;
  const showingLive = liveRows !== undefined;
  return <section className="panel">
    <h2>Party</h2>
    {showingLive ? <p className="muted">Observed live</p> : <SocialStatus result={result} />}
    {!result.error && rows == null && reportedCount != null && <p>Reported party size · {reportedCount}</p>}
    {(showingLive || (!result.error && frame?.at != null)) && (
      rows == null ? <p>Party information unavailable for this observation.</p>
      : rows.length === 0 ? <p>No party members reported.</p>
      : compact ? <ul>{rows.map((row) => <li key={row.name}>
        {row.name}{row.leader && " · Leader"}{row.hp != null && ` · HP ${percent(row.hp)}`}
        {(row.zone || row.distance != null) && ` · ${partyLocation(row, locale)}`}
      </li>)}</ul>
      : <RosterTable rows={rows} columns={[
        { label: "Level", value: (row) => display(row.level) },
        { label: "Guild", value: (row) => display(row.guild) },
        { label: "HP", value: (row) => <PartyVital kind="hp" decile={row.hp} /> },
        { label: "MP", value: (row) => <PartyVital kind="mp" decile={row.mp} /> },
        { label: "Party role", value: (row) => row.leader ? "Leader" : row.leader === false ? "Member" : "—" },
        { label: "Location", value: (row) => partyLocation(row, locale) },
        ...((showingLive || frame?.fresh) && memberActions ? [{
          label: "Actions", value: (row: PartyMember) => memberActions(row.name),
        }] : []),
      ]} />
    )}
    {compact && <Link to="/characters/$id" params={{ id }} search={{ panel: "party" }}>Open party roster</Link>}
  </section>;
}

function GuildMemberMenu({ player, open, onOpenChange, onView }: {
  player: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onView: (source: HTMLButtonElement | null) => void;
}) {
  const id = useId();
  const source = useRef<HTMLButtonElement>(null);
  return <Menu.Root open={open} triggerId={id} onOpenChange={onOpenChange} modal={false}>
    <Menu.Trigger id={id} ref={source} className="item-name" aria-label={`Actions for ${player}`}>{player}</Menu.Trigger>
    <Menu.Portal>
      <Menu.Positioner className="theme-positioner" sideOffset={5}>
        <Menu.Popup className="theme-menu" aria-label={`Guild member actions for ${player}`}>
          <Menu.Item className="theme-menu-item" onClick={() => onView(source.current)}>View authority</Menu.Item>
        </Menu.Popup>
      </Menu.Positioner>
    </Menu.Portal>
  </Menu.Root>;
}

export function GuildRoster({ id, name, canInvite }: { id: string; name?: string; canInvite?: boolean }) {
  const [tab, setTab] = useState<"guild" | "guild_union">("guild");
  const [menu, setMenu] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const authorityTrigger = useRef<HTMLButtonElement>(null);
  const result = useSocial(id);
  const frame = result.data;
  const guild = frame?.observations?.guild;
  const union = frame?.observations?.guild_union;
  const member = tab === "guild" && !result.error ? guild?.find((row) => row.name === selected) : undefined;
  return <section className="panel">
    <div className="row">
      <div className="actions">
        <h2>Guild{name && ` · ${name}`}</h2>
        {name && <span className="badge" data-tone={canInvite === true ? "ok" : undefined}>
          Invite: {canInvite === true ? "Allowed" : canInvite === false ? "Restricted" : "Unavailable"}
        </span>}
      </div>
      <div className="actions">
        <div className="segmented" role="group" aria-label="Guild sections">
          <Button type="button" size="sm" variant={tab === "guild" ? "default" : "outline"} aria-pressed={tab === "guild"} onClick={() => setTab("guild")}>Members</Button>
          <Button type="button" size="sm" variant={tab === "guild_union" ? "default" : "outline"} aria-pressed={tab === "guild_union"} onClick={() => setTab("guild_union")}>Guild union</Button>
        </div>
        <Link to="/characters/$id" params={{ id }} search={{ panel: "guild-storage" }}>Guild storage</Link>
      </div>
    </div>
    <SocialStatus result={result} />
    {!result.error && frame?.at != null && (tab === "guild" ? (
      guild == null ? <p>Guild information unavailable for this observation.</p>
      : guild.length === 0 ? <p>No guild members reported.</p>
      : <RosterTable rows={guild} onRowContextMenu={(event, row) => {
        event.preventDefault();
        setMenu(row.name);
      }} nameCell={(row) => <GuildMemberMenu player={row.name} open={menu === row.name}
        onOpenChange={(open) => setMenu((current) => open ? row.name : current === row.name ? null : current)}
        onView={(source) => {
          authorityTrigger.current = source;
          setMenu(null);
          setSelected(row.name);
        }} />} columns={[
        { label: "Level", value: (row) => display(row.level) },
        { label: "Type", value: (row) => row.role ? guildRoles[row.role] : "—" },
        { label: "Online", value: (row) => online(row.online) },
        { label: "Location", value: (row) => row.zone
          ? <span title={`Region ${row.region}`}>{row.zone}</span>
          : row.region == null ? "—" : `Region ${row.region}` },
        { label: "Donated GP", value: (row) => display(row.donated_gp) },
        { label: "Authority flags", value: (row) => row.authority == null ? "—" : `0x${row.authority.toString(16)}` },
      ]} />
    ) : (
      union == null ? <p>Guild union information unavailable for this observation.</p>
      : union.length === 0 ? <p>No union guilds reported.</p>
      : <RosterTable rows={union} columns={[
        { label: "Guild level", value: (row) => display(row.level) },
        { label: "Master", value: (row) => display(row.master) },
        { label: "Members", value: (row) => display(row.count) },
      ]} />
    ))}
    <Dialog.Root open={member !== undefined} onOpenChange={(open) => { if (!open) setSelected(null); }}>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog stack" finalFocus={authorityTrigger}>
          {member && <>
            <Dialog.Title>Guild authority · {member.name}</Dialog.Title>
            <Dialog.Description>{member.authorities
              ? frame?.fresh ? "Permissions reported by phBot." : "Permissions from the last observation."
              : "Named permissions are unavailable for this observation."}</Dialog.Description>
            {member.authorities && <dl className="guild-authority-facts">
              {guildAuthorityLabels.map(([key, label]) => <div key={key} className="contents">
                <dt>{label}</dt><dd>{member.authorities?.[key] ? "Allowed" : "Restricted"}</dd>
              </div>)}
            </dl>}
            <Dialog.Close render={<Button variant="outline" />}>Close</Dialog.Close>
          </>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  </section>;
}

export function TaxiRoster({ id }: { id: string }) {
  const result = useSocial(id);
  const frame = result.data;
  const rows = frame?.observations?.taxi;
  const [tick, setTick] = useState(Date.now);
  const age = frame
    ? taxiObservationAge(frame.received_at, frame.now, (tick - result.dataUpdatedAt) / 1000)
    : null;
  const live = frame?.fresh === true && age !== null && age <= 90;
  const counting = live && rows?.some((row) => row.party === true && row.exchanging === false
    && (row.remaining ?? 0) > 0) === true;
  useEffect(() => {
    if (!counting) return;
    const timer = window.setInterval(() => setTick(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [counting]);

  return <section className="panel">
    <h2>Taxi passengers</h2>
    <SocialStatus result={result} />
    {!result.error && frame?.at != null && (
      rows == null ? <p>Taxi observations are unavailable from this publisher.</p>
      : rows.length === 0 ? <p>No taxi passengers reported.</p>
      : <RosterTable rows={rows} nameLabel="Passenger" columns={[
        { label: "Level", value: (row) => display(row.level) },
        { label: "Remaining", value: (row) => {
          const elapsed = live && row.party === true && row.exchanging === false
            && row.remaining !== null && row.remaining > 0 ? age : null;
          return <span title={elapsed === null ? "Last reported time remaining" : "Estimated from the last observation"}>
            {taxiTimeLabel(row.remaining, elapsed)}{elapsed !== null && (row.remaining ?? 0) > elapsed && " · est."}
          </span>;
        } },
        { label: "Party", value: (row) => row.party == null ? "—" : row.party ? "In party" : "Outside party" },
        { label: "Exchange", value: (row) => row.exchanging == null ? "—" : row.exchanging ? "Exchanging" : "Idle" },
        { label: "Status", value: (row) => row.dead == null ? "—" : row.dead ? "Dead" : "Alive" },
      ]} />
    )}
  </section>;
}

export function AcademyRoster({ id }: { id: string }) {
  const result = useSocial(id);
  const frame = result.data;
  const rows = frame?.observations?.academy;
  const notice = frame?.observations?.academy_notice;
  return <section className="panel">
    <div className="row">
      <h2>Academy</h2>
      {!result.error && !!rows?.length && <Dialog.Root>
        <Dialog.Trigger render={<Button variant="outline" />}>View notice</Dialog.Trigger>
        <Dialog.Portal>
          <Dialog.Backdrop className="pin-backdrop" />
          <Dialog.Popup className="panel pin-dialog stack">
            <Dialog.Title>Academy notice</Dialog.Title>
            <Dialog.Description>{notice
              ? frame?.fresh ? "Observed in phBot." : "Last observed in phBot."
              : "No notice has been observed for this login."}</Dialog.Description>
            {notice && (notice.title || notice.body ? <>
              {notice.title && <h3>{notice.title}</h3>}
              {notice.body && <p className="academy-notice">{notice.body}</p>}
            </> : <p>No notice is posted.</p>)}
            <Dialog.Close render={<Button variant="outline" />}>Close</Dialog.Close>
          </Dialog.Popup>
        </Dialog.Portal>
      </Dialog.Root>}
    </div>
    <SocialStatus result={result} />
    {!result.error && frame?.at != null && (
      rows == null ? <p>Academy information unavailable for this observation.</p>
      : rows.length === 0 ? <p>No academy members reported.</p>
      : <RosterTable rows={rows} columns={[
        { label: "Level", value: (row) => display(row.level) },
        { label: "Status", value: (row) => online(row.online) },
        { label: "Role", value: (row) => row.role ? academyRoles[row.role]
          : row.member_type == null ? "—" : `Native type ${row.member_type}` },
      ]} />
    )}
  </section>;
}
