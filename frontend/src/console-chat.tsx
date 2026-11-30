import { lazy, Suspense } from "react";
import { useQuery } from "@tanstack/react-query";
import { api, type Character } from "./lib/api";

const GameChat = lazy(() => import("./chat"));

type Announcement = {
  id: number;
  at: number;
  server: string;
  name: string;
  reporters: { id: number; name: string }[];
};

function UniqueAnnouncements({ character }: { character?: number }) {
  const path = character === undefined ? "/api/console/uniques" : `/api/console/uniques?character=${character}`;
  const query = useQuery({
    queryKey: ["console-uniques", character ?? "all"],
    queryFn: () => api<{ announcements: Announcement[] }>(path),
    meta: { characterAccess: true },
    refetchInterval: 5000,
  });
  return <section aria-label="Unique announcements">
    <h3>Unique announcements</h3>
    {query.error ? <p role="alert">{query.error.message}</p>
      : query.isPending ? <p role="status">Loading Unique announcements…</p>
      : query.data?.announcements.length ? <ol className="console-entries">
        {query.data.announcements.map(({ id, at, server, name, reporters }) => <li key={id}>
          <time dateTime={new Date(at * 1000).toISOString()}>{new Date(at * 1000).toLocaleTimeString()}</time>
          <strong>{name}</strong>
          <span>{server}</span>
          <span title={reporters.map((reporter) => reporter.name).join(", ")}>
            {reporters.length === 1 ? `Seen by ${reporters[0].name}` : `Seen by ${reporters.length} characters`}
          </span>
        </li>)}
      </ol> : <p>No recent Unique announcements.</p>}
  </section>;
}

export default function ConsoleChat({ members, character, reporter, onReporter }: {
  members: Character[]; character?: number; reporter: string; onReporter: (reporter: string) => void;
}) {
  const selected = members.find((member) => character === undefined
    ? String(member.id) === reporter : member.id === character);
  return <div className="stack">
    {character === undefined && <label className="actions">
      Character
      <select value={selected?.id ?? ""} onChange={(event) => onReporter(event.target.value)}>
        <option value="">All characters</option>
        {members.map((member) => <option key={member.id} value={member.id}>
          {member.server} · {member.name}
        </option>)}
      </select>
    </label>}
    <UniqueAnnouncements character={character ?? selected?.id} />
    {selected?.access === "owner" ? (
      <Suspense fallback={<p role="status">Opening game chat…</p>}>
        <GameChat key={selected.id} character={String(selected.id)} compact />
      </Suspense>
    ) : <p>{selected ? "Encrypted chat is available to the character owner."
      : "Select one of your characters to open its encrypted chat."}</p>}
  </div>;
}
