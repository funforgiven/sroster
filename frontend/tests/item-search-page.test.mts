import assert from "node:assert/strict";
import { test } from "node:test";
import { previousPageOffset } from "../src/lib/offset-pagination.ts";

test("offset pages can return directly to the remaining page after results shrink", () => {
  assert.equal(previousPageOffset(150, 77, 50), 50);
  assert.equal(previousPageOffset(100, 50, 0), 0);
  assert.equal(previousPageOffset(50, 0, 0), 0);
  assert.equal(previousPageOffset(0, 0, null), null);
});

test("an older receiver's matching count recovers pages and keeps the previous control usable while loading", () => {
  assert.equal(previousPageOffset(150, 51), 50);
  assert.equal(previousPageOffset(100, 50), 0);
  assert.equal(previousPageOffset(100, 101), 50);
  assert.equal(previousPageOffset(100, 51, 100), 50);
  assert.equal(previousPageOffset(50), 0);
  assert.equal(previousPageOffset(100, -3), 50);
});
