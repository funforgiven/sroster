import assert from "node:assert/strict";
import { test } from "node:test";
import { defaultMapIdleMinutes, remainingMapActivity } from "../src/lib/map-idle.ts";

test("map inactivity reaches zero at the exact saved interval", () => {
  const started = 1_000_000;
  assert.equal(defaultMapIdleMinutes, 15);
  for (const minutes of [5, 15, 30, 60]) {
    const deadline = started + minutes * 60_000;
    assert.equal(remainingMapActivity(started, deadline - 1, minutes), 1);
    assert.equal(remainingMapActivity(started, deadline, minutes), 0);
    assert.equal(remainingMapActivity(started, deadline + 72_000, minutes), 0);
  }
});

test("activity renews the deadline and a background gap counts as idle time", () => {
  const active = 100_000;
  const shownAgain = active + 10 * 60_000;
  assert.equal(remainingMapActivity(active, shownAgain, 5), 0);
  assert.equal(remainingMapActivity(shownAgain, shownAgain, 5), 300_000);
  assert.equal(remainingMapActivity(shownAgain, shownAgain - 10_000, 5), 300_000);
});

test("a saved interval change uses the activity already elapsed on this map", () => {
  const lastActivity = 1_000_000;
  const changedAt = lastActivity + 8 * 60_000;
  assert.equal(remainingMapActivity(lastActivity, changedAt, 15), 7 * 60_000);
  assert.equal(remainingMapActivity(lastActivity, changedAt, 5), 0);
  assert.equal(remainingMapActivity(lastActivity, changedAt, 30), 22 * 60_000);
});
