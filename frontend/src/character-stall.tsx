import { useEffect, useState } from "react";
import { useCharacterTab } from "./lib/use-character-tab";
import { Tabs } from "@base-ui/react/tabs";
import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, buttonVariants } from "./components/ui/button";
import { ItemCard } from "./item-card";
import { api, type Character, type Item } from "./lib/api";
import { historyCopy } from "./lib/history-copy";
import { inventoryCopy } from "./lib/inventory-copy";
import type { HistoryEvent } from "./lib/history-events";
import type { ItemCategory } from "./lib/item-categories";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { stallCopy } from "./lib/stall-copy";
import { stackPrice, unitPrice } from "./lib/stall-price";
import { SavedProfileSettings } from "./profile-settings";
import { StallFilter } from "./stall-filter";
import { StallInventory } from "./stall-inventory";
import { StallConsignment } from "./stall-consignment";
import { RequestErrorText } from "./request-error-text";

type Stall = {
  latest: { at: number; open: boolean; fresh: boolean } | null;
  items: (Item & { category: Exclude<ItemCategory, "all">; quantity: number;
    unit_gold: number | null; total_gold?: string })[];
  publication: { revision: number; enabled: boolean } | null;
};

function StallListing({ id, csrf, canPublish }: { id: number; csrf: string; canPublish: boolean }) {
  const locale = useLocale();
  const t = useCopy(stallCopy);
  const inventory = useCopy(inventoryCopy);
  const cache = useQueryClient();
  const path = `/api/characters/${id}/stall`;
  const key = ["character-stall", id];
  const live = useLiveView({ topic: "stall_stock", character: id }, key, true);
  const query = useQuery({
    queryKey: key,
    enabled: (query) => !live || query.state.data === undefined,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<Stall>(path, { signal }),
    refetchInterval: live ? false : 10000,
  });
  const consent = useMutation({
    mutationFn: (next: { revision: number; enabled: boolean }) => api<void>(path, {
      method: "PUT",
      headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
      body: JSON.stringify(next),
    }),
    onSettled: () => {
      void cache.invalidateQueries({ queryKey: key });
      void cache.invalidateQueries({ queryKey: ["public-market"] });
    },
  });

  const stall = query.data;
  const publication = stall?.publication;
  return <div className="stack">
    <div className="row">
      <div className="actions">
        <h2 className="card-label">{t("current")}</h2>
        {stall?.latest && (
          <span className="badge" data-tone={stall.latest.open ? "ok" : undefined} data-dot>
            {t(stall.latest.open ? "open" : "closed")}{!stall.latest.fresh && <> · {t("stale")}</>}
          </span>
        )}
      </div>
      {publication && (
        <Button variant="outline" size="sm" aria-pressed={publication.enabled}
          disabled={!canPublish || consent.isPending}
          onClick={() => consent.mutate({ revision: publication.revision, enabled: !publication.enabled })}>
          {t(publication.enabled ? "unpublish" : "publish")}
        </Button>
      )}
    </div>
    {query.error ? <p role="alert"><RequestErrorText error={query.error} /></p> : !stall ? <p role="status">{t("loading")}</p> : <>
      {!stall.latest ? <p>{t("noStock")}</p> : (
        <small className="muted">{t("lastReport", { time: new Date(stall.latest.at * 1000).toLocaleString(locale) })}</small>
      )}
      {publication && <p className="muted">{t("publicationHelp")}</p>}
      {consent.error && <p role="alert"><RequestErrorText error={consent.error} /></p>}
      {stall.items.length > 0 ? <div className="table-scroll"><table>
        <thead><tr><th scope="col">{t("slot")}</th><th scope="col">{t("item")}</th><th scope="col">{t("quantity")}</th>
          <th scope="col">{inventory("goldPerItem")}</th><th scope="col">{t("totalGold")}</th></tr></thead>
        <tbody>{stall.items.map((item) => <tr key={item.slot}>
          <td>{item.slot}</td>
          <th scope="row"><ItemCard item={item} target={{ character: id, source: "stall", index: item.slot }} /></th>
          <td>{item.quantity.toLocaleString(locale)}</td><td className="market-price">{unitPrice(item, locale) ?? "—"}</td>
          <td className="market-price">{stackPrice(item, locale) ?? "—"}</td>
        </tr>)}</tbody>
      </table></div> : stall.latest?.open && <p>{t("noListings")}</p>}
    </>}
  </div>;
}

const saleRanges = { "24h": 86_400, "7d": 604_800, "30d": 2_592_000 } as const;
type SaleRange = keyof typeof saleRanges;

function StallSales({ character }: { character: Character }) {
  const [range, setRange] = useState<SaleRange>("7d");
  const locale = useLocale();
  const t = useCopy(stallCopy);
  const historyText = useCopy(historyCopy);
  const cache = useQueryClient();
  const id = character.id;
  const headKey = ["stall-sales-head", id];
  const live = useLiveView({ topic: "stall_sales", character: id }, headKey, true);
  const version = useQuery<{ latest_id: number | null }>({
    queryKey: headKey, enabled: false, meta: { characterAccess: true },
  }).data;
  const history = useInfiniteQuery({
    queryKey: ["stall-sales", id, range],
    meta: { characterAccess: true },
    initialPageParam: null as string | null,
    queryFn: ({ pageParam, signal }) => {
      const search = new URLSearchParams({ character: String(id), range, kind: "stall_sale" });
      if (pageParam) search.set("before", pageParam);
      return api<{ events: HistoryEvent[]; next: string | null; now?: number }>(`/api/history?${search}`, { signal });
    },
    getNextPageParam: (page) => page.next ?? undefined,
    refetchInterval: ({ state }) => {
      if (!live || state.error) return 15000;
      const page = state.data?.pages.at(-1);
      const oldest = page?.events.at(-1);
      if (!oldest || page?.now == null) return false;
      const expiresIn = (oldest.at + saleRanges[range] + 1 - page.now) * 1000 - (Date.now() - state.dataUpdatedAt);
      return Math.max(250, Math.min(3_600_000, expiresIn));
    },
    refetchOnWindowFocus: !live,
  });
  useEffect(() => {
    if (!live || !version) return;
    const selector = { queryKey: ["stall-sales", id, range], exact: true };
    let current = true;
    void cache.cancelQueries(selector).then(() => {
      if (current) void cache.invalidateQueries(selector);
    });
    return () => { current = false; };
  }, [cache, id, live, range, version]);
  const receipts = history.data?.pages.flatMap((page) => page.events) ?? [];
  return <section className="panel stack">
    <h2>{t("stallSales")}</h2>
    <label>{historyText("period")} <select value={range} onChange={(event) => setRange(event.target.value as SaleRange)}>
      <option value="24h">{historyText("hours24")}</option>
      <option value="7d">{historyText("days7")}</option>
      <option value="30d">{historyText("days30")}</option>
    </select></label>
    {character.stall_sale_observation !== true && <p>{t("noReceiptSource")}</p>}
    {history.error ? <p role="alert"><RequestErrorText error={history.error} /></p>
      : history.isPending ? <p role="status">{historyText("loadingHistory")}</p>
      : receipts.length === 0 ? <p>{t("noReceipts")}</p>
      : <div className="table-scroll"><table>
        <thead><tr><th scope="col">{historyText("when")}</th><th scope="col">{t("slot")}</th><th scope="col">{t("buyer")}</th>
          <th scope="col">{t("item")}</th><th scope="col">{t("quantity")}</th><th scope="col">{t("totalGold")}</th></tr></thead>
        <tbody>{receipts.map(({ id, at, stall_sale: sale }) => sale && <tr key={id}>
          <td>{new Date(at * 1000).toLocaleString(locale)}</td><td>{sale.slot}</td><th scope="row">{sale.buyer}</th>
          <td>{sale.listing?.name ?? (sale.listing ? `${historyText("model")} ${sale.listing.model}` : historyText("unknownItem"))}</td>
          <td>{sale.listing?.quantity.toLocaleString(locale) ?? "—"}</td>
          <td>{sale.listing ? BigInt(sale.listing.total_gold).toLocaleString(locale) : "—"}</td>
        </tr>)}</tbody>
      </table></div>}
    {history.hasNextPage && <Button variant="outline" disabled={history.isFetchingNextPage}
      onClick={() => void history.fetchNextPage()}>{historyText("older")}</Button>}
  </section>;
}

export default function CharacterStall({ id, character, csrf, canWrite, canPublish, compact }: {
  id: string; character: Character; csrf: string; canWrite: boolean; canPublish: boolean; compact?: boolean;
}) {
  const t = useCopy(stallCopy);
  const [tab, setTab] = useCharacterTab(id, "stall");
  const [filterItem, setFilterItem] = useState<number>();
  const [open, setOpen] = useState(true);
  const listing = <StallListing id={character.id} csrf={csrf} canPublish={canPublish} />;
  if (compact) return <details className="panel" open={open} onToggle={(event) => setOpen(event.currentTarget.open)}>
    <summary>{t("stall")}</summary>
    {open && listing}
  </details>;
  return <Tabs.Root value={tab} onValueChange={(next) => { setFilterItem(undefined); setTab(next); }} className="stack">
    <Tabs.List className="segmented inventory-tabs" aria-label={t("views")}>
      <Tabs.Tab value="stall" className={buttonVariants({ variant: "outline" })}>{t("stall")}</Tabs.Tab>
      <Tabs.Tab value="inventory" className={buttonVariants({ variant: "outline" })}>{t("inventory")}</Tabs.Tab>
      <Tabs.Tab value="filter" className={buttonVariants({ variant: "outline" })}>{t("filter")}</Tabs.Tab>
      <Tabs.Tab value="consignment" className={buttonVariants({ variant: "outline" })}>{t("consignment")}</Tabs.Tab>
      <Tabs.Tab value="sales" className={buttonVariants({ variant: "outline" })}>{t("sales")}</Tabs.Tab>
      <Tabs.Tab value="options" className={buttonVariants({ variant: "outline" })}>{t("options")}</Tabs.Tab>
    </Tabs.List>
    <Tabs.Panel value="stall"><section className="panel">{listing}</section></Tabs.Panel>
    <Tabs.Panel value="inventory"><StallInventory key={id} id={id} character={character} csrf={csrf} canWrite={canWrite} onRule={(model) => {
      setFilterItem(model);
      setTab("filter");
    }} /></Tabs.Panel>
    <Tabs.Panel value="filter"><StallFilter key={filterItem} id={id} character={character} csrf={csrf} canWrite={canWrite}
      initialSearch={filterItem?.toString()} /></Tabs.Panel>
    <Tabs.Panel value="consignment"><StallConsignment id={character.id} /></Tabs.Panel>
    <Tabs.Panel value="sales"><StallSales character={character} /></Tabs.Panel>
    <Tabs.Panel value="options" keepMounted>
      <SavedProfileSettings id={id} character={character} csrf={csrf} canWrite={canWrite}
        panel="stall_options" section="Options" visible={tab === "options"} />
    </Tabs.Panel>
  </Tabs.Root>;
}
