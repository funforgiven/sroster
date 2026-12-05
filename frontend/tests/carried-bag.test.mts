import assert from "node:assert/strict";
import test from "node:test";
import { carriedBag, FIRST_CARRIED_SLOT } from "../src/lib/carried-bag.ts";

const items = Array.from({ length: 18 }, (_, index) => ({ name: "Potion", slot: FIRST_CARRIED_SLOT + index }));
const report = { inventory: items, free_slots: 14, received_at: 101, reported_at: 100, online: true };
const sample = { at: 101, report_at: 100, contents: { size: 45, items } };
const groups = [{ slots: [13], quantity_total: "1", unknown_quantity_places: 0 }];

test("a 32-slot bag stays one page through both arrival orders, native lease expiry and reconnect", () => {
  const nextReport = { ...report, received_at: 131, reported_at: 130, previous_snapshot_at: 100 };
  const nextContainer = { ...sample, at: 132, report_at: 130 };
  for (const result of [
    carriedBag(report), carriedBag(report, sample), carriedBag(nextReport, sample),
    carriedBag(report, nextContainer), carriedBag(nextReport, nextContainer), carriedBag(nextReport),
  ]) {
    assert.equal(result.capacity, 32);
    assert.equal(result.items, items);
  }
});

test("a native three-page bag keeps its capacity even with every occupied slot on page one", () => {
  const expanded = { ...report, free_slots: 78 };
  assert.equal(carriedBag(expanded).capacity, 96);
  assert.equal(carriedBag(expanded, { ...sample, contents: { size: 109, items } }).capacity, 96);
  assert.equal(carriedBag({ ...expanded, free_slots: null }).capacity, null);
});

test("bag contents and grouped counts stay together while a continuous report catches up", () => {
  const next = { ...report, received_at: 131, reported_at: 130, previous_snapshot_at: 100 };
  assert.deepEqual(carriedBag(next, sample, { report_at: 100, groups }), {
    items, capacity: 32, groups, at: 101,
  });
  const cleared = { ...next, inventory: [], free_slots: 32 };
  assert.deepEqual(carriedBag(cleared, sample, { report_at: 100, groups }), {
    items: [], capacity: 32, groups: [], at: 131,
  });
  assert.equal(carriedBag(report, { ...sample, contents: null }).items, undefined);
  assert.equal(carriedBag(next, undefined, { report_at: 100, groups }).groups, undefined);
  assert.equal(carriedBag(next, undefined, { report_at: 130, groups }).groups, groups);
});

test("a changed login, an offline report or an unavailable inventory never borrow the previous bag", () => {
  const current = { inventory: [{ slot: 60, name: "Scroll" }], free_slots: 0, received_at: 131, reported_at: 130, online: true };
  const staleCounts = { report_at: 100, groups };
  assert.equal(carriedBag(current, sample, staleCounts).items, current.inventory);
  assert.equal(carriedBag(current, sample, staleCounts).capacity, 48);
  assert.equal(carriedBag(current, sample, staleCounts).groups, undefined);
  assert.equal(carriedBag({ ...current, previous_snapshot_at: 100, online: false }, sample).items, current.inventory);
  assert.equal(carriedBag({ ...current, previous_snapshot_at: 100, inventory: undefined }, sample).items, undefined);
});
