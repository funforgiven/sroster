import assert from "node:assert/strict";
import { test } from "node:test";
import { journalRefreshDelay } from "../src/lib/history-page.ts";

test("the server deadline can expire an Older cursor before any displayed row", () => {
  const page = { now: 100_000, expires_at: 100_006, receivedAt: 42_000, events: [{ at: 13_650 }] };
  assert.equal(journalRefreshDelay([page], "24h", false, 44_000), 4000);
  assert.equal(journalRefreshDelay([page], "24h", false, 48_000), 250);
});

test("an empty older page does not cancel the expiry of a previously loaded page", () => {
  const first = { now: 100_000, expires_at: 100_006, receivedAt: 15_000, events: [{ at: 13_605 }] };
  const empty = { now: 100_003, expires_at: null, receivedAt: 18_000, events: [] };
  assert.equal(journalRefreshDelay([first, empty], "24h", false, 19_000), 2000);
  assert.equal(journalRefreshDelay([empty], "24h", false, 19_000), false);
});

test("legacy pages derive expiry from the oldest row and ignore missing clocks", () => {
  const older = { now: 100_000, receivedAt: 20_000, events: [{ at: 14_000 }, { at: 13_600 }] };
  assert.equal(journalRefreshDelay([older], "24h", false, 20_000), 1000);
  assert.equal(journalRefreshDelay([older], "24h", false, 19_000), 1000);
  assert.equal(journalRefreshDelay([older], "7d", false, 20_000), 3_600_000);
  assert.equal(journalRefreshDelay([{ ...older, now: undefined }], "24h", false, 20_000), false);
});

test("marked and all-time journals have no moving deadline", () => {
  const page = { now: 100_000, expires_at: 100_006, receivedAt: 15_000, events: [{ at: 13_605 }] };
  assert.equal(journalRefreshDelay([page], "24h", true, 19_000), false);
  assert.equal(journalRefreshDelay([page], "all", false, 19_000), false);
});
