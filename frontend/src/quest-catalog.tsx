import { useState, type FormEvent } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";

type QuestTarget = { code: string; name: string | null };
type CatalogQuest = { id: number; code: string; name: string; level: number | null;
  npcs: QuestTarget[]; monsters: QuestTarget[] };
type CatalogPage = {
  status: "unavailable" | "waiting" | "ready";
  at: number | null; revision: string | null; fresh: boolean;
  total: number; rows: CatalogQuest[]; next_offset: number | null;
};
const columns = { id: "ID", name: "Name", npc: "NPC", monster: "Monster", level: "Level" };
type Sort = keyof typeof columns;

export function targetLabel(targets: QuestTarget[]) {
  return targets.map((target) => target.name ?? target.code).join(", ");
}

export function useQuestCatalog(id: string, filter: Record<string, string>) {
  const query = new URLSearchParams(filter).toString();
  return useQuery({
    queryKey: ["quest-catalog", id, query],
    queryFn: ({ signal }) => api<CatalogPage>(`/api/characters/${encodeURIComponent(id)}/quest-catalog?${query}`, { signal }),
    meta: { characterAccess: true },
    refetchInterval: 10000,
  });
}

export function AllQuests({ id }: { id: string }) {
  const [draft, setDraft] = useState("");
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState<Sort>("id");
  const [direction, setDirection] = useState<"asc" | "desc">("asc");
  const [offset, setOffset] = useState(0);
  const catalog = useQuestCatalog(id, { q: search, sort, direction, offset: String(offset) });
  const page = catalog.data;
  function applySearch(event: FormEvent) {
    event.preventDefault();
    setSearch(draft.trim());
    setOffset(0);
  }
  function changeSort(column: Sort) {
    setDirection(sort === column && direction === "asc" ? "desc" : "asc");
    setSort(column);
    setOffset(0);
  }
  return <section className="panel stack">
    <h2>Quest catalog</h2>
    <form className="actions" onSubmit={applySearch}>
      <label>Search quests
        <input value={draft} maxLength={160} placeholder="Name, NPC, monster or ID"
          onChange={(event) => setDraft(event.target.value)} />
      </label>
      <Button type="submit">Search</Button>
      <Button type="button" variant="outline" disabled={!draft && !search} onClick={() => {
        setDraft("");
        setSearch("");
        setOffset(0);
      }}>Clear</Button>
      <Button type="button" variant="outline" disabled={catalog.isFetching}
        onClick={() => void catalog.refetch()}>Update</Button>
    </form>
    {catalog.error ? <p role="alert">{catalog.error.message}</p>
      : !page ? <p role="status">Loading quest catalog…</p>
      : page.status === "waiting" ? <p role="status">Waiting for the catalog from this publisher.</p>
      : page.status === "unavailable" ? <p>Quest catalog unavailable for this character.</p>
      : <>
        <p className="muted">{page.total.toLocaleString()} {page.total === 1 ? "quest" : "quests"}
          {!page.fresh && " · Last observed, reporter stale"}</p>
        {page.rows.length ? <div className="table-scroll"><table>
          <thead><tr>{(Object.keys(columns) as Sort[]).map((column) => (
            <th key={column} scope="col" aria-sort={sort === column ? direction === "asc" ? "ascending" : "descending" : undefined}>
              <button type="button" className="item-name" onClick={() => changeSort(column)}>{columns[column]}</button>
            </th>
          ))}</tr></thead>
          <tbody>{page.rows.map((quest) => <tr key={quest.id}>
            <td>{quest.id}</td><th scope="row" title={quest.code}>{quest.name}</th>
            <td>{targetLabel(quest.npcs) || "—"}</td><td>{targetLabel(quest.monsters) || "—"}</td><td>{quest.level ?? "—"}</td>
          </tr>)}</tbody>
        </table></div> : <p>{search ? "No quests match this search."
          : offset ? "No quests on this page." : "No quests reported in this catalog."}</p>}
        {(offset > 0 || page.next_offset !== null) && <div className="actions">
          <Button variant="outline" disabled={offset === 0} onClick={() => setOffset(Math.max(0, offset - 50))}>Previous</Button>
          {page.rows.length > 0 && <span>{offset + 1}–{offset + page.rows.length} of {page.total}</span>}
          <Button variant="outline" disabled={page.next_offset === null}
            onClick={() => { if (page.next_offset !== null) setOffset(page.next_offset); }}>Next</Button>
        </div>}
      </>}
  </section>;
}
