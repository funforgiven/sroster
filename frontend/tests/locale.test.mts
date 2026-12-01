import assert from "node:assert/strict";
import { test } from "node:test";
import { accountCopy, deletionWord } from "../src/lib/account-copy.ts";
import { eventDetailCopy, eventKindCopy, historyCopy, historyItemCopy } from "../src/lib/history-copy.ts";
import { describe, eventKindLabel, eventKinds, levelDuration, type HistoryEvent } from "../src/lib/history-events.ts";
import { copyFor, localeNames, type Locale } from "../src/lib/locale.ts";

function placeholders(message: string) {
  return [...message.matchAll(/\{[a-zA-Z]+\}/g)].map(([token]) => token).sort();
}

test("each account translation keeps the same placeholders and confirmation word", () => {
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const translate = copyFor(accountCopy, locale);
    for (const key of Object.keys(accountCopy) as (keyof typeof accountCopy)[]) {
      assert.ok(translate(key), `${key} in ${locale}`);
      assert.deepEqual(placeholders(translate(key)), placeholders(accountCopy[key][0]), `${key} in ${locale}`);
    }
    const instruction = translate("confirmDelete", { word: deletionWord });
    assert.match(instruction, /\bDELETE\b/);
    assert.deepEqual(placeholders(instruction), []);
  }
});

test("interpolating a character label preserves native names and supports translated word order", () => {
  const translate = copyFor(accountCopy, "tr");
  assert.equal(
    translate("openCharacter", { name: "Scout $& {server}", server: "Legion $1" }),
    "Legion $1 sunucusundaki Scout $& {server} karakterini aç",
  );
  assert.equal(translate("guideStep", { total: "10", current: "3" }), "Adım 3/10");
});

test("History copy has a translation with the same placeholders in each supported language", () => {
  for (const dictionary of [historyCopy, historyItemCopy, eventKindCopy, eventDetailCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  const t = copyFor(historyCopy, "tr");
  assert.equal(t("sinceNamedMark", { name: "Boss $& {name}" }), "Boss $& {name} işaretinden itibaren");
  assert.deepEqual(eventKinds.slice(0, 5), ["all", "drops", "gold", "storage_deposit", "levels"]);
  assert.equal(eventKindLabel("rare_drop", "de"), "Seltene Beute");
  assert.equal(eventKindLabel("future_native_kind", "pt-BR"), "future_native_kind");
});

test("History descriptions localize measured values and preserve names, model IDs and zero", () => {
  const event: HistoryEvent = {
    id: 1, at: 123, kind: "gold", label: null, amount: 12345, previous: 0,
    elapsed_seconds: null, character_id: 2, character: "Scout", server: "Legion",
  };
  assert.equal(describe(event, "de"), "0 → 12.345 Gold");
  assert.equal(describe({ ...event, kind: "storage_deposit" }, "es"), "Se depositaron 12.345 de oro");
  assert.equal(describe({ ...event, kind: "drop", amount: 12345 }, "de"), "Modell 12345");
  assert.equal(describe({ ...event, kind: "alchemy_attempt", label: "芙蓉 $&", amount: 0,
    alchemy_attempt: { slot: 14, success: false, model: 12345 } }, "de"), "芙蓉 $& · Fehlgeschlagen · +0");
  assert.equal(describe({ ...event, kind: "job_level_up", previous: 4, amount: 5,
    elapsed_seconds: 3660 }, "tr"), "Meslek seviyesi 4 → 5 · 1 sa. 1 dk.");
  assert.equal(levelDuration(3660), "1h 1m");
  assert.equal(levelDuration(0, "de"), "0 Sek.");
  assert.equal(levelDuration(null, "de"), null);
});
