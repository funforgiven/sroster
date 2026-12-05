import assert from "node:assert/strict";
import test from "node:test";
import { inventoryCopy } from "../src/lib/inventory-copy.ts";
import { ApiError } from "../src/lib/api.ts";
import { itemExpiryLines, sameCardModel, selectedCardDetails } from "../src/lib/item-card.ts";
import { copyFor, localeNames, type Locale } from "../src/lib/locale.ts";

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

test("item cards use the selected locale for the remaining time, estimated end and expired state", () => {
  const now = 1_800_000_000;
  const expires = now + 601;
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(inventoryCopy, locale);
    const relative = new Intl.RelativeTimeFormat(locale);
    const dates = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" });
    const estimatedEnd = t("itemExpiryApproximate", { date: dates.format((now + 1200) * 1000) });
    assert.deepEqual(itemExpiryLines(expires, now, locale), [
      t("itemExpiresIn", { remaining: relative.format(11, "minute") }), estimatedEnd,
    ], locale);
    assert.deepEqual(itemExpiryLines(expires, expires - 1, locale), [
      t("itemExpiresIn", { remaining: relative.format(1, "second") }), estimatedEnd,
    ], locale);
    assert.deepEqual(itemExpiryLines(expires, expires, locale), [t("itemExpired")], locale);
    assert.deepEqual(itemExpiryLines(0, now, locale), [t("itemExpired")], locale);
  }
});

test("an open item card survives a failed refresh only for its authorized slot and native item", () => {
  const item = { name: "Potion", model: 8 };
  const data = { item, character: "Blade", can_share: false, fingerprint: "first" };
  const temporary = new ApiError(503, "Unavailable");
  assert.equal(selectedCardDetails(item, { data, error: temporary }), data);
  assert.equal(selectedCardDetails(item, { error: temporary }), undefined);
  assert.equal(selectedCardDetails(item, { data: null, error: null }), null);
  assert.equal(selectedCardDetails({ ...item, model: 9 }, { data, error: temporary }), null);
  for (const status of [401, 403, 404, 409]) {
    assert.equal(selectedCardDetails(item, { data, error: new ApiError(status, "Rejected") }), null);
  }
});
