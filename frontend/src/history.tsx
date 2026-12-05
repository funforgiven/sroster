import { lazy, Suspense } from "react";
const GuildStorage = lazy(() => import("./guild-storage"));
const GoldHistoryView = lazy(() => import("./gold-history"));
const Statistics = lazy(() => import("./statistics"));
const DailySummary = lazy(() =>
  import("./daily-summary").then((m) => ({ default: m.DailySummary })),
);
import { useEffect, useState, type FormEvent } from "react";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { readableQueryData, api } from "./lib/api";
import { useCharacterChoices } from "./lib/character-choices";
import { useHistoryMarks, type Mark } from "./history-mark";
import type { ItemCategory } from "./lib/item-categories";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { eventDetailCopy, eventFilterCopy, historyCopy, historyItemCopy } from "./lib/history-copy";
import { journalRefreshDelay, minJournalRefreshMs, type JournalPage } from "./lib/history-page";
import { ItemCard } from "./item-card";
import { useSession } from "./lib/session";
import { Button } from "./components/ui/button";

import {
  describe,
  describePartyLoot,
  eventKindLabel,
  eventKinds,
  levelDuration,
  type HistoryEvent,
} from "./lib/history-events";
import { RequestErrorText } from "./request-error-text";
import { GroupedCharacterSelect } from "./roster-character-choices";
import { DeathRecapDialog } from "./death-recap";

const journals = {
  Events: {
    label: "events",
    kind: "all",
    range: "7d",
    filter: "whatHappened",
    choices: null,
    columns: ["event", "details"],
    empty: "noEvents",
  },
  Levels: {
    label: "levels",
    kind: "levels",
    range: "30d",
    filter: "progression",
    choices: [["levels", "levelUps"], ["level_up", "character"], ["job_level_up", "job"]],
    columns: ["reached", "timeTaken"],
    empty: "noLevels",
  },
  Drops: {
    label: "drops",
    kind: "drops",
    range: "7d",
    filter: "dropSource",
    choices: [["drops", "allDrops"], ["rare_drop", "rare"], ["equipment_drops", "equipment"], ["party_loot", "partyDistribution"]],
    columns: ["item", "itemType", "model", "drop"],
    empty: "noDrops",
  },
  Deaths: {
    label: "deaths",
    kind: "death",
    range: "30d",
    filter: null,
    choices: null,
    columns: ["whatHappened"],
    empty: "noDeaths",
  },
} as const;
type Journal = keyof typeof journals;
const views = [
  ["events", "events"],
  ["drops", "drops"],
  ["levels", "levels"],
  ["deaths", "deaths"],
  ["guild-storage", "guildStorage"],
  ["gold", "gold"],
  ["summary", "summary"],
] as const;
const itemCategoryIds = Object.keys(historyItemCopy) as ItemCategory[];
const ranges = [["24h", "hours24"], ["7d", "days7"], ["30d", "days30"], ["all", "allTime"]] as const;
const eventFilters = Object.keys(eventFilterCopy) as (keyof typeof eventFilterCopy)[];
const individualEvents = eventKinds.filter((kind) => !Object.hasOwn(eventFilterCopy, kind));

function JournalCells({ view, event }: { view: Journal; event: HistoryEvent }) {
  const locale = useLocale();
  const t = useCopy(historyCopy);
  const detail = useCopy(eventDetailCopy);
  const itemType = useCopy(historyItemCopy);
  if (view === "Deaths")
    return <td>
      <div className="list-row list-row-center">
        <span>{t("died")}{event.label && <> · {event.label}</>}</span>
        {event.has_death_recap && (
          <div className="actions">
            <DeathRecapDialog event={event.id} character={event.character} />
          </div>
        )}
      </div>
    </td>;
  if (view === "Levels")
    return (
      <>
        <td>
          {detail(event.kind === "job_level_up" ? "jobLevel" : "level", { number: String(event.amount ?? "—") })}
        </td>
        <td>{levelDuration(event.elapsed_seconds, locale) ?? t("unknown")}</td>
      </>
    );
  if (view === "Drops" && event.party_loot) {
    const loot = event.party_loot;
    return (
      <>
        <td>{event.label ?? t("unknownItem")}</td>
        <td>{loot.category ? itemType(loot.category) : t("unknown")}</td>
        <td>{event.amount ?? t("unknown")}</td>
        <td>{describePartyLoot(loot, locale)}</td>
      </>
    );
  }
  if (view === "Drops") {
    const { blue_options, blue_attributes, stat_rolls, stat_values, ...facts } = event.drop_item?.facts ?? {};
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
              name: event.label ?? t("unknownItem"),
              name_known: event.label == null ? false : undefined,
              model: event.amount,
              category: event.drop_item?.category,
              blue_options,
              blue_attributes,
              stat_rolls,
              stat_values,
              facts,
              rare: event.kind === "rare_drop",
            }}
          />
        </td>
        <td>
          {event.drop_item?.category
            ? itemType(event.drop_item.category)
            : t("unknown")}
        </td>
        <td>{event.amount ?? t("unknown")}</td>
        <td>{t(event.kind === "rare_drop" ? "rare" : "standard")}</td>
      </>
    );
  }
  return (
    <>
      <td>{eventKindLabel(event.kind, locale)}</td>
      <td>{describe(event, locale)}</td>
    </>
  );
}

export function History() {
  const t = useCopy(historyCopy);
  const { view = "events", character, mark, date } = useSearch({ from: "/history" });
  const navigate = useNavigate({ from: "/history" });
  return (
    <>
      <div className="page-header">
        <div>
          <h1>{t("history")}</h1>
        </div>
      </div>
      <div className="tab-strip history-views" role="group" aria-label={t("views")}>
        {views.map(([value, label]) => (
          <Button
            key={value}
            variant="ghost"
            aria-pressed={view === value}
            onClick={() => void navigate({
              to: "/history",
              search: (old) => ({ ...old, view: value, character: undefined, date: value === "summary" ? old.date : undefined }),
            })}
          >
            {t(label)}
          </Button>
        ))}
      </div>
      {view === "guild-storage" ? (
        <Suspense fallback={<p role="status">{t("loadingGuild")}</p>}>
          <GuildStorage />
        </Suspense>
      ) : view === "gold" ? (
        <Suspense fallback={<p role="status">{t("loadingGold")}</p>}>
          <GoldHistoryView key={character ?? "roster"} character={character} />
        </Suspense>
      ) : view === "summary" ? (
        <Suspense fallback={<p role="status">{t("loadingSummary")}</p>}>
          <DailySummary date={date} onDateChange={(next) => void navigate({
            to: "/history", search: (old) => ({ ...old, view: "summary", date: next }),
          })} />
        </Suspense>
      ) : (
        <EventHistory key={view}
          view={view === "drops" ? "Drops" : view === "levels" ? "Levels" : view === "deaths" ? "Deaths" : "Events"}
          mark={view === "deaths" ? undefined : mark} onMarkChange={(next) => void navigate({
            to: "/history", search: (old) => ({ ...old, mark: next }), replace: true,
          })} />
      )}
    </>
  );
}

function MarkedStatistics({ mark }: { mark: Mark }) {
  const t = useCopy(historyCopy);
  const locale = useLocale();
  const [id, setId] = useState(mark.characters[0].id);
  const selected = mark.characters.some((c) => c.id === id)
    ? id
    : mark.characters[0].id;
  return (
    <div className="marked-charts">
      {mark.characters.length > 1 && (
        <label lang={locale}>
          {t("chartCharacter")}{" "}
          <GroupedCharacterSelect characters={mark.characters}
            value={selected}
            onChange={(e) => setId(Number(e.target.value))}
          />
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
  const locale = useLocale();
  const t = useCopy(historyCopy);
  const itemType = useCopy(historyItemCopy);
  const eventFilter = useCopy(eventFilterCopy);
  const journal = journals[view];
  const drops = view === "Drops";
  const deaths = view === "Deaths";
  const session = useSession();
  const cache = useQueryClient();
  const [confirm, setConfirm] = useState<string>();
  const marks = useHistoryMarks(active && !deaths);
  const markData = readableQueryData(marks);
  const availableMarks = markData?.marks.filter((entry) =>
    characterId === undefined || entry.characters.some((character) => character.id === characterId),
  ) ?? [];
  const selectedMark = availableMarks.find((m) => m.id === mark);
  const confirmingMark = selectedMark ? JSON.stringify([selectedMark.id, selectedMark.at]) : undefined;
  const confirmed = confirmingMark !== undefined && confirmingMark === confirm;
  const readAllowed = !mark || selectedMark !== undefined;
  const markScope = selectedMark ? [selectedMark.at, selectedMark.characters.map(({ id }) => id)] : null;
  function chooseMark(nextMark?: string) {
    setPages([]);
    setConfirm(undefined);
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
  const [range, setRange] = useState<string>(journal.range);
  const [kind, setKind] = useState<string>(journal.kind);
  const [category, setCategory] = useState<ItemCategory>("all");
  const [characterFilter, setCharacterFilter] = useState("");
  const choices = useCharacterChoices(active && characterId === undefined);
  const characterChoices = readableQueryData(choices);
  const availableCharacters = mark ? selectedMark?.characters : characterChoices?.characters;
  const selectionRevoked = characterId === undefined && characterFilter !== "" && !!characterChoices
    && !characterChoices.characters.some(({ id }) => String(id) === characterFilter);
  const outsideMark = !!selectedMark && !selectedMark.characters.some(({ id }) => String(id) === characterFilter);
  const character = characterId !== undefined ? String(characterId)
    : selectionRevoked || outsideMark ? "" : characterFilter;
  useEffect(() => {
    if (selectionRevoked) setCharacterFilter("");
  }, [selectionRevoked]);
  const [text, setText] = useState("");
  const [q, setQ] = useState("");
  const pageScope = JSON.stringify([mark, markScope, character]);
  const [pagination, setPagination] = useState<{ scope: string; pages: string[] }>({ scope: pageScope, pages: [] });
  const pages = pagination.scope === pageScope ? pagination.pages : [];
  function setPages(next: string[]) { setPagination({ scope: pageScope, pages: next }); }
  const cursor = pages[pages.length - 1];
  const params = new URLSearchParams({ range, kind });
  if (q) params.set(drops ? "item" : "q", q);
  if (drops && category !== "all") params.set("item_type", category);
  if (mark) params.set("mark", mark);
  if (character) params.set("character", character);
  if (cursor) params.set("before", cursor);
  const scope = session.data?.cache_scope ?? null;
  const query = params.toString();
  const headKey = [deaths ? "death-history-head" : "history-head", scope, character];
  const headOpen = active && scope !== null && (!cursor || deaths) && readAllowed;
  const live = useLiveView({
    topic: deaths ? "death_history_head" : "history_head",
    character: character ? Number(character) : null,
  }, headKey, headOpen);
  const version = useQuery<{ latest_id: number | null }>({
    queryKey: headKey, enabled: false, meta: { characterAccess: true },
  }).data;
  const historyKey = ["history", scope, query, pageScope];
  const history = useQuery({
    meta: { characterAccess: true },
    queryKey: historyKey,
    queryFn: async ({ signal }) => {
      const page = await api<JournalPage>("/api/history?" + query, { signal, cacheScope: scope });
      return { ...page, receivedAt: Date.now() };
    },
    enabled: active && scope !== null && readAllowed,
    refetchInterval: ({ state }) => {
      if (!active || scope === null || !readAllowed) return false;
      if (state.error) return 10000;
      const due = state.data ? journalRefreshDelay([state.data], range, Boolean(mark)) : false;
      return headOpen && !live ? Math.min(due || 10000, 10000) : due;
    },
    refetchOnWindowFocus: ({ state }) => (headOpen && !live) ||
      (state.data != null && journalRefreshDelay([state.data], range, Boolean(mark)) === minJournalRefreshMs),
  });
  useEffect(() => {
    if (!live || !version) return;
    const activePage = { queryKey: ["history", scope, query, pageScope], exact: true };
    let current = true;
    void cache.cancelQueries(activePage).then(() => {
      if (current) void cache.invalidateQueries(activePage);
    });
    return () => { current = false; };
  }, [cache, live, pageScope, query, scope, version]);
  function search(e: FormEvent) {
    e.preventDefault();
    setQ(text.trim());
    setPages([]);
  }
  const page = readAllowed ? readableQueryData(history) : undefined;
  const searchLabel = t(drops ? "searchItems" : deaths ? "searchDeaths" : "searchEvents");
  return (
    <>
      {!deaths && !markData && marks.error && <p role="alert"><RequestErrorText error={marks.error} /></p>}
      {selectedMark && (
        <div className="actions" lang={locale}>
          <p>
            {t("sinceNamedMark", { name: selectedMark.name })} ·{" "}
            {selectedMark.characters.map((c) => c.name).join(", ")}
          </p>
          <Button
            variant="outline"
            disabled={remove.isPending}
            onClick={() =>
              confirmed ? remove.mutate(selectedMark.id) : setConfirm(confirmingMark)
            }
          >
            {t(confirmed ? "confirmMarkDeletion" : "deleteMark")}
          </Button>
          {confirmed && (
            <Button variant="outline" onClick={() => setConfirm(undefined)}>
              {t("cancel")}
            </Button>
          )}
          {remove.error && <span role="alert"><RequestErrorText error={remove.error} /></span>}
        </div>
      )}
      {selectedMark && characterId === undefined && (
        <MarkedStatistics key={selectedMark.id} mark={selectedMark} />
      )}
      <section className="data-card" lang={locale}>
        <form className="data-card-toolbar" onSubmit={search}>
          {journal.filter && <label>
            {t(journal.filter)}{" "}
            <select
              value={kind}
              onChange={(e) => {
                setKind(e.target.value);
                setPages([]);
              }}
            >
              {journal.choices === null ? <>
                {eventFilters.map((id) => <option key={id} value={id}>{eventFilter(id)}</option>)}
                <optgroup label={t("specificEvents")}>
                  {individualEvents.map((id) => <option key={id} value={id}>{eventKindLabel(id, locale)}</option>)}
                </optgroup>
              </> : journal.choices.map(([id, label]) => <option key={id} value={id}>{t(label)}</option>)}
            </select>
          </label>}
          {deaths ? <div className="segmented" role="group" aria-label={t("period")}>
            {ranges.map(([value, label]) => (
              <Button key={value} type="button" variant="ghost"
                aria-pressed={range === value} onClick={() => {
                  setRange(value);
                  setPages([]);
                }}>
                {t(label)}
              </Button>
            ))}
          </div> : <label>
            {t("period")}{" "}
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
              {ranges.map(([value, label]) => <option key={value} value={value}>{t(label)}</option>)}
              {mark && !selectedMark && (
                <option value={mark}>{t("selectedMark")}</option>
              )}
              {availableMarks.length > 0 && (
                <optgroup label={t("sinceMark")}>
                  {availableMarks.map((m) => (
                    <option key={m.id} value={m.id}>
                      {m.name} · {new Date(m.at * 1000).toLocaleString(locale)}
                    </option>
                  ))}
                </optgroup>
              )}
            </select>
          </label>}
          {drops && (
            <label>
              {t("itemType")}{" "}
              <select
                value={category}
                onChange={(e) => {
                  setCategory(e.target.value as ItemCategory);
                  setPages([]);
                }}
              >
                {itemCategoryIds.map((id) => <option key={id} value={id}>{itemType(id)}</option>)}
              </select>
            </label>
          )}
          {characterId === undefined && <label>
            {t("character")}{" "}
            <GroupedCharacterSelect characters={availableCharacters}
              value={character}
              onChange={(e) => {
                setCharacterFilter(e.target.value);
                setPages([]);
              }}
            >
              <option value="">{t("allCharacters")}</option>
            </GroupedCharacterSelect>
          </label>}
          <div className="filter-search">
            <input
              type="search"
              aria-label={searchLabel}
              placeholder={searchLabel}
              maxLength={120}
              value={text}
              onChange={(e) => setText(e.target.value)}
            />
          </div>
          <Button type="submit" variant="outline">{t("search")}</Button>
          {deaths && page?.total != null && (
            <output className="muted">
              {t(page.total === 1 ? "deathCountOne" : "deathCount", {
                count: page.total.toLocaleString(locale),
              })}
            </output>
          )}
        </form>
        {!mark && characterId === undefined && !characterChoices && choices.isError && (
          <p className="data-card-empty" role="alert"><RequestErrorText error={choices.error} /></p>
        )}
        {!readAllowed && marks.isSuccess ? (
          <p className="data-card-empty" role="alert"><RequestErrorText error="Mark unavailable." /></p>
        ) : !page && history.isError ? (
          <p className="data-card-empty" role="alert"><RequestErrorText error={history.error} /></p>
        ) : !page ? (
          <p className="data-card-empty" role="status" lang={locale}>{t("loadingHistory")}</p>
        ) : page.events.length ? (
          <div className="table-scroll" tabIndex={0} role="region" aria-label={t(journal.label)}>
            <table>
              <thead>
                <tr>
                  <th scope="col">{t("when")}</th>
                  <th scope="col">{t("character")}</th>
                  {journal.columns.map((label) => (
                    <th key={label} scope="col">{t(label)}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {page.events.map((e) => (
                  <tr key={e.id}>
                    <td>{new Date(e.at * 1000).toLocaleString(locale)}</td>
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
          <p className="data-card-empty" lang={locale}>{t(journal.empty)}</p>
        )}
      </section>
      {readAllowed && (pages.length > 0 || page?.next) && (
        <nav className="actions" lang={locale} aria-label={t("pages")}>
          <Button
            variant="outline"
            disabled={!pages.length}
            onClick={() => setPages(pages.slice(0, -1))}
          >
            {t("newer")}
          </Button>
          <Button
            variant="outline"
            disabled={!page?.next}
            onClick={() => {
              if (page?.next) setPages([...pages, page.next]);
            }}
          >
            {t("older")}
          </Button>
        </nav>
      )}
    </>
  );
}
