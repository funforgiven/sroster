import assert from "node:assert/strict";
import { test } from "node:test";
import { historyMarkDraftKey, historyMarkScopeMatches, historyMarkTargetIds } from "../src/lib/history-mark.ts";
import { journalRefreshDelay } from "../src/lib/history-page.ts";
import { historyCopy } from "../src/lib/history-copy.ts";
import { historySampleTime, observesDailySummary } from "../src/lib/history-day.ts";
import { dailyCopy } from "../src/lib/history-measurement-copy.ts";
import { copyFor, localeNames, type Locale } from "../src/lib/locale.ts";

test("mark review accepts a reorder and requires review when a character is replaced or lost", () => {
  const original = [{ id: 62 }, { id: 4 }];
  const reviewed = historyMarkTargetIds(original);
  assert.deepEqual(original, [{ id: 62 }, { id: 4 }]);
  assert.deepEqual(reviewed, [4, 62]);
  assert.ok(historyMarkScopeMatches(reviewed, historyMarkTargetIds([...original].reverse())));
  assert.ok(!historyMarkScopeMatches(reviewed, historyMarkTargetIds([{ id: 62 }, { id: 81 }])));
  assert.ok(!historyMarkScopeMatches(reviewed, historyMarkTargetIds([{ id: 62 }])));
  assert.ok(!historyMarkScopeMatches(reviewed, historyMarkTargetIds([])));
});

test("the in-memory draft key stays stable across a grant refresh and isolates sessions and editors", () => {
  const key = historyMarkDraftKey("author", "group:camp");
  assert.deepEqual(key, historyMarkDraftKey("author", "group:camp"));
  assert.notDeepEqual(key, historyMarkDraftKey("other", "group:camp"));
  assert.notDeepEqual(key, historyMarkDraftKey("author", "roster"));
  assert.notDeepEqual(key, historyMarkDraftKey("author", "group:other"));
});

test("mark review help and status cover every language and retain the saved name", () => {
  const keys = ["markHelp", "markTargets", "markScopeChanged", "markScopeUnavailable", "reviewMarkScope", "savingMark"] as const;
  const name = "Akşam Rotası {name}";
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(historyCopy, locale);
    for (const key of keys) {
      assert.ok(t(key).trim(), key);
      if (locale !== "en") assert.notEqual(t(key), historyCopy[key][0], key);
    }
    assert.ok(t("viewSinceMark", { name }).includes(name));
  }
});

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

test("an older attempt page keeps its own server and client receipt clocks", () => {
  const head = { now: 500_000, expires_at: 500_028, receivedAt: 20_000, events: [{ at: 413_630 }] };
  const older = { now: 500_007, expires_at: 500_010, receivedAt: 27_000, events: [{ at: 413_609 }] };
  assert.equal(journalRefreshDelay([head, older], "24h", false, 28_000), 2000);
  assert.equal(journalRefreshDelay([head, older], "24h", false, 30_000), 250);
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

test("a selected closed day stays observable when the local calendar rolls over", () => {
  assert.equal(observesDailySummary("2026-12-02", "2026-12-02"), true);
  assert.equal(observesDailySummary("2026-12-02", "2026-12-03"), true);
  assert.equal(observesDailySummary("2026-12-02", "2026-12-04"), false);
  assert.equal(observesDailySummary("2028-02-29", "2028-03-01"), true);
  assert.equal(observesDailySummary("2026-12-31", "2027-01-01"), true);
  assert.equal(observesDailySummary("2026-12-03", "2026-12-02"), false);
});

test("daily summary report windows distinguish both occurrences of a repeated hour", () => {
  const first = Date.parse("2026-11-01T05:30:00Z") / 1000;
  const second = Date.parse("2026-11-01T06:30:00Z") / 1000;
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(dailyCopy, locale);
    const localTime = historySampleTime("America/New_York", locale);
    const a = localTime(first);
    const b = localTime(second);
    assert.notEqual(a, b);
    assert.ok(t("oneReport", { count: "1", time: a }).includes(a));
    const range = t("multipleReports", { count: "2", first: a, last: b });
    assert.ok(range.includes(a) && range.includes(b));
  }
  const localTime = historySampleTime("America/New_York", "en");
  assert.match(localTime(first), /1:30:00.*GMT-4/);
  assert.match(localTime(second), /1:30:00.*GMT-5/);
});
