import { useDeferredValue, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { ItemCard } from "./item-card";
import { api, type Character, type Item } from "./lib/api";
import { useLiveView, type StallInventoryFilter } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { stallCopy } from "./lib/stall-copy";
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
  slot: "slot", name: "item", quantity: "quantity", stall: "stallRule", consignment: "consignmentRule",
  stall_price: "stall_price", consignment_price: "consignment_price",
} as const satisfies Record<StallInventoryFilter["sort"], keyof typeof stallCopy>;
type Column = StallInventoryFilter["sort"];
const columnKeys = Object.keys(columns) as Column[];

export function StallInventory({ id, character, onRule }: {
  id: string; character: Character; onRule: (model: number) => void;
}) {
  const t = useCopy(stallCopy);
  const locale = useLocale();
  const flag = (value: boolean | null | undefined) => value == null ? "—" : t(value ? "yes" : "no");
  const gold = (value: string | null | undefined) => value == null ? "—" : BigInt(value).toLocaleString(locale);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<{ column: Column; descending: boolean }>({ column: "slot", descending: false });
  const term = useDeferredValue(query.trim());
  const filter = { q: term, sort: sort.column, descending: sort.descending } satisfies StallInventoryFilter;
  const queryKey = ["stall-inventory", id, filter] as const;
  const live = useLiveView({ topic: "stall_inventory", character: character.id, filter }, queryKey, true);
  const params = new URLSearchParams({ ...filter, descending: String(filter.descending) });
  const request = useQuery({
    queryKey,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<Snapshot>(`/api/characters/${encodeURIComponent(id)}/stall-inventory?${params}`, { signal }),
    refetchInterval: live ? false : 15000,
  });
  const page = request.error ? undefined : request.data;
  const rows = page?.rows ?? [];

  return <section className="panel stack" aria-label={t("inventoryRegion")}>
    <h2>{t("inventoryTitle")}</h2>
    <div className="actions">
      <label>{t("query")}{" "}<input type="search" value={query} maxLength={120}
        onChange={(event) => setQuery(event.target.value)} /></label>
      <Button variant="outline" disabled={request.isFetching} onClick={() => void request.refetch()}>{t("refresh")}</Button>
    </div>
    {request.error ? <p role="alert"><RequestErrorText error={request.error} /></p> : !page ? <p role="status">{t("loadingInventory")}</p> : <>
      {page.status === "unavailable" ? <p>{t("noBag")}</p> : <>
        <p role="status">{page.at !== null && <>{t("sampled", { time: new Date(page.at * 1000).toLocaleString(locale) })} · </>}
          {t(rows.length === 1 ? "itemOne" : "itemMany", { count: rows.length.toLocaleString(locale) })}{!page.fresh && <> · {t("stale")}</>}</p>
        <p>{t(page.rules_status === "waiting" ? "waitingFilter" : page.rules_status === "unavailable" ? "unavailableFilter" : "ruleHelp")}</p>
      </>}
      {page.profile !== null && <h3>{profileLabel(page.profile, locale)}</h3>}
      <dl className="measurements">
        <div><dt>{t("itemStallSettings")}</dt><dd>{t(page.item_settings.stall === "empty" ? "noneSaved" : "unavailable")}</dd></div>
        <div><dt>{t("itemConsignmentSettings")}</dt><dd>{t(page.item_settings.consignment === "empty" ? "noneSaved" : "unavailable")}</dd></div>
      </dl>
    </>}
    <div className="table-scroll"><table aria-busy={request.isFetching || term !== query.trim()}>
        <thead><tr>{columnKeys.map((column) => <th key={column} scope="col" aria-sort={sort.column === column
          ? sort.descending ? "descending" : "ascending" : undefined}>
          <button type="button" className="item-name" onClick={() => setSort({ column,
            descending: sort.column === column && !sort.descending })}>{t(columns[column])}</button>
        </th>)}<th scope="col">{t("actions")}</th></tr></thead>
        <tbody>{rows.map(({ item, filter_rule: rule }) => <tr key={item.slot}>
          <td>{item.slot}</td><th scope="row" title={item.code}><ItemCard item={item}
            target={{ character: character.id, source: "carried", index: item.slot }} /></th>
          <td>{item.quantity?.toLocaleString(locale) ?? "—"}</td>
          <td>{flag(rule?.stall)}</td><td>{flag(rule?.consignment)}</td>
          <td>{gold(rule?.stall_price)}</td><td>{gold(rule?.consignment_price)}</td>
          <td>{rule && <Button size="sm" variant="outline" onClick={() => onRule(rule.id)}
            aria-label={t("openItemRule", { item: item.name, slot: String(item.slot) })}>{t("openRule")}</Button>}</td>
        </tr>)}</tbody>
    </table></div>
    {rows.length === 0 && page?.status === "ready" && (
      <p>{t(page.total === 0 ? "noItems" : "noMatch")}</p>
    )}
  </section>;
}
