import assert from "node:assert/strict";
import test from "node:test";
import { sameCardModel } from "../src/lib/item-card.ts";

test("an open slot accepts updated values and names for the same native item model", () => {
  const item = { name: "Blade", model: 4085, code: "ITEM_NATIVE", quantity: 1, plus: 5 };
  assert.equal(sameCardModel(item, { ...item, name: "Kılıç", quantity: 2, plus: 7, durability: 11 }), true);
  assert.equal(sameCardModel({ name: item.name, model: item.model }, item), true);
  assert.equal(sameCardModel({ name: item.name, code: item.code }, item), true);
});

test("an identical label cannot keep a replaced or conflicting native item open", () => {
  const item = { name: "Blade", model: 4085, code: "ITEM_NATIVE" };
  assert.equal(sameCardModel(item, { ...item, model: 4086 }), false);
  assert.equal(sameCardModel(item, { ...item, code: "ITEM_OTHER" }), false);
  assert.equal(sameCardModel(item, { name: item.name }), false);
  assert.equal(sameCardModel({ name: "Blade" }, { name: "Sword" }), false);
  assert.equal(sameCardModel({ name: "Blade" }, { name: "Blade", quantity: 2 }), true);
});

test("localized unknown names are separate from confirmed native names", () => {
  const unknown = { name: "Unknown item", name_known: false };
  assert.equal(sameCardModel(unknown, { name: "Unbekannter Gegenstand", name_known: false }), true);
  assert.equal(sameCardModel(unknown, { name: "Unknown item" }), false);
});
