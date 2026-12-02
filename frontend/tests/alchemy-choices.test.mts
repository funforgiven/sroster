import assert from "node:assert/strict";
import { test } from "node:test";
import { alchemyChoices, matchesAlchemyPlusReview } from "../src/lib/alchemy-choices.ts";
import {
  alchemyCommandResult, alchemyCopy, alchemyGearName, alchemyGuidance, alchemyMaterial, alchemyModes, alchemyThresholdCopy,
} from "../src/lib/alchemy-copy.ts";
import { copyFor, localeNames, type Locale } from "../src/lib/locale.ts";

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

test("an open Plus review only accepts the selected slot revision and an attainable target", () => {
  const sword = items[0];
  const [original] = alchemyChoices([sword], { 13: "original" }, false);
  const review = { key: original.key, slot: 13, expected_revision: "original", target: 5 };
  assert.equal(matchesAlchemyPlusReview(original, review), true);
  const [sameModelReplacement] = alchemyChoices([sword], { 13: "replaced" }, false);
  assert.equal(matchesAlchemyPlusReview(sameModelReplacement, review), false);
  assert.equal(matchesAlchemyPlusReview(undefined, review), false);
  assert.equal(matchesAlchemyPlusReview(original, { ...review, slot: 14 }), false);
  assert.equal(matchesAlchemyPlusReview(original, { ...review, target: 2 }), false);
});

test("alchemy labels and guidance cover all locales with the same input and mode identifiers", () => {
  assert.deepEqual(Object.keys(alchemyModes), ["Plus", "Attribute", "Alchemic", "Dismantle", "Disjoint", "Upgrade", "Job Blues"]);
  assert.deepEqual(Object.keys(alchemyGuidance), Object.keys(alchemyModes).filter((mode) => mode !== "Plus"));
  assert.deepEqual(Object.keys(alchemyThresholdCopy), ["powder_from", "astral_from", "steady_from", "immortal_from", "lucky_from"]);
  const placeholders = (message: string) => [...message.matchAll(/\{[a-zA-Z]+\}/g)].map(([token]) => token).sort();
  for (const dictionary of [alchemyCopy, alchemyModes, alchemyGuidance, alchemyThresholdCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const entry of entries) {
        assert.ok(entry.trim(), key);
        assert.deepEqual(placeholders(entry), placeholders(entries[0]), key);
      }
    }
  }
});

test("alchemy text preserves native names and decimal model IDs, and localizes unknown results", () => {
  const item = "Dragon Blade {name}";
  const stone = "Astral Çağrı";
  const attempt = { slot: 13, success: true, model: 4085, stone: { kind: "attribute" as const, model: 54321, name: stone } };
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const text = copyFor(alchemyCopy, locale);
    assert.ok(text("startWarning", { name: item }).includes(item));
    const values = { item, slot: "13", name: "Rooftrollen", server: "Legion" };
    assert.ok(Object.values(values).every((value) => text("reviewPlusTarget", values).includes(value)));
    assert.equal(alchemyMaterial(attempt, locale), stone);
    assert.ok(alchemyGearName(item, 4085, locale).includes(item));
    assert.ok(alchemyGearName(item, 4085, locale).endsWith("4085"));
  }
  assert.equal(alchemyMaterial({ ...attempt, stone: { ...attempt.stone, name: null } }, "pt-BR"), "Pedra de atributo · Modelo 54321");
  assert.equal(alchemyCommandResult("start_alchemy", "unconfirmed", "de"), "Alchemie starten · Unbestätigt");
  assert.equal(alchemyCommandResult("stop_alchemy", "future_status", "es"), "Detener alquimia · Estado desconocido");
});
