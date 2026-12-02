import assert from "node:assert/strict";
import { test } from "node:test";
import { filterTownGoods, type TownShops } from "../src/lib/town-goods.ts";

const merchant = {
  model: 12,
  name: "Native merchant",
  items: [
    { model: 1034, name: "IŞIK Potion", page: 0, slot: 0 },
    { model: 1035, name: "İpek Potion", page: 0, slot: 1 },
  ],
};
const other = { model: 17, name: merchant.name, items: [{ ...merchant.items[0], model: 1070 }] };
const both: TownShops = { shops: [merchant, other], limited: false };

test("an unavailable merchant never broadens a selected native model to other shops", () => {
  assert.deepEqual(filterTownGoods(both, 12, "").rows.map(({ item }) => item.model), [1034, 1035]);
  const clipped = { shops: [other], limited: true };
  const missing = filterTownGoods(clipped, 12, "");
  assert.deepEqual(missing, { status: "merchantUnavailable", merchantMissing: true, rows: [] });
  assert.deepEqual(filterTownGoods(clipped, null, "").rows.map(({ item }) => item.model), [1070]);
  assert.deepEqual(filterTownGoods(null, 12, ""), { status: "unavailable", merchantMissing: true, rows: [] });
  assert.deepEqual(filterTownGoods(both, 12, "").rows.map(({ item }) => item.model), [1034, 1035]);
});

test("nearby goods distinguish empty stock and no matches while searching native labels and item IDs", () => {
  assert.equal(filterTownGoods({ shops: [], limited: false }, null, "").status, "empty");
  assert.equal(filterTownGoods(both, 12, "unknown", "tr").status, "noMatch");
  assert.equal(filterTownGoods(both, 12, "ışık", null).status, "noMatch");
  assert.deepEqual(filterTownGoods(both, 12, " ışık ", "tr").rows.map(({ item }) => item.model), [1034]);
  assert.deepEqual(filterTownGoods(both, 12, "ipek", "tr").rows.map(({ item }) => item.slot), [1]);
  assert.deepEqual(filterTownGoods(both, 12, "103", "tr").rows.map(({ item }) => item.model), [1034, 1035]);
});
