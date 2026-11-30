import { lazy, Suspense } from "react";
import { PageTour } from "./guided-tours";
const GuildStorage = lazy(() => import("./guild-storage"));
const GoldHistoryView = lazy(() => import("./gold-history"));
const Statistics = lazy(() => import("./statistics"));
const DailySummary = lazy(() =>
  import("./daily-summary").then((m) => ({ default: m.DailySummary })),
);
import { useState, type FormEvent } from "react";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { api, type Party } from "./lib/api";
import type { Mark } from "./history-mark";
import { itemCategories, type ItemCategory } from "./lib/item-categories";
import { ItemCard } from "./item-card";
import { useSession } from "./lib/session";
import { Button } from "./components/ui/button";

import {
  kinds,
  describe,
  levelDuration,
  type HistoryEvent,
} from "./lib/history-events";

const journals = {
  Events: {
    kind: "all",
    range: "7d",
    filter: "Event",
    choices: kinds,
    columns: ["Event", "Details"],
    empty: "No matching events.",
  },
  Levels: {
    kind: "levels",
    range: "30d",
    filter: "Progression",
    choices: {
      levels: "Level ups",
      level_up: "Character",
      job_level_up: "Job",
    },
    columns: ["Reached", "Time taken"],
    empty: "No level ups in this period.",
  },
  Drops: {
    kind: "drops",
    range: "7d",
    filter: "Drop source",
    choices: {
      drops: "All drops",
      rare_drop: "Rare",
      equipment_drops: "Equipment",
    },
    columns: ["Item", "Item type", "Model", "Drop"],
    empty: "No matching drops in this period.",
  },
};
type Journal = keyof typeof journals;
const views = [
  ["events", "Events"],
  ["drops", "Drops"],
  ["levels", "Levels"],
  ["guild-storage", "Guild storage"],
  ["gold", "Gold"],
  ["summary", "Daily summary"],
] as const;

function JournalCells({ view, event }: { view: Journal; event: HistoryEvent }) {
  if (view === "Levels")
    return (
      <>
        <td>
          {event.kind === "job_level_up" ? "Job level" : "Level"} {event.amount}
        </td>
        <td>{levelDuration(event.elapsed_seconds) ?? "Unknown"}</td>
      </>
    );
  if (view === "Drops")
    return (
      <>
        <td>
          <ItemCard
            target={{
              character: event.character_id,
              source: "drop",
              index: event.id,
            }}
            item={{
              name: event.label ?? "Unknown item",
              model: event.amount,
              category: event.drop_item?.category,
              facts: event.drop_item?.facts,
              rare: event.kind === "rare_drop",
            }}
          />
        </td>
        <td>
          {event.drop_item?.category
            ? itemCategories[event.drop_item.category]
            : "Unknown"}
        </td>
        <td>{event.amount ?? "Unknown"}</td>
        <td>{event.kind === "rare_drop" ? "Rare" : "Standard"}</td>
      </>
    );
  return (
    <>
      <td>{kinds[event.kind]}</td>
      <td>{describe(event)}</td>
    </>
  );
}

export function History() {
  const { view = "events", character, mark } = useSearch({ from: "/history" });
  const navigate = useNavigate({ from: "/history" });
  return (
    <>
      <h1>History</h1>
      <PageTour tour="history" />
      <div className="actions history-views" aria-label="History views">
        {views.map(([value, label]) => (
          <Button
            key={label}
            variant={view === value ? "default" : "outline"}
            aria-pressed={view === value}
            onClick={() => void navigate({
              to: "/history",
              search: (old) => ({ ...old, view: value, character: undefined }),
            })}
          >
            {label}
          </Button>
        ))}
      </div>
      {view === "guild-storage" ? (
        <Suspense fallback={<p role="status">Loading guild storage…</p>}>
          <GuildStorage />
        </Suspense>
      ) : view === "gold" ? (
        <Suspense fallback={<p role="status">Loading gold history…</p>}>
          <GoldHistoryView key={character ?? "roster"} character={character} />
        </Suspense>
      ) : view === "summary" ? (
        <Suspense fallback={<p role="status">Loading daily summary…</p>}>
          <DailySummary />
        </Suspense>
      ) : (
        <EventHistory key={view} view={view === "drops" ? "Drops" : view === "levels" ? "Levels" : "Events"}
          mark={mark} onMarkChange={(next) => void navigate({
            to: "/history", search: (old) => ({ ...old, mark: next }), replace: true,
          })} />
      )}
    </>
  );
}

function MarkedStatistics({ mark }: { mark: Mark }) {
  const [id, setId] = useState(mark.characters[0].id);
  const selected = mark.characters.some((c) => c.id === id)
    ? id
    : mark.characters[0].id;
  return (
    <div className="marked-charts">
      {mark.characters.length > 1 && (
        <label>
          Chart character{" "}
          <select
            value={selected}
            onChange={(e) => setId(Number(e.target.value))}
          >
            {mark.characters.map((c) => (
              <option key={c.id} value={c.id}>
                {c.server} · {c.name}
              </option>
            ))}
          </select>
        </label>
      )}
      <Suspense fallback={null}>
        <Statistics key={selected} id={selected} mark={mark.id} />
      </Suspense>
    </div>
  );
}

export function EventHistory({ view, characterId, mark, onMarkChange, active = true }: {
  view: Journal;
  characterId?: number;
  mark?: string;
  onMarkChange: (mark?: string) => void;
  active?: boolean;
}) {
  const journal = journals[view];
  const drops = view === "Drops";
  const session = useSession();
  const cache = useQueryClient();
  const [confirm, setConfirm] = useState(false);
  const marks = useQuery({
    queryKey: ["history-marks"],
    meta: { characterAccess: true },
    queryFn: () => api<{ marks: Mark[] }>("/api/history/marks"),
    enabled: active,
  });
  const availableMarks = marks.data?.marks.filter((entry) =>
    characterId === undefined || entry.characters.some((character) => character.id === characterId),
  ) ?? [];
  const selectedMark = availableMarks.find((m) => m.id === mark);
  function chooseMark(nextMark?: string) {
    setPagination({ mark: nextMark, pages: [] });
    setConfirm(false);
    onMarkChange(nextMark);
  }
  const remove = useMutation({
    mutationFn: (id: string) =>
      api<void>("/api/history/marks/" + id, {
        method: "DELETE",
        headers: { "X-CSRF-Token": session.data?.csrf_token ?? "" },
      }),
    onSuccess: () => {
      chooseMark();
      void cache.invalidateQueries({ queryKey: ["history-marks"] });
    },
  });
  const [range, setRange] = useState(journal.range);
  const [kind, setKind] = useState(journal.kind);
  const [category, setCategory] = useState<ItemCategory>("all");
  const [characterFilter, setCharacterFilter] = useState("");
  const character = characterId === undefined ? characterFilter : String(characterId);
  const [text, setText] = useState("");
  const [q, setQ] = useState("");
  const [pagination, setPagination] = useState<{ mark?: string; pages: string[] }>({ pages: [] });
  const pages = pagination.mark === mark ? pagination.pages : [];
  function setPages(next: string[]) { setPagination({ mark, pages: next }); }
  const cursor = pages[pages.length - 1];
  const params = new URLSearchParams({ range, kind });
  if (q) params.set(drops ? "item" : "q", q);
  if (drops && category !== "all") params.set("item_type", category);
  if (mark) params.set("mark", mark);
  if (character) params.set("character", character);
  if (cursor) params.set("before", cursor);
  const history = useQuery({
    meta: { characterAccess: true },
    queryKey: [
      "history",
      range,
      mark ?? "",
      kind,
      character,
      category,
      q,
      cursor ?? "",
    ],
    queryFn: () =>
      api<{ events: HistoryEvent[]; next: string | null }>(
        "/api/history?" + params,
      ),
    enabled: active,
    refetchInterval: active && !cursor ? 10000 : false,
  });
  const party = useQuery({
    queryKey: ["party"],
    queryFn: () => api<Party>("/api/party"),
    enabled: active && characterId === undefined,
  });
  function search(e: FormEvent) {
    e.preventDefault();
    setQ(text.trim());
    setPages([]);
  }
  return (
    <>
      <form className="panel actions" onSubmit={search}>
        <label>
          Period{" "}
          <select
            value={mark ?? range}
            onChange={(e) => {
              if (availableMarks.some((m) => m.id === e.target.value))
                chooseMark(e.target.value);
              else {
                setRange(e.target.value);
                chooseMark();
              }
            }}
          >
            <option value="24h">24 hours</option>
            <option value="7d">7 days</option>
            <option value="30d">30 days</option>
            <option value="all">All time</option>
            {mark && !selectedMark && (
              <option value={mark}>Selected mark</option>
            )}
            {availableMarks.length > 0 && (
              <optgroup label="Since mark">
                {availableMarks.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.name} · {new Date(m.at * 1000).toLocaleString()}
                  </option>
                ))}
              </optgroup>
            )}
          </select>
        </label>
        <label>
          {journal.filter}{" "}
          <select
            value={kind}
            onChange={(e) => {
              setKind(e.target.value);
              setPages([]);
            }}
          >
            {Object.entries(journal.choices).map(([v, label]) => (
              <option key={v} value={v}>
                {label}
              </option>
            ))}
          </select>
        </label>
        {drops && (
          <label>
            Item type{" "}
            <select
              value={category}
              onChange={(e) => {
                setCategory(e.target.value as ItemCategory);
                setPages([]);
              }}
            >
              {Object.entries(itemCategories).map(([id, label]) => (
                <option key={id} value={id}>
                  {label}
                </option>
              ))}
            </select>
          </label>
        )}
        {characterId === undefined && <label>
          Character{" "}
          <select
            value={character}
            onChange={(e) => {
              setCharacterFilter(e.target.value);
              setPages([]);
            }}
          >
            <option value="">All characters</option>
            {party.data?.members.map((c) => (
              <option key={c.id} value={c.id}>
                {c.server} · {c.name}
              </option>
            ))}
          </select>
        </label>}
        <label>
          {drops ? "Search items" : "Search events"}{" "}
          <input
            type="search"
            maxLength={120}
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </label>
        <Button type="submit">Search</Button>
      </form>
      {marks.error && <p role="alert">{marks.error.message}</p>}
      {selectedMark && (
        <div className="actions">
          <p>
            Since {selectedMark.name} ·{" "}
            {selectedMark.characters.map((c) => c.name).join(", ")}
          </p>
          <Button
            variant="outline"
            disabled={remove.isPending}
            onClick={() =>
              confirm ? remove.mutate(selectedMark.id) : setConfirm(true)
            }
          >
            {confirm ? "Confirm mark deletion" : "Delete mark"}
          </Button>
          {confirm && (
            <Button variant="outline" onClick={() => setConfirm(false)}>
              Cancel
            </Button>
          )}
          {remove.error && <span role="alert">{remove.error.message}</span>}
        </div>
      )}
      {selectedMark && characterId === undefined && (
        <MarkedStatistics key={selectedMark.id} mark={selectedMark} />
      )}
      {history.isError ? (
        <p role="alert">{history.error.message}</p>
      ) : history.isPending ? (
        <p role="status">Loading history…</p>
      ) : history.data.events.length ? (
        <div className="panel table-scroll">
          <table>
            <thead>
              <tr>
                <th>When</th>
                <th>Character</th>
                {journal.columns.map((label) => (
                  <th key={label}>{label}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {history.data.events.map((e) => (
                <tr key={e.id}>
                  <td>{new Date(e.at * 1000).toLocaleString()}</td>
                  <td>
                    <Link
                      to="/characters/$id"
                      params={{ id: String(e.character_id) }}
                    >
                      {e.character}
                    </Link>
                    <br />
                    <small>{e.server}</small>
                  </td>
                  <JournalCells view={view} event={e} />
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <p>{journal.empty}</p>
      )}
      {(pages.length > 0 || history.data?.next) && (
        <nav className="actions" aria-label="History pages">
          <Button
            variant="outline"
            disabled={!pages.length}
            onClick={() => setPages(pages.slice(0, -1))}
          >
            Newer
          </Button>
          <Button
            variant="outline"
            disabled={!history.data?.next}
            onClick={() => {
              if (history.data?.next) setPages([...pages, history.data.next]);
            }}
          >
            Older
          </Button>
        </nav>
      )}
    </>
  );
}
