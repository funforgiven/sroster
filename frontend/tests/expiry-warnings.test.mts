import assert from "node:assert/strict";
import { test } from "node:test";
import { entitlementWarningStyle, remainingEntitlementSeconds } from "../src/lib/entitlement-clock.ts";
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

test("the countdown advances from the receiver clock without more reports", () => {
  const receiver = { now: 10_000, receivedMs: 2_000_250 };
  const endsAt = receiver.now + 4;
  assert.equal(remainingEntitlementSeconds(endsAt, 2_000_000, receiver), 4);
  assert.equal(remainingEntitlementSeconds(endsAt, 2_000_999, receiver), 4);
  assert.equal(remainingEntitlementSeconds(endsAt, 2_003_999, receiver), 1);
  assert.equal(remainingEntitlementSeconds(endsAt, 2_004_250, receiver), 0);
  assert.equal(remainingEntitlementSeconds(endsAt, 2_090_000, receiver), 0);
});

test("fresh receiver time and a renewed period replace their earlier values", () => {
  const initial = { now: 10_000, receivedMs: 2_000_000 };
  const restored = { now: 10_006, receivedMs: 2_005_000 };
  assert.equal(remainingEntitlementSeconds(10_004, 2_005_000, initial), 0);
  assert.equal(remainingEntitlementSeconds(10_014, 2_005_000, restored), 8);
  assert.equal(remainingEntitlementSeconds(null, 2_005_000, restored), 0);
  assert.equal(remainingEntitlementSeconds(2007, 2_005_000), 2);
});

test("warning styles begin on the exact configured boundary and clear on expiry", () => {
  for (const days of [1, 3, 7]) {
    const settings = { revision: 1, days, style: "pulsing" } as const;
    const boundary = days * 86_400;
    assert.equal(entitlementWarningStyle(boundary + 1, settings), undefined);
    assert.equal(entitlementWarningStyle(boundary, settings), "pulsing");
    assert.equal(entitlementWarningStyle(1, { ...settings, style: "color" }), "color");
    assert.equal(entitlementWarningStyle(0, settings), undefined);
    assert.equal(entitlementWarningStyle(1, undefined), undefined);
  }
});
