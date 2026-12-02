import assert from "node:assert/strict";
import { test } from "node:test";
import { latestExpiryWarningOptions, type ExpiryOptions } from "../src/lib/expiry-warning-options.ts";

test("a delayed warning preference response cannot restore an older setting or choice list", () => {
  const older: ExpiryOptions = {
    settings: { revision: 1, days: 1, style: "color" }, days: [1, 3], styles: ["color"],
  };
  const current: ExpiryOptions = {
    settings: { revision: 2, days: 7, style: "pulsing" }, days: [1, 3, 7], styles: ["color", "pulsing"],
  };
  assert.equal(latestExpiryWarningOptions(undefined, older), older);
  assert.equal(latestExpiryWarningOptions(older, current), current);
  assert.equal(latestExpiryWarningOptions(current, older), current);
});
