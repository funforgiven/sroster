import { useState } from "react";
import { ActivityStatus, useActivity } from "./character-activity";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { SavedProfileSettings } from "./profile-settings";
import { TownBuy } from "./town-buy";

function TownGoods({ id }: { id: string }) {
  const result = useActivity(id);
  const [search, setSearch] = useState("");
  const [merchant, setMerchant] = useState("");
  const stock = result.data?.observations?.town_shops;
  const selected = stock?.shops.some((shop) => String(shop.model) === merchant) ? merchant : "";
  const term = search.trim().toLocaleLowerCase();
  const rows = stock?.shops.filter((shop) => !selected || String(shop.model) === selected)
    .flatMap((shop) => shop.items.filter((item) => !term || item.name.toLocaleLowerCase().includes(term)
      || String(item.model).includes(term)).map((item) => ({ shop, item })));

  return <section className="panel" aria-labelledby="town-goods-heading">
    <h2 id="town-goods-heading">Nearby NPC goods</h2>
    <ActivityStatus result={result} />
    {result.isSuccess && (stock ? <>
      <p>Items listed by the NPCs near this character in the latest report.</p>
      <div className="actions">
        <label>Item name or ID{" "}<input type="search" value={search}
          onChange={(event) => setSearch(event.target.value)} /></label>
        <label>NPC{" "}<select value={selected} onChange={(event) => setMerchant(event.target.value)}>
          <option value="">All nearby shops</option>
          {stock.shops.map((shop) => <option key={shop.model} value={shop.model}>
            {shop.name} · {shop.model}
          </option>)}
        </select></label>
        {search && <Button type="button" variant="outline" onClick={() => setSearch("")}>Clear search</Button>}
      </div>
      {stock.limited && <p role="status">Showing a limited sample from the nearest NPCs.</p>}
      {rows?.length ? <div className="table-scroll">
        <table aria-label="Nearby NPC goods">
          <thead><tr><th>Item</th><th>Item ID</th><th>NPC</th><th>Page</th><th>Slot</th></tr></thead>
          <tbody>{rows.map(({ shop, item }) => <tr key={`${shop.model}:${item.page}:${item.slot}`}>
            <td>{item.name}</td><td>{item.model}</td><td>{shop.name}</td>
            <td>{item.page + 1}</td><td>{item.slot + 1}</td>
          </tr>)}</tbody>
        </table>
      </div> : <p>{stock.shops.length ? "No items match this search." : "No NPC shop goods were reported nearby."}</p>}
    </> : <p>NPC goods are unavailable from this reporter.</p>)}
  </section>;
}

export default function CharacterTown({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const [view, setView] = useState<"buy" | "options">("buy");
  return <>
    <div className="segmented" role="group" aria-label="Town views">
      <Button type="button" variant={view === "buy" ? "default" : "outline"}
        aria-pressed={view === "buy"} onClick={() => setView("buy")}>Buy</Button>
      <Button type="button" variant={view === "options" ? "default" : "outline"}
        aria-pressed={view === "options"} onClick={() => setView("options")}>Options</Button>
    </div>
    {view === "buy" ? <>
        <TownBuy key={`${id}:${canWrite}`} id={id} character={character} csrf={csrf} canWrite={canWrite} />
        <TownGoods id={id} />
      </>
      : <SavedProfileSettings id={id} character={character} csrf={csrf} canWrite={canWrite} panel="town" expanded />}
  </>;
}
