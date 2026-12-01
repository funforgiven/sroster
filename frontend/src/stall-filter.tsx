import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";

const categoryLabels = {
  gold: "Gold", wearable: "Wearable", potion: "Potion", alchemy: "Alchemy",
  pet: "Pet", quest: "Quest", event: "Event", other: "Other",
};
type Category = keyof typeof categoryLabels;
const sortLabels = {
  id: "Item ID", name: "Name", stall_price: "Stall price", consignment_price: "Consignment price", quantity: "Quantity",
};
type Sort = keyof typeof sortLabels;
type Rule = {
  id: number; code: string | null; name: string | null;
  stall: boolean | null; stall_price: string | null;
  consignment: boolean | null; consignment_price: string | null; quantity: number | null;
};
type Snapshot = {
  status: "unavailable" | "waiting" | "ready";
  at: number | null; fresh: boolean; total: number; rows: Rule[];
  categories: Category[]; previous_offset: number | null; next_offset: number | null;
};

const flag = (value: boolean | null) => value === null ? "—" : value ? "Yes" : "No";
const gold = (value: string | null) => value === null ? "—" : BigInt(value).toLocaleString();

export function StallFilter({ id, revision }: { id: string; revision: string | undefined }) {
  const [input, setInput] = useState("");
  const [search, setSearch] = useState("");
  const [category, setCategory] = useState<Category | "">("");
  const [sort, setSort] = useState<Sort>("id");
  const [descending, setDescending] = useState(false);
  const [offset, setOffset] = useState(0);
  const query = new URLSearchParams({ q: search, sort, descending: String(descending), offset: String(offset) });
  if (category) query.set("category", category);
  const path = `/api/characters/${encodeURIComponent(id)}/stall-rules?${query}`;
  const request = useQuery({
    queryKey: ["stall-rules", id, revision, path], meta: { characterAccess: true },
    queryFn: ({ signal }) => api<Snapshot>(path, { signal }),
    refetchInterval: 15000,
  });
  const page = request.data;

  return <section className="panel stack" aria-label="Saved stall filter">
    <h2>Saved item filter</h2>
    <form className="actions" onSubmit={(event) => {
      event.preventDefault();
      setSearch(input.trim());
      setOffset(0);
    }}>
      <label>Item name, code or ID{" "}<input type="search" maxLength={120} value={input}
        onChange={(event) => setInput(event.target.value)} /></label>
      <Button type="submit">Search</Button>
    </form>
    <div className="actions">
      <label>Category{" "}<select value={category} onChange={(event) => {
        setCategory(event.target.value as Category | "");
        setOffset(0);
      }}>
        <option value="">All</option>
        {category && !page?.categories.includes(category) && <option value={category} disabled>{categoryLabels[category]}</option>}
        {page?.categories.map((value) => <option key={value} value={value}>{categoryLabels[value]}</option>)}
      </select></label>
      <label>Sort by{" "}<select value={sort} onChange={(event) => {
        setSort(event.target.value as Sort);
        setOffset(0);
      }}>
        {Object.entries(sortLabels).map(([value, name]) => <option key={value} value={value}>{name}</option>)}
      </select></label>
      <Button variant="outline" onClick={() => { setDescending(!descending); setOffset(0); }}>
        {descending ? "Descending" : "Ascending"}
      </Button>
      <Button variant="outline" disabled={request.isFetching} onClick={() => void request.refetch()}>Refresh view</Button>
    </div>
    {request.error ? <p role="alert">{request.error.message}</p> : !page || page.status === "waiting" ? (
      <p role="status">Waiting for the saved stall filter…</p>
    ) : page.status === "unavailable" ? <p>Saved stall rules are unavailable from the current publisher.</p> : <>
      <p role="status">{page.total.toLocaleString()} items{page.fresh ? "" : " · stale"}
        {page.at !== null && ` · Sampled ${new Date(page.at * 1000).toLocaleString()}`}</p>
      {page.rows.length ? <div className="table-scroll"><table>
        <thead><tr>
          <th scope="col">ID</th><th scope="col">Item</th><th scope="col">Stall</th><th scope="col">Stall price</th>
          <th scope="col">Consignment</th><th scope="col">Consignment price</th><th scope="col">Quantity</th>
        </tr></thead>
        <tbody>{page.rows.map((row) => <tr key={row.id}>
          <td>{row.id}</td><th scope="row" title={row.code ?? undefined}>{row.name ?? row.code ?? `Item ${row.id}`}</th>
          <td>{flag(row.stall)}</td><td>{gold(row.stall_price)}</td>
          <td>{flag(row.consignment)}</td><td>{gold(row.consignment_price)}</td><td>{row.quantity ?? "—"}</td>
        </tr>)}</tbody>
      </table></div> : <p>No saved items on this page.</p>}
      {(page.previous_offset !== null || page.next_offset !== null) && <nav className="actions" aria-label="Stall filter pages">
        <Button variant="outline" disabled={page.previous_offset === null}
          onClick={() => setOffset(page.previous_offset ?? 0)}>Previous</Button>
        <Button variant="outline" disabled={page.next_offset === null}
          onClick={() => setOffset(page.next_offset ?? offset)}>Next</Button>
      </nav>}
    </>}
  </section>;
}
