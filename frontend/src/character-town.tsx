import { useState } from "react";
import { ActivityStatus, useActivity } from "./character-activity";
import { Button } from "./components/ui/button";
import { readableQueryData, type Character } from "./lib/api";
import { commerceCopy } from "./lib/commerce-copy";
import { useCopy, useLocale } from "./lib/locale";
import { useCharacterTab } from "./lib/use-character-tab";
import { SavedProfileSettings } from "./profile-settings";
import { TownBuy } from "./town-buy";

function TownGoods({ id }: { id: string }) {
  const t = useCopy(commerceCopy);
  const locale = useLocale();
  const result = useActivity(id, "town_shops");
  const [search, setSearch] = useState("");
  const [merchant, setMerchant] = useState("");
  const activity = readableQueryData(result);
  const stock = activity?.observations?.town_shops;
  const selected = stock?.shops.some((shop) => String(shop.model) === merchant) ? merchant : "";
  const term = search.trim().toLocaleLowerCase();
  const rows = stock?.shops.filter((shop) => !selected || String(shop.model) === selected)
    .flatMap((shop) => shop.items.filter((item) => !term || item.name.toLocaleLowerCase().includes(term)
      || String(item.model).includes(term)).map((item) => ({ shop, item })));

  return <section className="panel" aria-labelledby="town-goods-heading">
    <h2 id="town-goods-heading">{t("nearbyGoods")}</h2>
    <ActivityStatus result={result} />
    {activity && (stock ? <>
      <div className="actions">
        <label>{t("itemQuery")}{" "}<input type="search" value={search}
          onChange={(event) => setSearch(event.target.value)} /></label>
        <label>{t("npc")}{" "}<select value={selected} onChange={(event) => setMerchant(event.target.value)}>
          <option value="">{t("allShops")}</option>
          {stock.shops.map((shop) => <option key={shop.model} value={shop.model}>
            {shop.name} · {shop.model}
          </option>)}
        </select></label>
        {search && <Button type="button" variant="outline" onClick={() => setSearch("")}>{t("clearSearch")}</Button>}
      </div>
      {stock.limited && <p role="status">{t("limited")}</p>}
      {rows?.length ? <div className="table-scroll">
        <table aria-label={t("nearbyGoods")}>
          <thead><tr><th>{t("item")}</th><th>{t("itemId")}</th><th>{t("npc")}</th><th>{t("page")}</th><th>{t("slot")}</th></tr></thead>
          <tbody>{rows.map(({ shop, item }) => <tr key={`${shop.model}:${item.page}:${item.slot}`}>
            <td>{item.name}</td><td>{item.model}</td><td>{shop.name}</td>
            <td>{(item.page + 1).toLocaleString(locale)}</td><td>{(item.slot + 1).toLocaleString(locale)}</td>
          </tr>)}</tbody>
        </table>
      </div> : <p>{t(stock.shops.length ? "noGoodsMatch" : "noGoods")}</p>}
    </> : <p>{t("noGoodsSource")}</p>)}
  </section>;
}

export default function CharacterTown({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const t = useCopy(commerceCopy);
  const [view, setView] = useCharacterTab(id, "town");
  return <>
    <div className="segmented" role="group" aria-label={t("townViews")}>
      <Button type="button" variant={view === "buy" ? "default" : "outline"}
        aria-pressed={view === "buy"} onClick={() => setView("buy")}>{t("buyTab")}</Button>
      <Button type="button" variant={view === "options" ? "default" : "outline"}
        aria-pressed={view === "options"} onClick={() => setView("options")}>{t("options")}</Button>
    </div>
    {view === "buy" ? <>
        <TownBuy key={`${id}:${canWrite}`} id={id} character={character} csrf={csrf} canWrite={canWrite} />
        <TownGoods id={id} />
      </>
      : <SavedProfileSettings id={id} character={character} csrf={csrf} canWrite={canWrite} panel="town" expanded />}
  </>;
}
