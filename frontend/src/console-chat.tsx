import { lazy, Suspense } from "react";
import { useQuery } from "@tanstack/react-query";
import { api, type Character } from "./lib/api";
import { matchesChatSearch } from "./lib/chat-categories";
import { ChatFilterControls, useChatDisplay } from "./chat-filters";

const GameChat = lazy(() => import("./chat"));
const ConsoleInbox = lazy(() => import("./console-inbox"));

type Announcement = {
  id: number;
  at: number;
  server: string;
  name: string;
  reporters: { id: number; name: string }[];
};

function UniqueAnnouncements({ character, search }: { character?: number; search: string }) {
  const path = character === undefined ? "/api/console/uniques" : `/api/console/uniques?character=${character}`;
  const query = useQuery({
    queryKey: ["console-uniques", character ?? "all"],
    queryFn: () => api<{ announcements: Announcement[] }>(path),
    meta: { characterAccess: true },
    refetchInterval: 5000,
  });
  const shown = query.data?.announcements.filter((row) => matchesChatSearch(
    search, row.name, row.server, ...row.reporters.map((reporter) => reporter.name),
  )) ?? [];
  return <section aria-label="Unique announcements">
    <h3>Unique announcements</h3>
    {query.error ? <p role="alert">{query.error.message}</p>
      : query.isPending ? <p role="status">Loading Unique announcements…</p>
      : shown.length ? <ol className="console-entries">
        {shown.map(({ id, at, server, name, reporters }) => <li key={id}>
          <time dateTime={new Date(at * 1000).toISOString()}>{new Date(at * 1000).toLocaleTimeString()}</time>
          <strong>{name}</strong>
          <span>{server}</span>
          <span title={reporters.map((reporter) => reporter.name).join(", ")}>
            {reporters.length === 1 ? `Seen by ${reporters[0].name}` : `Seen by ${reporters.length} characters`}
          </span>
        </li>)}
      </ol> : <p>{search.trim() ? "No Unique announcements match the current search." : "No recent Unique announcements."}</p>}
  </section>;
}

export default function ConsoleChat({ members, character, reporter, onReporter }: {
  members: Character[]; character?: number; reporter: string; onReporter: (reporter: string) => void;
}) {
  const display = useChatDisplay();
  const selected = members.find((member) => character === undefined
    ? String(member.id) === reporter : member.id === character);
  return <div className="stack" lang="en">
    {character === undefined && <label className="actions">
      Character
      <select value={selected?.id ?? ""} onChange={(event) => onReporter(event.target.value)}>
        <option value="">All characters</option>
        {members.map((member) => <option key={member.id} value={member.id}>
          {member.server} · {member.name}
        </option>)}
      </select>
    </label>}
    <ChatFilterControls display={display} />
    {display.filter.categories.includes("unique") &&
      <UniqueAnnouncements character={character ?? selected?.id} search={display.filter.search} />}
    {selected?.access === "owner" ? (
      <Suspense fallback={<p role="status">Opening game chat…</p>}>
        <GameChat key={selected.id} character={String(selected.id)} compact filter={display.filter} />
      </Suspense>
    ) : character === undefined && !selected && members.some((member) => member.access === "owner") ? (
      <Suspense fallback={<p role="status">Opening game chat…</p>}>
        <ConsoleInbox filter={display.filter} onReporter={onReporter} />
      </Suspense>
    ) : <p>Encrypted chat is available to the character owner.</p>}
  </div>;
}
