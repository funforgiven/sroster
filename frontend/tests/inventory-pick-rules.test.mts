import assert from "node:assert/strict";
import test from "node:test";
import {
  exactInventoryRule, hasInventoryRuleModel, inventoryRuleChanges,
  type InventoryRuleFrame,
} from "../src/lib/inventory-pick-rules.ts";

const item = { slot: 6, model: 4085, name: "Dragon Blade", code: "ITEM_CH_BLADE_12_C_RARE" };
const row = { id: item.model, code: item.code, pick: false, sell: true, pet_pick: null };
const frame: InventoryRuleFrame = {
  status: "ready", fresh: true, revision: "revision", edit_profile: "", source: "personal", rows: [row],
};

test("inventory rules require one exact native model and a compatible known code", () => {
  assert.equal(exactInventoryRule(item, frame), row);
  assert.equal(exactInventoryRule({ ...item, name: "Localized name" }, frame), row);
  assert.equal(exactInventoryRule({ ...item, model: 4084 }, frame), undefined);
  assert.equal(exactInventoryRule({ ...item, code: "ITEM_CH_BLADE_12_B_RARE" }, frame), undefined);
  assert.equal(exactInventoryRule(item, { ...frame, status: "waiting" }), undefined);
  assert.equal(exactInventoryRule(item, { ...frame, rows: [row, { ...row, id: 4084 }] }), undefined);
  const legacy = { ...row, code: null };
  assert.equal(exactInventoryRule(item, { ...frame, rows: [legacy] }), legacy);
});

test("unavailable flags and values already saved stay out of the one-item patch", () => {
  assert.deepEqual(inventoryRuleChanges(row, { pick: true, sell: true, pet_pick: false, drop: true }), { pick: true });
  assert.deepEqual(inventoryRuleChanges(row, { sell: false }), { sell: false });
  assert.deepEqual(inventoryRuleChanges(row, { pick: false, take_storage: true }), {});
});

test("only a positive native model receives an inventory rule action", () => {
  assert.equal(hasInventoryRuleModel(item), true);
  for (const model of [undefined, 0, -1, 1.5, 0x100000000]) {
    assert.equal(hasInventoryRuleModel({ ...item, model }), false);
  }
});
