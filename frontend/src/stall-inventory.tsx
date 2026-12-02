import { useDeferredValue, useId, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { ItemCard } from "./item-card";
import { api, type Character, type Item } from "./lib/api";
import { useLiveView, type StallInventoryFilter } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { currentPageResult } from "./lib/offset-pagination";
import { stallCopy } from "./lib/stall-copy";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";
import {
  ReviewStallRules, StallRuleActions, selectableStallRule, stallRuleFlag, stallRuleGold, useStallRuleSave,
  type StallRule, type StallRuleEdit,
} from "./stall-rule-edit";

type Row = { item: Item; filter_rule: Omit<StallRule, "code" | "name"> | null };
type ItemState = "empty" | "unavailable";
type Snapshot = {
  status: "ready" | "unavailable"; at: number | null; fresh: boolean; profile: string | null;
  item_settings: { stall: ItemState; consignment: ItemState };
  rules_status: "ready" | "waiting" | "unavailable"; rules_at: number | null;
  rules_revision: string | null; rules_editable: boolean;
  total: number | null; rows: Row[] | null;
};

const columns = {
  slot: "slot", name: "item", quantity: "quantity", stall: "stallRule", consignment: "consignmentRule",
  stall_price: "stall_price", consignment_price: "consignment_price",
} as const satisfies Record<StallInventoryFilter["sort"], keyof typeof stallCopy>;
type Column = StallInventoryFilter["sort"];
const columnKeys = Object.keys(columns) as Column[];

function rowKey({ item }: Row) {
  return JSON.stringify([item.slot, item.model, item.code]);
}

export function StallInventory({ id, character, csrf, canWrite, onRule }: {
  id: string; character: Character; csrf: string; canWrite: boolean; onRule: (model: number) => void;
}) {
  const t = useCopy(stallCopy);
  const locale = useLocale();
  const searchId = useId();
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<{ column: Column; descending: boolean }>({ column: "slot", descending: false });
  const [menu, setMenu] = useState<{ key: string; anchor: Element } | null>(null);
  const [draft, setDraft] = useState<{ rowKey: string; edit: StallRuleEdit } | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const opener = useRef<HTMLButtonElement | null>(null);
  const save = useStallRuleSave(id, csrf, canWrite);
  const term = useDeferredValue(query.trim());
  const filter = { q: term, sort: sort.column, descending: sort.descending } satisfies StallInventoryFilter;
  const queryKey = ["stall-inventory", id, filter] as const;
  const live = useLiveView({ topic: "stall_inventory", character: character.id, filter }, queryKey, true);
  const params = new URLSearchParams({ ...filter, descending: String(filter.descending) });
  const request = useQuery({
    queryKey,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<Snapshot>(`/api/characters/${encodeURIComponent(id)}/stall-inventory?${params}`, { signal }),
    staleTime: 0,
    refetchInterval: live ? false : 15000,
    refetchOnWindowFocus: !live,
  });
  const page = request.error ? undefined : currentPageResult(request, live);
  const rows = page?.rows ?? [];
  const revision = canWrite && csrf && character.online && character.stall_rules_edit && page?.fresh && page.rules_editable
    && page.rules_status === "ready" && page.rules_revision === character.stall_rules_revision ? page.rules_revision : null;
  const scope = revision ? JSON.stringify([id, revision]) : null;
  const current = draft !== null && draft.edit.scope === scope && rows.some((row) =>
    row.filter_rule?.id === draft.edit.rows[0]?.id && rowKey(row) === draft.rowKey);

  return <section className="stack">
    <h2 ref={heading} tabIndex={-1}>{t("inventoryTitle")}</h2>
    {page && <>
      {page.status === "ready" && <>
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
    <div className="data-card">
      <div className="data-card-toolbar">
        <div className="filter-search">
          <label className="sr-only" htmlFor={searchId}>{t("query")}</label>
          <input id={searchId} type="search" placeholder={t("query")} value={query} maxLength={120}
            onChange={(event) => setQuery(event.target.value)} />
        </div>
        <Button variant="outline" disabled={request.isFetching} onClick={() => void request.refetch()}>{t("refresh")}</Button>
      </div>
      <div className="table-scroll" tabIndex={0} role="region" aria-label={t("inventoryRegion")}>
        <table aria-busy={request.isFetching || term !== query.trim()}>
            <thead><tr>{columnKeys.map((column) => <th key={column} scope="col" aria-sort={sort.column === column
              ? sort.descending ? "descending" : "ascending" : undefined}>
              <button type="button" className="item-name" onClick={() => setSort({ column,
                descending: sort.column === column && !sort.descending })}>{t(columns[column])}</button>
            </th>)}<th scope="col">{t("actions")}</th></tr></thead>
            <tbody>{rows.map((row) => {
              const { item, filter_rule: match } = row;
              const key = rowKey(row);
              const rule = match && { ...match, name: item.name, code: item.code ?? null };
              const anchor = menu && menu.key === key && menu.anchor.isConnected ? menu.anchor : undefined;
              return <tr key={key} onContextMenu={rule ? (event) => {
                if (!event.currentTarget.contains(event.target as Node)) return;
                event.preventDefault();
                setMenu({ key, anchor: event.currentTarget });
              } : undefined}>
                <td>{item.slot.toLocaleString(locale, { useGrouping: false })}</td><th scope="row" title={item.code}><ItemCard item={item}
                  target={{ character: character.id, source: "carried", index: item.slot }} /></th>
                <td>{item.quantity?.toLocaleString(locale) ?? "—"}</td>
                <td>{stallRuleFlag(rule?.stall, locale)}</td><td>{stallRuleFlag(rule?.consignment, locale)}</td>
                <td>{stallRuleGold(rule?.stall_price, locale)}</td><td>{stallRuleGold(rule?.consignment_price, locale)}</td>
                <td>{rule && <StallRuleActions row={rule} slot={item.slot} open={anchor !== undefined} anchor={anchor}
                  onOpen={(next, trigger) => setMenu((previous) => next && trigger ? { key, anchor: trigger }
                    : previous?.key === key ? null : previous)}
                  onOpenFilter={() => onRule(rule.id)}
                  onChange={scope && !save.blocked && selectableStallRule(rule) ? (trigger) => {
                    opener.current = trigger;
                    setDraft({ rowKey: key, edit: { scope, rows: [rule], values: {} } });
                  } : undefined} />}</td>
              </tr>;
            })}</tbody>
        </table>
      </div>
      {request.error ? (
        <p className="data-card-empty" role="alert"><RequestErrorText error={request.error} /></p>
      ) : !page ? (
        <p className="data-card-empty" role="status">{t("loadingInventory")}</p>
      ) : page.status === "unavailable" ? (
        <p className="data-card-empty" role="status">{t("noBag")}</p>
      ) : rows.length === 0 && (
        <p className="data-card-empty" role="status">{t(page.total === 0 ? "noItems" : "noMatch")}</p>
      )}
    </div>
    {canWrite && <ProfileSaveFeedback save={save} label={t("saveLabel")} />}
    <ReviewStallRules edit={draft?.edit ?? null} character={character} blocked={save.blocked}
      modelWide stale={!current} returnFocus={() => opener.current?.isConnected ? opener.current : heading.current}
      update={(edit) => setDraft((previous) => previous && edit ? { ...previous, edit } : null)}
      confirm={(changes) => {
        if (!draft || !current || !revision || save.blocked) return;
        save.submitRules(revision, draft.edit.rows, changes);
        setDraft(null);
      }} />
  </section>;
}
