import { useState, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";
import { display } from "./measurements";

type Member = { name: string; level: number | null };
type PartyMember = Member & {
  guild: string | null;
  hp: number | null;
  mp: number | null;
  leader: boolean | null;
  nearby: boolean | null;
  position: { region: number | null; x: number; y: number } | null;
};
type GuildMember = Member & { online: boolean | null; region: number | null; donated_gp: number | null; authority: number | null };
type UnionGuild = Member & { count: number | null; master: string | null };
type AcademyMember = Member & { online: boolean | null; member_type: number | null };
type SocialFrame = {
  at: number | null;
  fresh: boolean;
  observations: {
    party: PartyMember[] | null;
    guild: GuildMember[] | null;
    guild_union: UnionGuild[] | null;
    academy: AcademyMember[] | null;
  } | null;
};

function useSocial(id: string) {
  return useQuery({
    queryKey: ["social", id],
    meta: { characterAccess: true },
    queryFn: () => api<SocialFrame>(`/api/characters/${encodeURIComponent(id)}/social`),
    refetchInterval: 12000,
  });
}

function SocialStatus({ result }: { result: ReturnType<typeof useSocial> }) {
  if (result.error) return <p role="alert">{result.error.message}</p>;
  if (result.isPending) return <p role="status">Loading social observations…</p>;
  const frame = result.data;
  if (frame?.at == null) return <p role="status">Waiting for a social observation from this character.</p>;
  return <p className="muted">{frame.fresh ? "Observed" : "Last observed · stale"}{" "}
    <time dateTime={new Date(frame.at * 1000).toISOString()}>{new Date(frame.at * 1000).toLocaleString()}</time>
  </p>;
}

function RosterTable<Row extends Member>({ rows, columns }: {
  rows: Row[];
  columns: { label: string; value: (row: Row) => ReactNode }[];
}) {
  return <div className="table-scroll">
    <table>
      <thead><tr><th scope="col">Name</th>{columns.map((col) => <th key={col.label} scope="col">{col.label}</th>)}</tr></thead>
      <tbody>{rows.map((row) => <tr key={row.name}>
        <th scope="row">{row.name}</th>
        {columns.map((col) => <td key={col.label}>{col.value(row)}</td>)}
      </tr>)}</tbody>
    </table>
  </div>;
}

function online(value: boolean | null) {
  return value == null ? "—" : value ? "Online" : "Offline";
}

function percent(value: number | null) {
  return value == null ? "—" : `${value * 10}%`;
}

export function PartyRoster({ id, compact = false, reportedCount }: {
  id: string;
  compact?: boolean;
  reportedCount?: number;
}) {
  const result = useSocial(id);
  const frame = result.data;
  const rows = frame?.observations?.party;
  return <section className="panel">
    <h2>Party</h2>
    <SocialStatus result={result} />
    {!result.error && rows == null && reportedCount != null && <p>Reported party size · {reportedCount}</p>}
    {!result.error && frame?.at != null && (
      rows == null ? <p>Party information unavailable for this observation.</p>
      : rows.length === 0 ? <p>No party members reported.</p>
      : compact ? <ul>{rows.map((row) => <li key={row.name}>
        {row.name}{row.leader && " · Leader"}{row.hp != null && ` · HP ${percent(row.hp)}`}
      </li>)}</ul>
      : <RosterTable rows={rows} columns={[
        { label: "Level", value: (row) => display(row.level) },
        { label: "Guild", value: (row) => display(row.guild) },
        { label: "HP", value: (row) => percent(row.hp) },
        { label: "MP", value: (row) => percent(row.mp) },
        { label: "Party role", value: (row) => row.leader ? "Leader" : row.leader === false ? "Member" : "—" },
        { label: "Location", value: (row) => row.position
          ? `${row.position.region == null ? "" : `Region ${row.position.region} · `}${row.position.x.toFixed(1)}, ${row.position.y.toFixed(1)}`
          : row.nearby === false ? "No nearby spawn reported" : "—" },
      ]} />
    )}
    {compact && <Link to="/characters/$id" params={{ id }} search={{ panel: "party" }}>Open party roster</Link>}
  </section>;
}

export function GuildRoster({ id, name }: { id: string; name?: string }) {
  const [tab, setTab] = useState<"guild" | "guild_union">("guild");
  const result = useSocial(id);
  const frame = result.data;
  const guild = frame?.observations?.guild;
  const union = frame?.observations?.guild_union;
  return <section className="panel">
    <h2>Guild{name && ` · ${name}`}</h2>
    <div className="actions" role="group" aria-label="Guild sections">
      <Button variant="outline" aria-pressed={tab === "guild"} onClick={() => setTab("guild")}>Members</Button>
      <Button variant="outline" aria-pressed={tab === "guild_union"} onClick={() => setTab("guild_union")}>Guild union</Button>
    </div>
    <SocialStatus result={result} />
    {!result.error && frame?.at != null && (tab === "guild" ? (
      guild == null ? <p>Guild information unavailable for this observation.</p>
      : guild.length === 0 ? <p>No guild members reported.</p>
      : <RosterTable rows={guild} columns={[
        { label: "Level", value: (row) => display(row.level) },
        { label: "Status", value: (row) => online(row.online) },
        { label: "Region", value: (row) => row.region == null ? "—" : String(row.region) },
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
    <Link to="/characters/$id" params={{ id }} search={{ panel: "guild-storage" }}>Open guild storage</Link>
  </section>;
}

export function AcademyRoster({ id }: { id: string }) {
  const result = useSocial(id);
  const frame = result.data;
  const rows = frame?.observations?.academy;
  return <section className="panel">
    <h2>Academy</h2>
    <SocialStatus result={result} />
    {!result.error && frame?.at != null && (
      rows == null ? <p>Academy information unavailable for this observation.</p>
      : rows.length === 0 ? <p>No academy members reported.</p>
      : <RosterTable rows={rows} columns={[
        { label: "Level", value: (row) => display(row.level) },
        { label: "Status", value: (row) => online(row.online) },
        { label: "Native role code", value: (row) => display(row.member_type) },
      ]} />
    )}
  </section>;
}
