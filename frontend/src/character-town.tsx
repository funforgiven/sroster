import { useId, useState } from "react";
import { ActivityStatus, useActivity } from "./character-activity";
import { Button } from "./components/ui/button";
import { readableQueryData, type Character } from "./lib/api";
import { commerceCopy } from "./lib/commerce-copy";
import { useCopy, useLocale } from "./lib/locale";
import { filterTownGoods } from "./lib/town-goods";
import { useCharacterTab } from "./lib/use-character-tab";
import { SavedProfileSettings } from "./profile-settings";
import { TownBuy } from "./town-buy";

function TownGoods({ id }: { id: string }) {
  const t = useCopy(commerceCopy);
  const locale = useLocale();
  const result = useActivity(id, "town_shops");
  const searchId = useId();
  const shopId = useId();
  const [search, setSearch] = useState("");
  const [merchant, setMerchant] = useState<number | null>(null);
  const activity = readableQueryData(result);
  const stock = activity?.observations?.town_shops;
  const { merchantMissing, status, rows } = filterTownGoods(stock, merchant, search, activity?.search_locale);
  const emptyCopy = {
    unavailable: "noGoodsSource",
    merchantUnavailable: "shopNotReported",
    empty: "noGoods",
    noMatch: "noGoodsMatch",
  } as const;

  return <section className="stack" aria-labelledby="town-goods-heading">
    <h2 id="town-goods-heading">{t("nearbyGoods")}</h2>
    <ActivityStatus result={result} />
    {activity && <>
      {stock?.limited && <p role="status">{t("limited")}</p>}
      <div className="data-card">
        <div className="data-card-toolbar">
          <div className="filter-search">
            <label className="sr-only" htmlFor={searchId}>{t("itemQuery")}</label>
            <input id={searchId} type="search" placeholder={t("itemQuery")} value={search}
              onChange={(event) => setSearch(event.target.value)} />
          </div>
          <label htmlFor={shopId}>{t("npc")}
            <select id={shopId} value={merchant ?? ""} onChange={(event) => {
              const value = event.target.value;
              setMerchant(value === "" ? null : Number(value));
            }}>
              <option value="">{t("allShops")}</option>
              {merchantMissing && <option value={merchant ?? ""} disabled>{t("shopUnavailable")}</option>}
              {stock?.shops.map((shop) => <option key={shop.model} value={shop.model}>
                {shop.name} · {shop.model}
              </option>)}
            </select>
          </label>
          {search && <Button type="button" variant="outline" onClick={() => setSearch("")}>{t("clearSearch")}</Button>}
        </div>
        {status === "ready" ? (
          <div className="table-scroll" tabIndex={0} role="region" aria-label={t("nearbyGoods")}>
            <table>
              <thead><tr>{(["item", "itemId", "npc", "page", "slot"] as const)
                .map((column) => <th key={column} scope="col">{t(column)}</th>)}</tr></thead>
              <tbody>{rows.map(({ shop, item }) => <tr key={`${shop.model}:${item.page}:${item.slot}`}>
                <th scope="row">{item.name}</th><td>{item.model}</td><td>{shop.name}</td>
                <td>{(item.page + 1).toLocaleString(locale)}</td><td>{(item.slot + 1).toLocaleString(locale)}</td>
              </tr>)}</tbody>
            </table>
          </div>
        ) : <p className="data-card-empty" role="status">{t(emptyCopy[status])}</p>}
      </div>
    </>}
  </section>;
}

export default function CharacterTown({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const t = useCopy(commerceCopy);
  const [view, setView] = useCharacterTab(id, "town");
  return <>
    <div className="segmented" role="group" aria-label={t("townViews")}>
      <Button type="button" variant="ghost"
        aria-pressed={view === "buy"} onClick={() => setView("buy")}>{t("buyTab")}</Button>
      <Button type="button" variant="ghost"
        aria-pressed={view === "options"} onClick={() => setView("options")}>{t("options")}</Button>
    </div>
    {view === "buy" ? <>
        <TownBuy key={`${id}:${canWrite}`} id={id} character={character} csrf={csrf} canWrite={canWrite} />
        <TownGoods key={id} id={id} />
      </>
      : <SavedProfileSettings id={id} character={character} csrf={csrf} canWrite={canWrite} panel="town" expanded />}
  </>;
}
