import { useEffect, useState, type FormEvent } from "react";
import { Link } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, type Item } from "./lib/api";
import { useFilteredLiveRead } from "./lib/filtered-live-read";
import { containerCopy } from "./lib/inventory-copy";
import { itemSearchCopy } from "./lib/item-search-copy";
import { currentPageResult, previousPageOffset } from "./lib/offset-pagination";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { display } from "./measurements";
import { ItemCard } from "./item-card";
import { RequestErrorText } from "./request-error-text";

const sourceCopy = { ...containerCopy, stall: itemSearchCopy.stall };
const sourceIds = Object.keys(sourceCopy) as (keyof typeof sourceCopy)[];
const quickScopes = ["all", "on_character", "storage", "guild", "stall"] as const;
const columns = ["item", "quantity", "character", "container", "slot", "reported"] as const;
const searchKey = "items";

interface Match {
  character_id: number;
  server: string;
  character: string;
  source: keyof typeof sourceCopy;
  at: number;
  item: Item;
}

interface ItemPage {
  items: Match[];
  next_offset: number | null;
  previous_offset?: number | null;
  places: number;
  quantity_total: string;
  unknown_quantity_places: number;
}

function validItemPage(frame: ItemPage) {
  return Array.isArray(frame?.items) && typeof frame.places === "number"
    && typeof frame.unknown_quantity_places === "number" && /^\d+$/.test(frame.quantity_total);
}

export function ItemSearch() {
  const t = useCopy(itemSearchCopy);
  const sourceLabel = useCopy(sourceCopy);
  const locale = useLocale();
  const [text, setText] = useState("");
  const [term, setTerm] = useState<string | null>(null);
  const [source, setSource] = useState("all");
  const [offset, setOffset] = useState(0);
  const input = text.trim();
  const nextTerm = Array.from(input).length >= 2 ? input : null;
  useEffect(() => {
    if (term === nextTerm) return;
    const timer = window.setTimeout(() => {
      setTerm(nextTerm);
      setOffset(0);
    }, 250);
    return () => window.clearTimeout(timer);
  }, [nextTerm, term]);
  const sessionScope = useSession().data?.cache_scope ?? null;
  const observing = sessionScope !== null && term !== null && term === nextTerm;
  const searchParams = new URLSearchParams({ q: term ?? "", source, offset: String(offset) }).toString();
  const live = useFilteredLiveRead({ path: "/api/items/live", namespace: searchKey,
    scope: sessionScope, query: searchParams, enabled: observing, valid: validItemPage,
    heartbeat: true, characterAccess: true, sessionBound: true });
  const query = useQuery<ItemPage>({
    enabled: (query) => observing && (!live || query.state.data === undefined),
    meta: { characterAccess: true },
    queryKey: [searchKey, sessionScope, searchParams],
    queryFn: ({ signal }) => api<ItemPage>("/api/items?" + searchParams, { signal, cacheScope: sessionScope }),
    staleTime: 0,
    refetchInterval: observing && !live ? 10000 : false,
  });
  const results = currentPageResult(query, live);
  const previousOffset = previousPageOffset(offset, results?.places, results?.previous_offset);
  const emptyLaterPage = offset > 0 && results != null && results.items.length === 0;
  const canRecoverPage = observing && emptyLaterPage && !query.isError && !query.isFetching;
  useEffect(() => {
    if (canRecoverPage && previousOffset != null) {
      setOffset((current) => current === offset ? previousOffset : current);
    }
  }, [canRecoverPage, offset, previousOffset]);

  function search(e: FormEvent) {
    e.preventDefault();
    if (nextTerm === null) return;
    setOffset(0);
    setTerm(nextTerm);
    if (observing && !live && offset === 0) void query.refetch();
  }
  return (
    <>
      <div className="page-header">
        <div>
          <h1>{t("title")}</h1>
          <p>{t("intro")}</p>
        </div>
      </div>
      <form className="filter-bar" onSubmit={search}>
        <div className="filter-search">
          <input
            type="search"
            aria-label={t("itemName")}
            placeholder={t("placeholder")}
            maxLength={120}
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </div>
        <Button type="submit">{t("search")}</Button>
        <div className="segmented" role="group" aria-label={t("quickScope")}>
          {quickScopes.map((value) => (
            <Button
              key={value}
              type="button"
              variant={source === value ? "default" : "outline"}
              aria-pressed={source === value}
              onClick={() => {
                setSource(value);
                setOffset(0);
              }}
            >
              {t(value)}
            </Button>
          ))}
        </div>
        <label htmlFor="item-search-container">
          {t("container")}{" "}
          <select
            id="item-search-container"
            value={source}
            onChange={(e) => {
              setSource(e.target.value);
              setOffset(0);
            }}
          >
            <option value="all">{t("all")}</option>
            <option value="on_character">{t("onCharacterDetail")}</option>
            {sourceIds.map((value) => (
              <option key={value} value={value}>
                {sourceLabel(value)}
              </option>
            ))}
          </select>
        </label>
      </form>
      {nextTerm === null ? (
        <p role="status">
          {t("instructions")}
        </p>
      ) : term !== nextTerm ? (
        <p role="status">{t("searching")}</p>
      ) : !results && query.isError ? (
        <p role="alert"><RequestErrorText error={query.error} /></p>
      ) : !results || emptyLaterPage ? (
        <p role="status">{t("searching")}</p>
      ) : results.items.length > 0 ? (
        <section className="data-card">
          {results.quantity_total != null && (
            <div className="data-card-toolbar">
              <p role="status">
                {t("totals", {
                  items: t(results.quantity_total === "1" ? "singleItem" : "manyItems",
                    { count: BigInt(results.quantity_total).toLocaleString(locale) }),
                  places: t(results.places === 1 ? "singlePlace" : "manyPlaces",
                    { count: results.places.toLocaleString(locale) }),
                })}
                {results.unknown_quantity_places > 0 && <> · {
                  t(results.unknown_quantity_places === 1 ? "missingQuantityOne" : "missingQuantityMany",
                    { count: results.unknown_quantity_places.toLocaleString(locale) })
                }</>}
              </p>
            </div>
          )}
          <div className="table-scroll" role="region" tabIndex={0} aria-label={t("results")}>
            <table>
              <thead>
                <tr>
                  {columns.map((column) => (
                    <th key={column} scope="col" className={column === "quantity" || column === "slot" ? "num" : undefined}>{t(column)}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {results.items.map(
                  ({ character_id, character, server, source, at, item }) => (
                    <tr key={`${character_id}-${source}-${item.slot}`}>
                      <td>
                        <ItemCard
                          item={item}
                          target={{
                            character: character_id,
                            source,
                            index: item.slot,
                          }}
                          label={item.name + (item.plus ? ` +${item.plus}` : "")}
                        />
                      </td>
                      <td className="num">{display(item.quantity, locale)}</td>
                      <td>
                        <Link
                          to="/characters/$id"
                          params={{ id: String(character_id) }}
                        >
                          {character}
                        </Link>
                        <br />
                        <small>{server}</small>
                      </td>
                      <td className="nowrap">{sourceLabel(source)}</td>
                      <td className="num">{item.slot}</td>
                      <td className="nowrap">{new Date(at * 1000).toLocaleString(locale)}</td>
                    </tr>
                  ),
                )}
              </tbody>
            </table>
          </div>
        </section>
      ) : (
        <p>{t("noMatches")}</p>
      )}
      {term !== null &&
        term === nextTerm &&
        (offset > 0 || results?.next_offset != null) && (
          <nav aria-label={t("pages")} className="actions">
            <Button
              variant="outline"
              disabled={previousOffset == null}
              onClick={() => { if (previousOffset != null) setOffset(previousOffset); }}
            >
              {t("previous")}
            </Button>
            <Button
              variant="outline"
              disabled={results?.next_offset == null}
              onClick={() => {
                if (results?.next_offset != null)
                  setOffset(results.next_offset);
              }}
            >
              {t("next")}
            </Button>
          </nav>
        )}
    </>
  );
}
