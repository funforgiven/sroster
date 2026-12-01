import { useDeferredValue, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { ItemCard } from "./item-card";
import { api, type Character, type Item } from "./lib/api";
import { profileLabel } from "./native-selection";
import { RequestErrorText } from "./request-error-text";

type FilterRule = {
  id: number; stall: boolean | null; consignment: boolean | null;
  stall_price: string | null; consignment_price: string | null; quantity: number | null;
};
type Row = { item: Item; filter_rule: FilterRule | null };
type ItemState = "empty" | "unavailable";
type Snapshot = {
  status: "ready" | "unavailable"; at: number | null; fresh: boolean; profile: string | null;
  item_settings: { stall: ItemState; consignment: ItemState };
  rules_status: "ready" | "waiting" | "unavailable"; rules_at: number | null;
  total: number | null; rows: Row[] | null;
};

const columns = {
  slot: "Slot", name: "Item", quantity: "Quantity", stall: "Stall filter", consignment: "Consignment filter",
  stall_price: "Stall filter price", consignment_price: "Consignment filter price",
} as const;
type Column = keyof typeof columns;
const columnKeys = Object.keys(columns) as Column[];
const flag = (value: boolean | null | undefined) => value == null ? "—" : value ? "Yes" : "No";
const gold = (value: string | null | undefined) => value == null ? "—" : BigInt(value).toLocaleString();

export function StallInventory({ id, character, onRule }: {
  id: string; character: Character; onRule: (model: number) => void;
}) {
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<{ column: Column; descending: boolean }>({ column: "slot", descending: false });
  const term = useDeferredValue(query.trim());
  const params = new URLSearchParams({ q: term, sort: sort.column, descending: String(sort.descending) });
  const request = useQuery({
    queryKey: ["stall-inventory", id, term, sort.column, sort.descending],
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<Snapshot>(`/api/characters/${encodeURIComponent(id)}/stall-inventory?${params}`, { signal }),
    refetchInterval: 15000,
  });
  const page = request.error ? undefined : request.data;
  const rows = page?.rows ?? [];

  return <section className="panel stack" aria-label="Stall inventory">
    <h2>Carried items</h2>
    <div className="actions">
      <label>Item name, code or ID{" "}<input type="search" value={query} maxLength={120}
        onChange={(event) => setQuery(event.target.value)} /></label>
      <Button variant="outline" disabled={request.isFetching} onClick={() => void request.refetch()}>Refresh view</Button>
    </div>
    {request.error ? <p role="alert"><RequestErrorText error={request.error} /></p> : !page ? <p role="status">Loading stall inventory…</p> : <>
      {page.status === "unavailable" ? <p>The current publisher has no bag observation.</p> : <>
        <p role="status">{page.at !== null && <>Sampled {new Date(page.at * 1000).toLocaleString()} · </>}
          {rows.length.toLocaleString()} {rows.length === 1 ? "item" : "items"}{page.fresh ? "" : " · stale"}</p>
        <p>{page.rules_status === "waiting" ? "Waiting for the saved item filter."
          : page.rules_status === "unavailable" ? "Saved item filter unavailable."
          : "Filter rules apply to matching item types across the character’s bag."}</p>
      </>}
      {page.profile !== null && <h3>{profileLabel(page.profile)}</h3>}
      <dl className="measurements">
        <div><dt>Item-specific stall settings</dt><dd>{page.item_settings.stall === "empty" ? "None saved" : "Unavailable"}</dd></div>
        <div><dt>Item-specific consignment settings</dt><dd>{page.item_settings.consignment === "empty" ? "None saved" : "Unavailable"}</dd></div>
      </dl>
    </>}
    <div className="table-scroll"><table aria-busy={request.isFetching || term !== query.trim()}>
        <thead><tr>{columnKeys.map((column) => <th key={column} scope="col" aria-sort={sort.column === column
          ? sort.descending ? "descending" : "ascending" : undefined}>
          <button type="button" className="item-name" onClick={() => setSort({ column,
            descending: sort.column === column && !sort.descending })}>{columns[column]}</button>
        </th>)}<th scope="col">Actions</th></tr></thead>
        <tbody>{rows.map(({ item, filter_rule: rule }) => <tr key={item.slot}>
          <td>{item.slot}</td><th scope="row" title={item.code}><ItemCard item={item}
            target={{ character: character.id, source: "carried", index: item.slot }} /></th>
          <td>{item.quantity?.toLocaleString() ?? "—"}</td>
          <td>{flag(rule?.stall)}</td><td>{flag(rule?.consignment)}</td>
          <td>{gold(rule?.stall_price)}</td><td>{gold(rule?.consignment_price)}</td>
          <td>{rule && <Button size="sm" variant="outline" onClick={() => onRule(rule.id)}
            aria-label={`Open filter rule for ${item.name}, slot ${item.slot}`}>Open filter rule</Button>}</td>
        </tr>)}</tbody>
    </table></div>
    {rows.length === 0 && page?.status === "ready" && (
      <p>{page.total === 0 ? "No carried items reported." : "No carried items match this search."}</p>
    )}
  </section>;
}
