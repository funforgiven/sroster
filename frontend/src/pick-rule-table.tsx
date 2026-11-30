import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";

const categories = {
  "": "All items", weapons: "Weapons", shields: "Shields", armor: "Armor",
  accessories: "Accessories", other: "Other items",
};
const flags = {
  "": "All rules", configured: "Any enabled rule", pick: "Pick", pet_pick: "Pet pick",
  sell: "Sell", store: "Store", store_guild: "Store guild",
};
const sorts = { id: "Item ID", name: "Name", level: "Level" };
const columns = ["pick", "pet_pick", "sell", "store", "store_guild"] as const;
const pageSize = 50;

type PickRule = {
  id: number;
  name: string | null;
  code: string | null;
  level: number | null;
} & Record<(typeof columns)[number], boolean | null>;

type Page = {
  status: "unavailable" | "waiting" | "ready";
  at: number | null;
  fresh: boolean;
  total: number;
  rows: PickRule[];
  next_offset: number | null;
};

function flagLabel(value: boolean | null) {
  if (value === null) return "Unavailable";
  return value ? "On" : "Off";
}

export function PickRuleTable({ id, revision }: { id: string; revision: unknown }) {
  const [draft, setDraft] = useState("");
  const [term, setTerm] = useState("");
  const [category, setCategory] = useState("");
  const [flag, setFlag] = useState("");
  const [sort, setSort] = useState("id");
  const [offset, setOffset] = useState(0);
  const filter = new URLSearchParams({ offset: String(offset), limit: String(pageSize), sort });
  if (term) filter.set("q", term);
  if (category) filter.set("category", category);
  if (flag) filter.set("flag", flag);
  const search = filter.toString();
  const request = useQuery({
    queryKey: ["pick-rules", id, revision, search],
    meta: { characterAccess: true },
    queryFn: () => api<Page>(`/api/characters/${encodeURIComponent(id)}/pick-rules?${search}`),
    refetchInterval: 30000,
  });
  const page = request.data;

  return <section className="panel stack" aria-label="Saved item rules">
    <form className="actions" onSubmit={(event) => {
      event.preventDefault();
      setTerm(draft.trim());
      setOffset(0);
    }}>
      <label>Item name, code or ID{" "}<input type="search" maxLength={120} value={draft}
        onChange={(event) => setDraft(event.target.value)} /></label>
      <Button type="submit">Search</Button>
      {term && <Button type="button" variant="outline" onClick={() => {
        setTerm(""); setDraft(""); setOffset(0);
      }}>Clear search</Button>}
    </form>
    <div className="actions">
      <label>Category{" "}<select value={category} onChange={(event) => { setCategory(event.target.value); setOffset(0); }}>
        {Object.entries(categories).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
      </select></label>
      <label>Rule{" "}<select value={flag} onChange={(event) => { setFlag(event.target.value); setOffset(0); }}>
        {Object.entries(flags).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
      </select></label>
      <label>Sort by{" "}<select value={sort} onChange={(event) => { setSort(event.target.value); setOffset(0); }}>
        {Object.entries(sorts).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
      </select></label>
      <Button type="button" variant="outline" disabled={request.isFetching} onClick={() => void request.refetch()}>
        Refresh view
      </Button>
    </div>
    {request.error ? <p role="alert">{request.error.message}</p> : !page ? (
      <p role="status">Loading saved item rules…</p>
    ) : page.status === "waiting" ? <p role="status">Waiting for the latest item rules from phBot.</p>
      : page.status === "unavailable" ? <p>Saved item rules are unavailable from this reporter.</p>
      : <>
        {page.at !== null && <p className="muted">{page.fresh ? "Observed" : "Last observed · reporter stale"}{" "}
          <time dateTime={new Date(page.at * 1000).toISOString()}>{new Date(page.at * 1000).toLocaleString()}</time>
        </p>}
        {page.rows.length ? <div className="table-scroll">
          <table aria-label="Pick filter item rules">
            <thead><tr>
              <th>Item</th><th>ID</th><th>Level</th>
              {columns.map((column) => <th key={column}>{flags[column]}</th>)}
            </tr></thead>
            <tbody>{page.rows.map((row) => <tr key={row.id}>
              <th scope="row" title={row.code ?? undefined}>{row.name ?? row.code ?? `Item ${row.id}`}</th>
              <td>{row.id}</td><td>{row.level ?? "—"}</td>
              {columns.map((column) => <td key={column}>{flagLabel(row[column])}</td>)}
            </tr>)}</tbody>
          </table>
        </div> : <p>No item rules match this page.</p>}
        {(offset > 0 || page.rows.length > 0) && <div className="actions">
          {page.rows.length > 0 && <span>{offset + 1}–{offset + page.rows.length} of {page.total}</span>}
          <Button type="button" variant="outline" disabled={offset === 0}
            onClick={() => setOffset(Math.max(0, offset - pageSize))}>Previous</Button>
          <Button type="button" variant="outline" disabled={page.next_offset === null} onClick={() => {
            if (page.next_offset !== null) setOffset(page.next_offset);
          }}>Next</Button>
        </div>}
      </>}
  </section>;
}
