import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { ItemCard } from "./item-card";
import { api, type Character, type Item } from "./lib/api";
import { profileLabel } from "./native-selection";

type FilterRule = {
  id: number; stall: boolean | null; consignment: boolean | null;
  stall_price: string | null; consignment_price: string | null; quantity: number | null;
};
type Row = { item: Item; filter_rule: FilterRule | null };
type ItemState = "empty" | "unavailable";
type Snapshot = {
  status: "ready" | "unavailable"; at: number | null; fresh: boolean; profile: string | null;
  item_settings: { stall: ItemState; consignment: ItemState };
  rules_status: "ready" | "waiting" | "unavailable"; rules_at: number | null; rows: Row[] | null;
};

const columns = {
  slot: "Slot", name: "Item", quantity: "Quantity", stall: "Stall filter", consignment: "Consignment filter",
  stall_price: "Stall filter price", consignment_price: "Consignment filter price",
} as const;
type Column = keyof typeof columns;
const columnKeys = Object.keys(columns) as Column[];
const flag = (value: boolean | null | undefined) => value == null ? "—" : value ? "Yes" : "No";
const gold = (value: string | null | undefined) => value == null ? "—" : BigInt(value).toLocaleString();

function sortable(row: Row, column: Column): string | number | bigint | null {
  const { item, filter_rule: rule } = row;
  switch (column) {
    case "slot": return item.slot;
    case "name": return item.name;
    case "quantity": return item.quantity ?? null;
    case "stall": case "consignment": return rule?.[column] == null ? null : Number(rule[column]);
    default: {
      const price = rule?.[column];
      return price == null ? null : BigInt(price);
    }
  }
}

function order(a: Row, b: Row, column: Column, descending: boolean) {
  const left = sortable(a, column);
  const right = sortable(b, column);
  if (left === null || right === null) return Number(left === null) - Number(right === null) || a.item.slot - b.item.slot;
  const result = typeof left === "string" && typeof right === "string" ? left.localeCompare(right)
    : typeof left === "bigint" && typeof right === "bigint" ? Number(left > right) - Number(left < right)
    : Number(left) - Number(right);
  return (descending ? -result : result) || a.item.slot - b.item.slot;
}

export function StallInventory({ id, character, onRule }: {
  id: string; character: Character; onRule: (model: number) => void;
}) {
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<{ column: Column; descending: boolean }>({ column: "slot", descending: false });
  const request = useQuery({
    queryKey: ["stall-inventory", id],
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<Snapshot>(`/api/characters/${encodeURIComponent(id)}/stall-inventory`, { signal }),
    refetchInterval: 15000,
  });
  const page = request.data;
  const term = query.trim().toLowerCase();
  const rows = page?.rows?.filter(({ item }) => !term || item.name.toLowerCase().includes(term)
    || item.code?.toLowerCase().includes(term) || item.model?.toString() === term)
    .sort((a, b) => order(a, b, sort.column, sort.descending)) ?? [];

  return <section className="panel stack" aria-label="Stall inventory">
    <h2>Carried items</h2>
    <div className="actions">
      <label>Item name, code or ID{" "}<input type="search" value={query} maxLength={120}
        onChange={(event) => setQuery(event.target.value)} /></label>
      <Button variant="outline" disabled={request.isFetching} onClick={() => void request.refetch()}>Refresh view</Button>
    </div>
    {request.error ? <p role="alert">{request.error.message}</p> : !page ? <p role="status">Loading stall inventory…</p> : <>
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
      {rows.length > 0 ? <div className="table-scroll"><table>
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
      </table></div> : page.status === "ready" && <p>{term ? "No carried items match this search." : "No carried items reported."}</p>}
    </>}
  </section>;
}
