import assert from "node:assert/strict";
import { test } from "node:test";
import { alchemyChoices } from "../src/lib/alchemy-choices.ts";

const items = [
  { slot: 13, name: "Reported sword", model: 144, quantity: 1, plus: 2 },
  { slot: 20, name: "Reported potion", model: 450, quantity: 10, plus: 0 },
  { slot: 23, name: "Unknown plus", model: 145, quantity: 1 },
  { slot: 24, name: "Maximum plus", model: 146, quantity: 1, plus: 255 },
];

test("showing every reported item keeps Plus eligibility bound to publisher revisions", () => {
  const revisions = { 13: "first", 23: "unknown", 24: "maximum", 99: "not-carried" };
  const eligible = alchemyChoices(items, revisions, false);
  const all = alchemyChoices(items, revisions, true);
  assert.deepEqual(eligible.map(({ item }) => item.slot), [13]);
  assert.deepEqual(all.map(({ item }) => item.slot), [13, 20, 23, 24]);
  assert.deepEqual(all.map(({ revision }) => revision), ["first", undefined, undefined, undefined]);
  assert.equal(eligible[0].key, all[0].key);
  assert.deepEqual(alchemyChoices(items, undefined, false), []);
});

test("a moved, changed or newly ineligible item cannot reuse the old selection", () => {
  const sword = items[0];
  const previous = alchemyChoices([sword], { 13: "first" }, true)[0].key;
  for (const [item, revisions] of [
    [{ ...sword, slot: 14 }, { 14: "first" }],
    [{ ...sword, model: 145 }, { 13: "first" }],
    [sword, { 13: "second" }],
    [sword, undefined],
  ] as const) {
    assert.notEqual(alchemyChoices([item], revisions, true)[0].key, previous);
  }
});
