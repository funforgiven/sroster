import { useEffect, useState, type FormEvent } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "./lib/api";
import { useParty } from "./lib/party";
import { useSession } from "./lib/session";
import { Button } from "./components/ui/button";
import { ItemCard } from "./item-card";
import { historyItemCopy } from "./lib/history-copy";
import { inventoryCopy } from "./lib/inventory-copy";
import { useCopy, useLocale } from "./lib/locale";
import { useFilteredLiveRead } from "./lib/filtered-live-read";
import { marketCopy, marketEmptyState } from "./lib/market-copy";
import { previousPageOffset } from "./lib/offset-pagination";
import { stackPrice, unitPrice } from "./lib/stall-price";

import {
  itemCategories as groups,
  type ItemCategory as Category,
} from "./lib/item-categories";
import { RequestErrorText } from "./request-error-text";

const sorts = ["cheapest", "dearest", "name"] as const;
const marketKey = "public-market";
const marketScope = "anonymous";
type Sort = (typeof sorts)[number];
type Item = {
  name: string;
  category: Exclude<Category, "all">;
  quantity: number;
  unit_gold: number | null;
  total_gold?: string;
};
type Listing = Item & { seller: string; icon?: string; listing_key?: string };
type Catalog = {
  server: string | null;
  servers: string[];
  listings: Listing[];
  next: number | null;
  previous_offset?: number | null;
  listed_count?: number;
  matching_count?: number;
};

function validCatalog(data: Catalog) {
  return Boolean(data && Array.isArray(data.servers) && Array.isArray(data.listings));
}

function listingIcon(server: string | null, item: Listing) {
  if (!server || !item.icon || !/^[a-f0-9]{64}$/.test(item.icon)) return undefined;
  return `/api/public/market/icons/${item.icon}?${new URLSearchParams({ server, name: item.name })}`;
}

export default function Market() {
  const t = useCopy(marketCopy);
  const categoryName = useCopy(historyItemCopy);
  const inventory = useCopy(inventoryCopy);
  const locale = useLocale();
  const client = useQueryClient();
  const session = useSession();
  const ownServers = useParty();
  const [server, setServer] = useState("");
  const [category, setCategory] = useState<Category>("all");
  const [sort, setSort] = useState<Sort>("cheapest");
  const [text, setText] = useState("");
  const [term, setTerm] = useState("");
  const [offset, setOffset] = useState(0);
  const roster = session.data?.user && !ownServers.isError ? ownServers.data?.members ?? [] : [];
  const home = roster.find((member) => member.access === "owner")?.server ?? roster[0]?.server;
  const requestedServer = server || home;
  const params = new URLSearchParams({
    category,
    sort,
    q: term,
    offset: String(offset),
  });
  if (requestedServer) params.set("server", requestedServer);
  const searchParams = params.toString();
  const live = useFilteredLiveRead({ path: "/api/public/market/live", namespace: marketKey,
    scope: marketScope, query: searchParams, enabled: true, valid: validCatalog, heartbeat: true });
  const query = useQuery({
    enabled: (query) => !live || query.state.data === undefined,
    queryKey: [marketKey, marketScope, searchParams],
    queryFn: ({ signal }) =>
      api<Catalog>("/api/public/market?" + searchParams, { credentials: "omit", signal }),
    refetchInterval: live ? false : 5000,
  });
  const listed = requestedServer || query.data?.server || "";
  const resultServer = query.data?.server ?? null;
  const previousOffset = previousPageOffset(offset, query.data?.matching_count, query.data?.previous_offset);
  const canRecoverPage = offset > 0 && query.data?.listings.length === 0 && !query.isError && !query.isFetching
    && (live || query.isFetchedAfterMount);
  useEffect(() => {
    if (canRecoverPage && previousOffset !== null) {
      const destination = new URLSearchParams(searchParams);
      destination.set("offset", String(previousOffset));
      client.removeQueries({ queryKey: [marketKey, marketScope, destination.toString()], exact: true });
      setOffset((current) => current === offset ? previousOffset : current);
    }
  }, [canRecoverPage, client, offset, previousOffset, searchParams]);
  const defaultsReady = session.isFetched && (!session.data?.user || !ownServers.isPending);
  useEffect(() => {
    if (defaultsReady && !server && listed) setServer(listed);
  }, [defaultsReady, listed, server]);

  const options = [
    ...new Set([
      ...(query.data?.servers ?? []),
      ...roster.map((character) => character.server),
      ...(listed ? [listed] : []),
    ]),
  ].sort();
  const empty = marketEmptyState(query.data?.listed_count, query.data?.matching_count, offset,
    Boolean(term) || category !== "all");
  function search(e: FormEvent) {
    e.preventDefault();
    setTerm(text.trim());
    setOffset(0);
  }
  return (
    <>
      <div className="page-header">
        <div>
          <h1>{t("title")}</h1>
          <p>{t("help")}</p>
        </div>
        <div className="actions">
          <label>{t("server")}{" "}
            <select value={listed} onChange={(event) => {
              setServer(event.target.value);
              setOffset(0);
            }}>
              {!listed && <option value="">{t("chooseServer")}</option>}
              {options.map((name) => <option key={name} value={name}>{name}</option>)}
            </select>
          </label>
        </div>
      </div>
      <form className="filter-bar" onSubmit={search}>
        <div className="filter-search">
          <input type="search" aria-label={t("item")} placeholder={t("item")} maxLength={120}
            value={text} onChange={(event) => setText(event.target.value)} />
        </div>
        <Button type="submit">{t("search")}</Button>
        <div className="segmented" role="group" aria-label={t("category")}>
          {(Object.keys(groups) as Category[]).map((value) => (
            <Button key={value} type="button" variant={category === value ? "default" : "outline"}
              aria-pressed={category === value} onClick={() => {
                setCategory(value);
                setOffset(0);
              }}>{categoryName(value)}</Button>
          ))}
        </div>
        <label>{t("sort")}{" "}
          <select value={sort} onChange={(event) => {
            setSort(event.target.value as Sort);
            setOffset(0);
          }}>
            {sorts.map((value) => <option key={value} value={value}>{t(value)}</option>)}
          </select>
        </label>
      </form>
      {query.error ? (
        <p role="alert"><RequestErrorText error={query.error} /></p>
      ) : !query.data || canRecoverPage ? (
        <p role="status">{t("loading")}</p>
      ) : query.data.listings.length ? (
        <div className="table-scroll">
          <table>
            <thead>
              <tr>
                <th scope="col">{t("item")}</th>
                <th scope="col">{t("category")}</th>
                <th scope="col">{t("seller")}</th>
                <th scope="col">{t("quantity")}</th>
                <th scope="col">{t("price")}</th>
                <th scope="col">{inventory("totalGold")}</th>
              </tr>
            </thead>
            <tbody>
              {query.data.listings.map((item, index) => (
                <tr key={item.listing_key ?? JSON.stringify([
                  resultServer, item.seller, item.name, item.category, item.icon,
                  item.quantity, item.unit_gold, item.total_gold, index,
                ])}>
                  <td>
                    <ItemCard item={item} publicIconUrl={listingIcon(resultServer, item)} />
                  </td>
                  <td>{categoryName(item.category)}</td>
                  <td>{item.seller}</td>
                  <td>{item.quantity.toLocaleString(locale)}</td>
                  <td className="market-price">{unitPrice(item, locale) ?? "—"}</td>
                  <td className="market-price">{stackPrice(item, locale) ?? "—"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <p role="status">
          {empty === "page" ? t("pageChanged") : empty === "filter" ? t("noMatches")
            : listed ? t("noServerListings", { server: listed }) : t("noListings")}
        </p>
      )}
      {(offset > 0 || query.data?.next != null) && (
        <nav className="actions" aria-label={t("pages")}>
          <Button
            variant="outline"
            disabled={previousOffset === null}
            onClick={() => { if (previousOffset !== null) setOffset(previousOffset); }}
          >
            {t("previous")}
          </Button>
          <Button
            variant="outline"
            disabled={query.data?.next == null}
            onClick={() => setOffset(query.data!.next!)}
          >
            {t("next")}
          </Button>
        </nav>
      )}
    </>
  );
}
