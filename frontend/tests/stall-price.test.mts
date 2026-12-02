import assert from "node:assert/strict";
import { test } from "node:test";
import { stackPrice, unitPrice } from "../src/lib/stall-price.ts";

test("stall prices preserve exact totals, whole unit quotes and fractional comparisons", () => {
  assert.equal(unitPrice({ total_gold: "101", quantity: 3 }, "en"), "33 + 2/3");
  assert.equal(unitPrice({ total_gold: "2", quantity: 4 }, "en"), "1/2");
  assert.equal(stackPrice({ total_gold: "9007199254740993", quantity: 1 }, "en"), "9,007,199,254,740,993");
  assert.equal(unitPrice({ total_gold: "9007199254740993", quantity: 1 }, "en"), "9,007,199,254,740,993");
  assert.equal(stackPrice({ unit_gold: 9_007_199_254_740_991, quantity: 7 }, "en"), "63,050,394,783,186,937");
  assert.equal(stackPrice({ unit_gold: 9_007_199_254_740_991, quantity: 10_000 }, "en"), "90,071,992,547,409,910,000");
  assert.equal(unitPrice({ total_gold: "12345", quantity: 6 }, "de"), "2.057 + 1/2");
  assert.equal(unitPrice({ total_gold: "12345", quantity: 6 }, "es"), "2057 + 1/2");
  assert.equal(unitPrice({ total_gold: "0", quantity: 7 }, "en"), "0");
  assert.equal(stackPrice({ quantity: 4 }, "en"), null);
});
