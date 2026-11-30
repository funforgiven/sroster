import assert from "node:assert/strict";
import { test } from "node:test";
import {
  clampColumnWidth,
  defaultColumnWidth,
  keyboardColumnWidth,
  withColumnWidth,
} from "../src/lib/roster-column-widths.ts";

const limits = { min: 64, max: 640 };

test("pointer and keyboard adjustments obey the same width limits", () => {
  assert.equal(clampColumnWidth(63, limits), 64);
  assert.equal(clampColumnWidth(200.6, limits), 201);
  assert.equal(clampColumnWidth(641, limits), 640);
  assert.equal(keyboardColumnWidth("ArrowLeft", 65, limits), 64);
  assert.equal(keyboardColumnWidth("ArrowRight", 636, limits), 640);
  assert.equal(keyboardColumnWidth("Home", 200, limits), 64);
  assert.equal(keyboardColumnWidth("End", 200, limits), 640);
  assert.equal(keyboardColumnWidth("Enter", 200, limits), null);
  assert.equal(keyboardColumnWidth("Tab", 200, limits), undefined);
});

test("resetting a single track preserves hidden or unrelated overrides", () => {
  const saved = { status: 92, gold: 284, camp: 160 };
  assert.deepEqual(withColumnWidth(saved, "status", null),
    { gold: 284, camp: 160 });
  assert.deepEqual(withColumnWidth(saved, "gold", defaultColumnWidth("gold")), { status: 92, camp: 160 });
  assert.deepEqual(withColumnWidth(saved, "camp", 200), { status: 92, gold: 284, camp: 200 });
  assert.deepEqual(saved, { status: 92, gold: 284, camp: 160 });
});
