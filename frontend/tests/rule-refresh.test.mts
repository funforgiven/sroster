import assert from "node:assert/strict";
import { test } from "node:test";
import { matchesRuleMarker } from "../src/lib/saved-item-rules.ts";

const page = { status: "ready", source: "locale_shared", revision: "first", search_locale: "tr" } as const;
const marker = { ...page, fresh: true, editable: true, ez_status: "ready" } as const;

test("keep rows on screen while a new rule revision is being fetched, require the exact revision for edits", () => {
  const newer = { ...marker, revision: "second" };
  for (const catalog of ["pick_rules", "trade_items", "town_buy", "stall_rules"] as const) {
    assert.equal(matchesRuleMarker(catalog, page, newer, false, false), true);
    assert.equal(matchesRuleMarker(catalog, page, newer, false, true), false);
    assert.equal(matchesRuleMarker(catalog, page, marker, false, true), true);
    assert.equal(matchesRuleMarker(catalog, page, undefined, false, false), false);
    assert.equal(matchesRuleMarker(catalog, page, { ...marker, status: "unavailable" }, false, false), false);
    assert.equal(matchesRuleMarker(catalog, page, { ...marker, search_locale: null }, false, false), false);
  }
});

test("switching the native filter source or losing the EZ catalog clears the displayed choices", () => {
  assert.equal(matchesRuleMarker("pick_rules", page, { ...marker, source: "personal" }, false, false), false);
  assert.equal(matchesRuleMarker("pick_rules", page, { ...marker, ez_status: "unavailable" }, true, false), false);
});
