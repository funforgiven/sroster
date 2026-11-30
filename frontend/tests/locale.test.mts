import assert from "node:assert/strict";
import { test } from "node:test";
import { accountCopy, deletionWord } from "../src/lib/account-copy.ts";
import { copyFor, localeNames, type Locale } from "../src/lib/locale.ts";

test("each account translation keeps the same placeholders and confirmation word", () => {
  function placeholders(message: string) {
    return [...message.matchAll(/\{[a-zA-Z]+\}/g)].map(([token]) => token).sort();
  }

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
