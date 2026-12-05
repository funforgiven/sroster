import assert from "node:assert/strict";
import test from "node:test";
import { carriedBag, carriedCountsDuringHandoff, FIRST_CARRIED_SLOT } from "../src/lib/carried-bag.ts";

const items = Array.from({ length: 18 }, (_, index) => ({ name: "Potion", slot: FIRST_CARRIED_SLOT + index }));
const report = { inventory: items, free_slots: 14, received_at: 101, reported_at: 100, online: true };
const sample = { at: 101, report_at: 100, contents: { size: 45, items } };
const groups = [{ slots: [13], quantity_total: "1", unknown_quantity_places: 0 }];

test("server Count rows stay mounted across counts-only reports in either arrival order", () => {
  const slots = [13, 45, 77].map((slot, i) => ({
    slot, name: "HP potion", model: 8, code: "ITEM_HP", plus: 1, quantity: i === 1 ? undefined : 3,
  }));
  const groups = [{ slots: [13, 45, 77], quantity_total: "6", unknown_quantity_places: 1 }];
  const confirmed = { at: 100, items: slots, groups };
  const previousFrame = { report_at: 100, groups };
  const next = { online: true, reported_at: 130 };
  assert.equal(carriedCountsDuringHandoff(next, slots.map(item => ({ ...item })), previousFrame, confirmed)?.groups, groups);
  assert.equal(carriedCountsDuringHandoff({ ...next, reported_at: 100 }, slots, { ...previousFrame, report_at: 130 }, confirmed)?.groups, groups);
  for (const change of [{ slot: 46 }, { model: 9 }, { name: "Scroll" }, { code: "OTHER" }, { plus: 0 }, { quantity: 0 }]) {
    assert.equal(carriedCountsDuringHandoff(next, [slots[0], { ...slots[1], ...change }, slots[2]], previousFrame, confirmed), undefined);
  }
  assert.equal(carriedCountsDuringHandoff(next, slots.slice(1), previousFrame, confirmed), undefined);
  assert.equal(carriedCountsDuringHandoff(next, slots, { report_at: 100, groups: null }, confirmed), undefined);
  assert.equal(carriedCountsDuringHandoff(next, slots, { report_at: 200, groups }, confirmed), undefined);
  assert.equal(carriedCountsDuringHandoff({ ...next, online: false }, slots, previousFrame, confirmed), undefined);
});

test("looting keeps one complete server Count projection until the next one arrives in the same run", () => {
  const items = [{ slot: 13, model: 8, name: "HP potion", quantity: 5 }];
  const groups = [{ slots: [13], quantity_total: "5", unknown_quantity_places: 0 }];
  const previous = { since: 80, at: 100, items, groups };
  const frame = { report_at: 100, groups };
  const current = { online: true, reported_at: 131, overview_since: 80 };
  const replacement = [{ slot: 13, model: 11, name: "Sword" }];
  for (const changed of [[{ ...items[0], quantity: 6 }], [...items, { ...items[0], slot: 45 }], replacement]) {
    assert.deepEqual(carriedCountsDuringHandoff(current, changed, frame, previous), { items, groups, slotTargets: false });
  }
  assert.deepEqual(carriedCountsDuringHandoff(current, items, frame, previous), { items, groups, slotTargets: true });
  assert.equal(carriedCountsDuringHandoff({ ...current, overview_since: 131 }, replacement, frame, previous), undefined);
  assert.equal(carriedCountsDuringHandoff({ ...current, reported_at: 160 }, replacement, frame, previous), undefined);
  assert.equal(carriedCountsDuringHandoff(current, [], frame, previous), undefined);
  const replacedBag = carriedBag({ ...report, ...current, previous_snapshot_at: 100, inventory: replacement },
    { ...sample, contents: { size: 45, items } }, frame);
  assert.equal(replacedBag.items, replacement);
  assert.equal(replacedBag.groups, undefined);
});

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
