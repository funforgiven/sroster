import assert from "node:assert/strict";
import { test } from "node:test";
import { nextRouteDispatch, routeReceiptInFlight, slotRetryDelay } from "../src/lib/route-calculation.ts";

const first = { key: "first draft", id: "first request", startedAt: 1_000 };
const defaults = {
  key: first.key,
  lastDispatched: first.key,
  native: true,
  active: true,
  blocked: false,
  rateLimited: false,
  attempt: first,
  slotAvailableAt: 0,
  now: 2_000,
};

test("a route receipt keeps polling before its first snapshot and during transient failures", () => {
  for (const status of [undefined, "queued", "running"]) {
    for (const failure of [undefined, 429, 502, 503]) {
      assert.equal(routeReceiptInFlight(status, failure), true);
    }
    for (const failure of [400, 401, 403, 404, 409]) {
      assert.equal(routeReceiptInFlight(status, failure), false);
    }
  }
  for (const status of ["ready", "cancelled", "expired", "unavailable"]) {
    assert.equal(routeReceiptInFlight(status), false);
    assert.equal(routeReceiptInFlight(status, 503), false);
  }
});

test("route edits coalesce while the previous request owns the calculation slot", () => {
  const queued = { ...defaults, blocked: true };
  for (const key of ["intermediate edit", "latest edit"]) {
    assert.equal(nextRouteDispatch({ ...queued, key }), null);
  }
  assert.equal(nextRouteDispatch(defaults), null);
  assert.deepEqual(nextRouteDispatch({ ...defaults, key: "latest edit" }), { delay: 320 });
});

test("a busy slot delays the latest draft and a same-draft retry retains its request ID", () => {
  const busy = { ...defaults, rateLimited: true, slotAvailableAt: 2_000 + slotRetryDelay };
  assert.deepEqual(nextRouteDispatch(busy), { delay: slotRetryDelay, retry: first });
  assert.deepEqual(nextRouteDispatch({ ...busy, key: "latest edit", now: 2_700 }), { delay: 4_300 });
  assert.deepEqual(nextRouteDispatch({ ...busy, key: "latest edit", now: 7_001 }), { delay: 320 });
  assert.deepEqual(nextRouteDispatch({ ...busy, now: busy.slotAvailableAt }), { delay: 0, retry: first });
});

test("retries are bounded and an invalidated draft or a different error schedules nothing", () => {
  const busy = { ...defaults, rateLimited: true, slotAvailableAt: first.startedAt + 50_000 };
  assert.deepEqual(nextRouteDispatch({ ...busy, now: 47_000 }), { delay: 4_000, retry: first });
  assert.equal(nextRouteDispatch({ ...busy, now: 47_000, slotAvailableAt: busy.slotAvailableAt + 1 }), null);
  assert.equal(nextRouteDispatch({ ...busy, now: busy.slotAvailableAt + 1 }), null);
  assert.equal(nextRouteDispatch({ ...busy, key: null }), null);
  assert.equal(nextRouteDispatch({ ...busy, rateLimited: false }), null);
  assert.equal(nextRouteDispatch({ ...busy, attempt: { ...first, key: "retired draft" } }), null);
});

test("manual route compilation uses its own debounce and ignores a native cooldown", () => {
  const busy = { ...defaults, native: false, rateLimited: true, slotAvailableAt: 7_000 };
  assert.equal(nextRouteDispatch(busy), null);
  assert.deepEqual(nextRouteDispatch({ ...busy, key: "manual draft" }), { delay: 160 });
  assert.equal(nextRouteDispatch({ ...busy, key: "manual draft", blocked: true }), null);
});

test("an idle map defers new calculations and bounded retries until Continue", () => {
  const draft = { ...defaults, key: "latest unseen draft" };
  assert.equal(nextRouteDispatch({ ...draft, active: false }), null);
  assert.equal(nextRouteDispatch({ ...draft, active: false, native: false }), null);
  assert.deepEqual(nextRouteDispatch(draft), { delay: 320 });

  const retry = { ...defaults, rateLimited: true, slotAvailableAt: 2_000 + slotRetryDelay };
  assert.equal(nextRouteDispatch({ ...retry, active: false }), null);
  assert.deepEqual(nextRouteDispatch(retry), { delay: slotRetryDelay, retry: first });
  assert.equal(nextRouteDispatch({ ...retry, now: 51_001 }), null);
});
