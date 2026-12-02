import assert from "node:assert/strict";
import { test } from "node:test";
import { previousItemSearchPage } from "../src/lib/item-search-page.ts";

test("the open search can return directly to the remaining page after results shrink", () => {
  assert.equal(previousItemSearchPage(150, { places: 77, previous_offset: 50 }), 50);
  assert.equal(previousItemSearchPage(100, { places: 50, previous_offset: 0 }), 0);
  assert.equal(previousItemSearchPage(50, { places: 0, previous_offset: 0 }), 0);
  assert.equal(previousItemSearchPage(0, { places: 0, previous_offset: null }), null);
});

test("an older receiver's matching count recovers pages and keeps the previous control usable while loading", () => {
  assert.equal(previousItemSearchPage(150, { places: 51 }), 50);
  assert.equal(previousItemSearchPage(100, { places: 50 }), 0);
  assert.equal(previousItemSearchPage(100, { places: 101 }), 50);
  assert.equal(previousItemSearchPage(100, { places: 51, previous_offset: 100 }), 50);
  assert.equal(previousItemSearchPage(50), 0);
});
