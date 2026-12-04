import assert from "node:assert/strict";
import { test } from "node:test";
import { QueryClient, QueryObserver } from "@tanstack/react-query";
import { currentMapFloor, flowerSpotAt, heightInRange, inMapArea, itineraryArea, itineraryRegion, onMapFloor, outdoorRegion, panOffset, routeArrivalLeg, routeLegOnFloor, routePointArea, routeTerrainAnchor, terrainMatches,
  savedAreaGeometryKey, walkingDestinationRegion, wheelDeltaY, wheelZoom, type CaveMapScope } from "../src/lib/map-coordinates.ts";
import { distinctMapActors, interpolatePosition, mapPositionForReport, matchingMapMotion, suppressedActorNames, type LivePosition } from "../src/lib/map-positions.ts";
import { currentCharacterPosition, matchingLiveFrame, matchingLiveMapFrame, shareLiveFrames, telemetryFallbackOptions, withLiveMeasurements, type LiveFrame } from "../src/lib/live-measurements.ts";

test("saved area layers distinguish revisions and compare legacy geometry by its native fields", () => {
  const geometry = { center: { region: 32769, x: 100, y: 150 }, radius: 5, pick_radius: 10 };
  const key = savedAreaGeometryKey(geometry);
  assert.equal(savedAreaGeometryKey({ ...geometry, center: { y: 150, z: null, x: 100, region: 32769 } }), key);
  assert.notEqual(savedAreaGeometryKey({ ...geometry, center: { ...geometry.center, z: 0 } }), key);
  assert.notEqual(savedAreaGeometryKey({ ...geometry, radius: 6 }), key);
  assert.notEqual(savedAreaGeometryKey({ ...geometry, pick_radius: 11 }), key);
  assert.equal(savedAreaGeometryKey({ ...geometry, geometry_revision: "first" }), "first");
  assert.notEqual(savedAreaGeometryKey({ ...geometry, geometry_revision: "second" }), "first");
});

test("cave pins and captures use unique native bands for their own heights", () => {
  const focus = { server: "Legion", region: 32769, z: -10 };
  const scope: CaveMapScope = {
    server: "Legion", region: 32769, floor: {
      bounds: [-10.17, 10], overlaps: [[8, 20]], reusable_heights: [-10.17, 8],
    },
  };
  const floor = currentMapFloor(scope, focus);
  assert.equal(floor, scope.floor);
  assert.equal(onMapFloor(floor, -10), true);
  assert.equal(onMapFloor(floor, 8), false);
  assert.equal(onMapFloor(floor, 12), false);
  assert.equal(onMapFloor(floor, undefined), false);
  assert.equal(currentMapFloor(scope, { ...focus, z: 12 }), undefined);
  assert.equal(currentMapFloor(scope, { ...focus, server: "Other" }), undefined);
  assert.equal(currentMapFloor(scope, { ...focus, region: 32770 }), undefined);
  assert.equal(onMapFloor(currentMapFloor({ ...scope, floor: null }, focus), undefined), true);
  assert.equal(onMapFloor(currentMapFloor(undefined, { ...focus, region: 25000 }), undefined), true);
});

test("nearby actor markers cover roster members without a plotted pin and respect explicit hides", () => {
  const focus = { server: "Legion", region: 32769, z: -10 };
  const scope: CaveMapScope = {
    server: "Legion", region: 32769, floor: {
      bounds: [-20, 10], overlaps: [], reusable_heights: [-20, 10],
    },
  };
  const roster = [
    { id: 1, name: "SameFloor", z: 0 },
    { id: 2, name: "OtherFloor", z: 42 },
    { id: 3, name: "Hidden", z: 45 },
  ];
  const plotted = roster.filter(({ id, z }) => id !== 3 && onMapFloor(currentMapFloor(scope, focus), z));
  const actors = [
    { name: "samefloor", reporter: "Bard", x: 15 },
    { name: "OtherFloor", reporter: "Bard", x: 16 },
    { name: "Hidden", reporter: "Bard", x: 17 },
    { name: "otherfloor", reporter: "Wizard", x: 19 },
    { name: "NewArrival", reporter: "Wizard", x: 20 },
  ];
  assert.deepEqual(distinctMapActors(actors, suppressedActorNames(roster, plotted, [3])), [actors[1], actors[4]]);
  assert.deepEqual(distinctMapActors(actors, suppressedActorNames(roster, [], [3])), [actors[0], actors[1], actors[4]]);
  assert.deepEqual(distinctMapActors(actors, suppressedActorNames(roster, plotted, [])), [actors[1], actors[2], actors[4]]);
});

test("equal WebSocket frames keep stable references while a missing character is removed", () => {
  const frame = { id: 1, position: { region: 25000, x: 15, y: 4, z: 0, motion: "current:0" }, values: { hp: 62 } };
  const previous = new Map([[1, frame]]);
  assert.equal(shareLiveFrames(previous, new Map([[1, structuredClone(frame)]])), previous);
  const next = shareLiveFrames(previous, new Map([[1, { ...structuredClone(frame), values: { hp: 61 } }]]));
  assert.notEqual(next, previous);
  assert.equal(next.get(1)?.position, frame.position);
  assert.equal(shareLiveFrames(next, new Map()).size, 0);
});

test("foreground telemetry retries after five seconds and its last reading expires at six", (context) => {
  const client = new QueryClient();
  context.after(() => client.clear());
  let now = 20_000;
  context.mock.method(Date, "now", () => now);
  const options = telemetryFallbackOptions("viewer", 7, false);
  assert.equal(options.refetchInterval, 5000);
  assert.equal(options.refetchIntervalInBackground, false);
  client.setQueryData(options.queryKey, []);
  now += 5999;
  assert.equal(new QueryObserver(client, options).getCurrentResult().isStale, false);
  now += 1;
  assert.equal(new QueryObserver(client, options).getCurrentResult().isStale, true);
});

test("private telemetry fallback uses the focused endpoint and replaces its whole frame", async (context) => {
  const client = new QueryClient();
  context.after(() => client.clear());
  const current: LiveFrame = { id: 7, reported_at: 20, position: null, values: { hp: 0, shield: "Native arrows" } };
  let rows: unknown = [current];
  context.mock.method(globalThis, "fetch", async (path: string, options: RequestInit) => {
    assert.equal(path, "/api/telemetry?focus=7");
    assert.equal(options.credentials, "same-origin");
    assert.equal(options.cache, "no-store");
    assert.equal(new Headers(options.headers).get("X-Sroster-Cache-Scope"), "viewer");
    return Response.json(rows);
  });
  const options = telemetryFallbackOptions("viewer", 7);
  const observer = new QueryObserver(client, options);
  const unsubscribe = observer.subscribe(() => {});
  context.after(unsubscribe);
  assert.deepEqual((await observer.refetch()).data, new Map([[7, current]]));
  assert.equal(client.getQueryData(telemetryFallbackOptions("other session", 7).queryKey), undefined);
  assert.equal(client.getQueryData(telemetryFallbackOptions("viewer", 8).queryKey), undefined);
  rows = [];
  assert.equal((await observer.refetch()).data?.size, 0);
  rows = [null];
  assert.equal((await observer.refetch()).isError, true);
});

test("detaching the telemetry fallback cancels its pending request and discards a late response", async (context) => {
  const client = new QueryClient();
  context.after(() => client.clear());
  let requested: AbortSignal | undefined;
  let respond: ((value: Response) => void) | undefined;
  const fetch = context.mock.method(globalThis, "fetch", (_path: string, options: RequestInit) => {
    requested = options.signal ?? undefined;
    return new Promise<Response>((resolve) => { respond = resolve; });
  });
  const options = telemetryFallbackOptions("viewer");
  const observer = new QueryObserver(client, options);
  const unsubscribe = observer.subscribe(() => {});
  context.after(unsubscribe);
  assert.equal(fetch.mock.callCount(), 1);
  assert.equal(requested?.aborted, false);
  observer.setOptions(telemetryFallbackOptions(null));
  assert.equal(requested?.aborted, true);
  respond?.(Response.json([{ id: 7, position: null, values: { hp: 10 } }]));
  await Promise.resolve();
  assert.equal(fetch.mock.callCount(), 1);
  assert.equal(observer.getCurrentResult().data, undefined);
  assert.equal(client.getQueryData(options.queryKey), undefined);
});

test("party member telemetry updates independently of map position and preserves an observed empty list", () => {
  const scout = { name: "Scout", level: 80, guild: null, hp: 7, mp: 4, leader: null, nearby: true, position: null };
  const frame: LiveFrame = {
    id: 1, position: null, values: {}, party: [{ name: "Scout", region: 25000, x: 15, y: 4 }],
    party_members: [scout],
  };
  const initial = new Map([[1, frame]]);
  const update: LiveFrame = { ...structuredClone(frame), party_members: [{ ...scout, hp: 0 }] };
  const next = shareLiveFrames(initial, new Map([[1, update]]));
  assert.equal(next.get(1)?.party_members?.[0].hp, 0);
  assert.equal(next.get(1)?.party, frame.party);
  const cleared = shareLiveFrames(next, new Map([[1, { ...update, party_members: [] }]]));
  assert.deepEqual(cleared.get(1)?.party_members, []);
  delete update.party_members;
  assert.equal(shareLiveFrames(cleared, new Map([[1, update]])).get(1)?.party_members, undefined);
});

test("terrain stays visible for the same qualified floor and changes on a different floor or server", () => {
  const cave = { server: "Legion", region: 32769, outdoor: false, z: 0, reusable_heights: [-10.17, 10] } as const;
  assert.equal(terrainMatches(cave, { ...cave, z: -10 }), true);
  for (const destination of [
    { ...cave, z: 10 }, { ...cave, z: null }, { ...cave, z: -10.18 }, { ...cave, region: 32770 },
    { ...cave, server: "Other" }, { ...cave, outdoor: true },
  ]) assert.ok(!terrainMatches(cave, destination));
  assert.ok(!terrainMatches({ ...cave, reusable_heights: undefined }, { ...cave, z: -10 }));
  const outdoors = { server: "Legion", region: 25000, outdoor: true, z: null };
  assert.equal(terrainMatches(outdoors, { ...outdoors, region: 25001 }), true);
});

test("a cached floor query is compatible only with a known height inside its interval", () => {
  const range = [0, 8] as const;
  assert.equal(heightInRange(0, range), true);
  assert.equal(heightInRange(7.99, range), true);
  assert.equal(heightInRange(8, range), false);
  assert.equal(heightInRange(null, range), false);
  assert.equal(heightInRange(4, null), false);
});

test("flower placement selects the outdoor section at the chosen coordinate and keeps a cave region", () => {
  const outdoor = { region: 25000, x: 6527.99, y: 1086.5 };
  assert.deepEqual(flowerSpotAt(outdoor, 6528, 1086.5), { region: 25001, x: 6528, y: 1086.5 });
  assert.deepEqual(flowerSpotAt(outdoor, 6400, 1152), { region: 25256, x: 6400, y: 1152 });
  const cave = { ...outdoor, region: 32769 };
  assert.deepEqual(flowerSpotAt(cave, 6528, 1086.5), { region: 32769, x: 6528, y: 1086.5 });
  assert.equal(flowerSpotAt(outdoor, 1_000_001, 1086.5), undefined);
  assert.equal(flowerSpotAt(outdoor, 100_000, 1086.5), undefined);
});

test("current character coordinates use a matching live observation and retain legacy planar positions", () => {
  const report = { id: 42, name: "Blade", server: "Legion", level: 114, online: true, received_at: 10,
    reported_at: 10, region: 25000, x: 6527, y: 1086 };
  const frame: LiveFrame = { id: 42, reported_at: 10, position: {
    region: 25001, x: 6528, y: 1086, z: 0, motion: "session:0",
  }, values: {} };
  assert.deepEqual(currentCharacterPosition(report, frame), { region: 25001, x: 6528, y: 1086, z: 0 });
  assert.deepEqual(currentCharacterPosition({ ...report, reported_at: 11 }, frame),
    { region: 25000, x: 6527, y: 1086, z: undefined });
  assert.equal(currentCharacterPosition({ ...report, online: false }, frame), undefined);
});

test("live measurements update zero HP and EXP without changing report freshness or reusing the old level's pace", () => {
  const reporter = { id: 1, server: "Legion", name: "Blade", level: 114, online: true, received_at: 10,
    hp: 50, xp_percent: 99, xp_rate: 50, level_eta_seconds: 20 };
  const readings = { id: 1, position: null, values: { hp: 0, xp_percent: 1, level: 115 } };
  const updated = withLiveMeasurements(reporter, readings);
  assert.equal(updated.hp, 0);
  assert.equal(updated.xp_percent, 1);
  assert.equal(updated.level, 115);
  assert.equal(updated.received_at, 10);
  assert.equal(updated.xp_rate, undefined);
  assert.equal(updated.level_eta_seconds, undefined);
  assert.strictEqual(withLiveMeasurements(reporter, { ...readings, id: 2 }), reporter);
  assert.equal(withLiveMeasurements({ ...reporter, online: false }, readings).hp, 50);
});

test("current native Statistics absences clear a previous reading while older frames retain report fallback", () => {
  const reporter = { id: 1, server: "Legion", name: "Blade", level: 114, online: true, received_at: 10,
    gold_per_loop: 100, exp_ratio: 1, native_sp: { per_minute: 5, per_hour: 300, gained: 10 } };
  const legacy: LiveFrame = { id: 1, position: null, values: { hp: 0 } };
  assert.deepEqual(withLiveMeasurements(reporter, legacy).native_sp, reporter.native_sp);
  const cleared: LiveFrame = { ...legacy, values: { hp: 0, gold_per_loop: null, exp_ratio: null, native_sp: null } };
  const unavailable = withLiveMeasurements(reporter, cleared);
  assert.equal(unavailable.native_sp, null);
  assert.equal(unavailable.gold_per_loop, null);
  assert.equal(unavailable.exp_ratio, null);
  assert.equal(unavailable.hp, 0);
  const measuredZero = withLiveMeasurements(reporter, { ...cleared,
    values: { gold_per_loop: 0, exp_ratio: 0, native_sp: { per_hour: 0 } } });
  assert.deepEqual(measuredZero.native_sp, { per_hour: 0 });
  assert.equal(measuredZero.gold_per_loop, 0);
  assert.equal(measuredZero.exp_ratio, 0);
  assert.strictEqual(withLiveMeasurements(reporter, undefined), reporter);
});

test("position survives a one-snapshot refresh in either delivery order", () => {
  const earlier: Character = { id: 7, name: "Blade", server: "Legion", level: 110, online: true,
    received_at: 10, reported_at: 10, region: 25000, x: 6527, y: 1086, hp: 70 };
  const next = { ...earlier, reported_at: 11, previous_snapshot_at: 10, hp: 80 };
  const position = { region: 25000, x: 6528, y: 1088, z: 0, motion: "same-login" };
  const before: LiveFrame = { id: 7, reported_at: 10, position, values: { hp: 15 } };
  const bridged: LiveFrame = { ...before, reported_at: 11, position_snapshot_at: 10, values: {} };
  assert.equal(matchingLiveMapFrame(next, before)?.position, position);
  assert.equal(matchingLiveMapFrame(earlier, bridged)?.position, position);
  assert.equal(withLiveMeasurements(next, before).hp, 80);
  assert.equal(matchingLiveMapFrame({ ...next, previous_snapshot_at: undefined }, before), undefined);
  assert.equal(matchingLiveMapFrame({ ...next, online: false }, before), undefined);
  assert.equal(matchingLiveMapFrame({ ...next, region: 25001 }, before), undefined);
});

test("a same-region teleport snaps to the new position in either delivery order", () => {
  const report = { id: 7, name: "Blade", server: "Legion", level: 110, online: true,
    received_at: 10, reported_at: 10, region: 25000, x: 6527, y: 1086, z: 0, position_motion: "before" };
  const oldPosition = { region: report.region, x: 6528, y: 1088, z: 0, motion: "before" };
  const oldFrame: LiveFrame = { id: 7, reported_at: 10, position: oldPosition, values: {} };
  const stillWalking = { ...report, reported_at: 11, previous_snapshot_at: 10 };
  assert.equal(mapPositionForReport(stillWalking, oldFrame), oldPosition);

  const next = { ...stillWalking, x: 6532, position_motion: "after" };
  const staleBridge = { ...oldFrame, reported_at: 11, position_snapshot_at: 10 };
  assert.equal(matchingLiveMapFrame(next, oldFrame), undefined);
  assert.equal(matchingLiveMapFrame(next, staleBridge), undefined);
  const fallback = mapPositionForReport(next, oldFrame);
  assert.deepEqual(fallback, { region: 25000, x: 6532, y: 1086, z: 0, motion: "after" });
  assert.equal(interpolatePosition(oldPosition, fallback, 0.5), fallback);

  const newPosition = { ...fallback, x: 6533, z: 0 };
  const firstUpdate = { ...oldFrame, position: newPosition };
  assert.equal(mapPositionForReport(report, firstUpdate), newPosition);
  assert.equal(interpolatePosition(oldPosition, mapPositionForReport(report, firstUpdate), 0.5), newPosition);
  assert.equal(mapPositionForReport(next, firstUpdate), newPosition);
  assert.equal(mapPositionForReport(next, { ...staleBridge, position: newPosition }), newPosition);
  assert.equal(mapPositionForReport(next, { ...firstUpdate, reported_at: 11 }), newPosition);
});

test("a cached map observation follows its own reporter across a teleport", () => {
  const blade = { id: 7, server: "Legion", online: true, reported_at: 10,
    region: 25000, x: 6527, y: 1086, z: 0, position_motion: "blade-before" };
  const scout = { ...blade, id: 8, position_motion: "scout" };
  const old = { id: 7, position_motion: "blade-before" };
  const currentScout = { id: 8, position_motion: "scout" };
  const reporters = [old, currentScout];
  const live: LiveFrame = { id: 7, reported_at: 10, values: {},
    position: { region: 25000, x: 6530, y: 1086, z: 0, motion: "blade-after" } };
  const full = { ...blade, reported_at: 11, previous_snapshot_at: 10, position_motion: "blade-after" };
  const visible = (bladeMotion: string) => reporters.filter((row) =>
    matchingMapMotion(row.position_motion, row.id === blade.id ? bladeMotion : mapPositionForReport(scout).motion));
  assert.deepEqual(visible(mapPositionForReport(blade).motion), reporters);
  assert.deepEqual(visible(mapPositionForReport(blade, live).motion), [currentScout]);
  assert.deepEqual(visible(mapPositionForReport(full).motion), [currentScout]);
  assert.equal(matchingMapMotion("blade-after", mapPositionForReport(full, live).motion), true);
  assert.equal(matchingMapMotion(undefined, "blade-after"), true);
});

test("only a matching live buff reading overrides the last accepted report", () => {
  const reporter = { id: 1, server: "Legion", name: "Blade", level: 114, online: true,
    received_at: 21, reported_at: 20, buffs: ["Guard"], sp: 100 };
  const sample: LiveFrame = { id: 1, reported_at: 20, position: null, values: { sp: 0 } };
  assert.deepEqual(withLiveMeasurements(reporter, sample).buffs, ["Guard"]);
  assert.equal(withLiveMeasurements(reporter, { ...sample, values: { buffs: null } }).buffs, null);
  const cleared = withLiveMeasurements(reporter, { ...sample, values: { ...sample.values, buffs: [] } });
  assert.deepEqual(cleared.buffs, []);
  assert.equal(cleared.sp, 0);
  assert.deepEqual(withLiveMeasurements(reporter, { ...sample, reported_at: 19, values: { buffs: [] } }).buffs, ["Guard"]);
});

test("live hands replace the report only with a current equipment reading", () => {
  const reporter = { id: 1, server: "Legion", name: "Blade", level: 114, online: true,
    received_at: 21, reported_at: 20, weapon: "Earlier blade", shield: "Earlier shield" };
  const sample: LiveFrame = { id: 1, reported_at: 20, position: null,
    values: { weapon: null, shield: "Native arrows" } };
  const current = withLiveMeasurements(reporter, sample);
  assert.equal(current.weapon, null);
  assert.equal(current.shield, "Native arrows");
  assert.equal(withLiveMeasurements(reporter, { ...sample, values: { hp: 0 } }).weapon, "Earlier blade");
  assert.strictEqual(withLiveMeasurements(reporter, { ...sample, reported_at: 19 }), reporter);
  assert.strictEqual(withLiveMeasurements(reporter, undefined), reporter);
});

test("live Trace choices never fall back to names from a replaced or expired observation", () => {
  const reporter = { id: 1, server: "Legion", name: "Blade", level: 114, online: true,
    received_at: 21, reported_at: 20, trace_targets_live: true,
    trace_targets: ["Full report target"], trace_targets_source: "party" as const };
  const sample: LiveFrame = { id: 1, reported_at: 20, position: null,
    values: { trace_targets: ["Current native target"], trace_targets_source: "spawns" } };
  assert.deepEqual(withLiveMeasurements(reporter, sample).trace_targets, ["Current native target"]);
  assert.equal(withLiveMeasurements(reporter, sample).trace_targets_source, "spawns");
  const empty: LiveFrame = { ...sample, values: { ...sample.values, trace_targets: [] } };
  assert.deepEqual(withLiveMeasurements(reporter, empty).trace_targets, []);
  for (const frame of [undefined, { ...sample, reported_at: 19 }, { ...sample, id: 2 },
    { ...sample, values: { trace_targets: null } }]) {
    const unavailable = withLiveMeasurements(reporter, frame);
    assert.equal(unavailable.trace_targets, undefined);
    assert.equal(unavailable.trace_targets_source, undefined);
  }
  const legacy = withLiveMeasurements({ ...reporter, trace_targets_live: undefined }, sample);
  assert.deepEqual(legacy.trace_targets, ["Full report target"]);
  assert.equal(legacy.trace_targets_source, "party");
});

test("job suit controls use one current observation for the worn state, label and action", () => {
  const reporter = { id: 1, name: "Blade", server: "Legion", level: 114, online: true, received_at: 21,
    reported_at: 20, job_suit_live: true, job_suit_worn: false, job_suit_name: "Earlier suit",
    job_suit_on_revision: "a".repeat(64) };
  const sample: LiveFrame = { id: 1, reported_at: 20, position: null,
    values: { job_suit_worn: true, job_suit_name: "Worn suit", job_suit_off_revision: "b".repeat(64) } };
  const current = withLiveMeasurements(reporter, sample);
  assert.equal(current.job_suit_worn, true);
  assert.equal(current.job_suit_name, "Worn suit");
  assert.equal(current.job_suit_on_revision, undefined);
  assert.equal(current.job_suit_off_revision, "b".repeat(64));
  for (const frame of [undefined, { ...sample, reported_at: 19 }, { ...sample, id: 2 }, { ...sample, values: {} }]) {
    const unavailable = withLiveMeasurements(reporter, frame);
    assert.equal(unavailable.job_suit_worn, undefined);
    assert.equal(unavailable.job_suit_name, undefined);
    assert.equal(unavailable.job_suit_on_revision, undefined);
    assert.equal(unavailable.job_suit_off_revision, undefined);
  }
  const legacy = withLiveMeasurements({ ...reporter, job_suit_live: undefined }, sample);
  assert.equal(legacy.job_suit_name, "Earlier suit");
  assert.equal(legacy.job_suit_on_revision, "a".repeat(64));
});

test("live Reverse Return controls clear expired or unavailable scroll state and keep the accepted place catalog", () => {
  const reporter = { id: 1, name: "Blade", server: "Legion", level: 114, online: true, received_at: 21,
    reported_at: 20, reverse_controls_live: true, reverse_scrolls: 3, reverse_busy: false,
    reverse_party_targets: ["Previous party member"], reverse_places: ["Native place"] };
  const sample: LiveFrame = { id: 1, reported_at: 20, position: null,
    values: { reverse_scrolls: 2, reverse_busy: true, reverse_party_targets: ["New party member"] } };
  const current = withLiveMeasurements(reporter, sample);
  assert.equal(current.reverse_scrolls, 2);
  assert.equal(current.reverse_busy, true);
  assert.deepEqual(current.reverse_party_targets, ["New party member"]);
  assert.deepEqual(current.reverse_places, ["Native place"]);
  const empty = withLiveMeasurements(reporter, { ...sample, values: {
    reverse_scrolls: 0, reverse_busy: false, reverse_party_targets: [],
  } });
  assert.equal(empty.reverse_scrolls, 0);
  assert.equal(empty.reverse_busy, false);
  assert.deepEqual(empty.reverse_party_targets, []);
  for (const frame of [undefined, { ...sample, reported_at: 19 }, { ...sample, id: 2 }, { ...sample, values: {} }]) {
    const unavailable = withLiveMeasurements(reporter, frame);
    assert.equal(unavailable.reverse_scrolls, undefined);
    assert.equal(unavailable.reverse_busy, undefined);
    assert.equal(unavailable.reverse_party_targets, undefined);
    assert.deepEqual(unavailable.reverse_places, ["Native place"]);
  }
  const legacy = withLiveMeasurements({ ...reporter, reverse_controls_live: undefined }, sample);
  assert.equal(legacy.reverse_scrolls, 3);
  assert.equal(legacy.reverse_busy, false);
  assert.deepEqual(legacy.reverse_party_targets, ["Previous party member"]);
});

test("independent live and full report arrivals are joined only at the same accepted report time", () => {
  const earlier = { id: 1, name: "Blade", server: "Legion", online: true, level: 114, received_at: 20,
    reported_at: 15, xp_percent: 99 };
  const next = { ...earlier, reported_at: 16, level: 115, xp_percent: 0 };
  const position = { region: 25000, x: 15, y: 4, z: 0, motion: "current:0" };
  const fast: LiveFrame = { id: 1, reported_at: 16, position, party: [], values: { level: 115, xp_percent: 1 } };

  assert.strictEqual(withLiveMeasurements(earlier, fast), earlier);
  assert.strictEqual(withLiveMeasurements(next, { ...fast, reported_at: 15 }), next);
  assert.equal(withLiveMeasurements(next, fast).xp_percent, 1);
  assert.equal(matchingLiveFrame(next, fast)?.position, position);
  assert.deepEqual(matchingLiveFrame(next, fast)?.party, []);
  assert.equal(matchingLiveFrame({ ...next, online: false }, fast), undefined);
  assert.equal(matchingLiveFrame(next, { ...fast, reported_at: undefined }), undefined);
  assert.equal(matchingLiveFrame({ ...next, reported_at: undefined }, fast), undefined);
  assert.equal(matchingLiveFrame({ ...next, reported_at: undefined }, { ...fast, reported_at: undefined })?.position, position);
});

test("live level and job changes never borrow experience readings from the previous context", () => {
  const reporter = { id: 1, server: "Legion", name: "Blade", level: 114, online: true, received_at: 10,
    xp: 99, max_xp: 100, xp_percent: 99, xp_rate: 50, level_eta_seconds: 20,
    job_type: "Hunter", job_level: 4, job_xp: 60, job_max_xp: 80 };
  const merge = (values: LiveFrame["values"]) => withLiveMeasurements(reporter, { id: 1, position: null, values });

  const levelUp = merge({ level: 115, xp: 0, max_xp: null });
  assert.equal(levelUp.xp, 0);
  assert.equal(levelUp.max_xp, null);
  assert.equal(levelUp.xp_percent, undefined);
  assert.equal(levelUp.level_eta_seconds, undefined);
  assert.equal(levelUp.job_xp, 60);
  assert.equal(merge({ level: 115 }).xp, undefined);
  assert.equal(merge({ level: 115, xp: 0, max_xp: 200, xp_percent: 0 }).xp_percent, 0);
  assert.equal(merge({ level: 114, xp: 101 }).xp_percent, undefined);

  const jobChanged = merge({ job_type: "Thief", job_level: 1, job_xp: 0 });
  assert.equal(jobChanged.job_xp, 0);
  assert.equal(jobChanged.job_max_xp, undefined);
  assert.equal(jobChanged.xp_percent, 99);
  assert.equal(merge({ job_level: 5 }).job_xp, undefined);
  assert.equal(merge({ job_type: null, job_level: null }).job_max_xp, undefined);
  assert.equal(merge({ job_type: "Thief", job_level: 1, job_xp: 0, job_max_xp: 40 }).job_max_xp, 40);
  assert.equal(merge({ hp: 50 }).xp_percent, 99);
  assert.equal(merge({ hp: 50 }).job_max_xp, 80);
});

test("live map movement interpolates across adjacent outdoor sections and snaps on teleports", () => {
  const start: LivePosition = { region: 25000, x: 6527, y: 1095, z: 10, motion: "current:0" };
  const walking = { ...start, region: 25001, x: 6531, y: 1097 };
  assert.deepEqual(interpolatePosition(start, walking, 0.5), { ...walking, x: 6529, y: 1096 });
  const report = { ...walking, motion: "" };
  assert.deepEqual(interpolatePosition(start, report, 0.5), { ...report, x: 6529, y: 1096 });
  assert.deepEqual(interpolatePosition({ ...start, motion: "" }, walking, 0.5), { ...walking, x: 6529, y: 1096 });
  assert.equal(interpolatePosition(start, walking, 1), walking);
  for (const stop of [
    { ...walking, motion: "current:1" },
    { ...walking, motion: "next:0" },
    { ...walking, region: 32775 },
    { ...walking, x: start.x + 100 },
  ]) {
    assert.equal(interpolatePosition(start, stop, 0), stop);
  }
  assert.equal(interpolatePosition(undefined, walking, 0.5), walking);
});

test("the native outdoor grid includes a matching adjacent section at its boundary", () => {
  const focus = { region: 25000, x: 6527.9, y: 1095 };
  const adjacent = { region: 25001, x: 6528, y: 1095 };
  assert.equal(outdoorRegion(6428.2373, 1086.6726), 25000);
  assert.equal(outdoorRegion(13669, 983), 25038);
  assert.equal(outdoorRegion(adjacent.x, adjacent.y), adjacent.region);
  assert.equal(inMapArea(focus, adjacent), true);
  assert.equal(inMapArea(focus, { ...adjacent, x: focus.x }), false);
  assert.equal(inMapArea(focus, { ...adjacent, y: 1152 }), false);
  assert.equal(inMapArea(focus, { region: 25002, x: 6720, y: 1095 }), false);
});

test("the scope keeps exact cave regions and never wraps outdoor columns", () => {
  const cave = { region: 32769, x: -24247.2, y: -166.8 };
  assert.equal(inMapArea(cave, { ...cave, x: -24245 }), true);
  assert.equal(inMapArea(cave, { ...cave, region: 32770 }), false);
  assert.equal(outdoorRegion(NaN, 1095), null);
  const east = { region: 767, x: 23040, y: -17280 };
  const west = { region: 768, x: -25920, y: -17088 };
  assert.equal(outdoorRegion(east.x, east.y), east.region);
  assert.equal(outdoorRegion(west.x, west.y), west.region);
  assert.equal(inMapArea(east, west), false);
});

test("native walking resolves the destination section only from a verified outdoor origin", () => {
  const origin = { region: 25000, x: 6527.9, y: 1095 };
  assert.equal(walkingDestinationRegion(origin, 6528, 1095, true), 25001);
  assert.equal(walkingDestinationRegion(origin, 13669, 983, true), 25038);
  assert.equal(walkingDestinationRegion(origin, 1_000_000, 1095, true), null);
  assert.equal(walkingDestinationRegion(origin, 6528, 1095, false), 25000);
  const cave = { region: 32769, x: -24247.2, y: -166.8 };
  assert.equal(walkingDestinationRegion(cave, 6528, 1095, true), 32769);
  assert.equal(walkingDestinationRegion({ ...origin, region: 3 }, 6528, 1095, true), 3);
});

test("edited itineraries keep the current cave region for every entered point", () => {
  assert.equal(itineraryRegion(32769, -24378, 2), 32769);
  assert.equal(itineraryRegion(32770, 6528, 1095), 32770);
  assert.equal(itineraryRegion(32769, Infinity, 0), null);
  assert.equal(itineraryRegion(32769, 0, -1_000_001), null);
  assert.equal(itineraryRegion(25000, 6528, 1095), 25001);
});

test("a selected waypoint area has precedence over the current cave or outdoor position", () => {
  assert.equal(itineraryArea(32769), 32769);
  assert.equal(itineraryRegion(itineraryArea(32769, 0), 6528, 1095), 25001);
  assert.equal(itineraryRegion(itineraryArea(25000, 32770), -24184, 2), 32770);
});

test("route review groups outdoor sections and retains the exact native cave area", () => {
  assert.equal(routePointArea({ x: 6470, y: 1095 }), 0);
  assert.equal(routePointArea({ x: 6528, y: 1095, region: 25001 }), 0);
  assert.equal(routePointArea({ x: 6528, y: 1095, region: 25000 }), null);
  assert.equal(routePointArea({ x: -24378, y: 2, region: 32769 }), 32769);
  assert.equal(routePointArea({ x: -24378, y: 2, region: 32770 }), 32770);
  assert.equal(routePointArea({ x: -24378, y: 2, region: 65536 }), null);
  assert.equal(routePointArea({ x: Infinity, y: 2, region: 32769 }), null);
});

test("route terrain uses a stored leg entry and keeps its exact native height", () => {
  const outdoors = { x: 6528, y: 1095, z: 8 };
  const lower = { x: -24378, y: 2, z: 10, region: 32769 };
  const upper = { ...lower, z: 40 };
  const other = { ...lower, z: 55, region: 32770 };
  const legs = [[outdoors], [], [lower, upper], [upper], [other]];
  assert.deepEqual(routeTerrainAnchor(legs, 32770), { leg: 4, position: other });
  assert.deepEqual(routeTerrainAnchor(legs, 32769), { leg: 2, position: lower });
  assert.deepEqual(routeTerrainAnchor(legs, 32769, 3), { leg: 3, position: upper });
  assert.equal(routeTerrainAnchor(legs, 32769, 4), null);
  assert.equal(routeTerrainAnchor(legs, 32769, 1), null);
  assert.deepEqual(routeTerrainAnchor(legs, 0), { leg: 0, position: { ...outdoors, region: 25001 } });
  assert.equal(routeTerrainAnchor(legs, 32771), null);
});

test("live cave route lines do not connect separate visible stretches across an overlapping floor", () => {
  const floor = { bounds: [-5, 10] as [number, number], overlaps: [[4, 6]] as [number, number][],
    reusable_heights: [-5, 4] as [number, number] };
  const waypoint = (x: number, z: number) => ({ region: 32769, x, y: 2, z });
  const below = waypoint(1, 2);
  const overlap = waypoint(2, 5);
  const above = waypoint(3, 20);
  const resumed = waypoint(4, 0);
  const finish = waypoint(5, 1);
  const leg = [below, overlap, above, resumed, finish];
  assert.deepEqual(routeLegOnFloor(leg, floor), [[below], [resumed, finish]]);
  assert.deepEqual(routeLegOnFloor(leg, undefined), [leg]);
});

test("a walk-on arrival selects the exact first waypoint and native height of its receiving leg", () => {
  const lower = { line: 5, region: 32769, x: 100, y: 10, z: 0 };
  const upper = { ...lower, line: 11, z: 20.05 };
  const later = { ...upper, line: 23 };
  const legs = [[lower], [upper, { ...upper, line: 12, x: 101 }], [later]];
  const receivedLeg = routeArrivalLeg(legs, { ...upper });
  assert.equal(receivedLeg, 1);
  assert.deepEqual(routeTerrainAnchor(legs, upper.region, receivedLeg!), { leg: 1, position: upper });
  assert.equal(routeArrivalLeg(legs, later), 2);
  assert.equal(routeArrivalLeg(legs, { ...upper, line: 6 }), null);
  assert.equal(routeArrivalLeg(legs, { ...upper, z: 0 }), null);
  assert.equal(routeArrivalLeg(legs, { ...upper, region: 32770 }), null);
  assert.equal(routeArrivalLeg(legs, legs[1][1]), null);
});

test("mouse pan moves the map center opposite the drag in world coordinates", () => {
  const next = panOffset({ x: 10, y: -20 }, 100, 50, 2);
  assert.deepEqual(next, { x: -40, y: 5 });
});

test("mouse wheel zoom keeps the world point under the cursor stationary and respects bounds", () => {
  const baseFactor = 2;
  const center = { x: 400, y: 200 };
  const cursor = { x: 560, y: 120 };
  const before = { scale: 1, offset: { x: 12, y: -8 } };
  const worldBefore = {
    x: before.offset.x + (cursor.x - center.x) / (baseFactor * before.scale),
    y: before.offset.y + (center.y - cursor.y) / (baseFactor * before.scale),
  };
  const after = wheelZoom(before, -120, cursor, center, baseFactor, { min: 0.125, max: 16 });
  assert.ok(after.scale > before.scale);
  const worldAfter = {
    x: after.offset.x + (cursor.x - center.x) / (baseFactor * after.scale),
    y: after.offset.y + (center.y - cursor.y) / (baseFactor * after.scale),
  };
  assert.ok(Math.abs(worldAfter.x - worldBefore.x) < 1e-9);
  assert.ok(Math.abs(worldAfter.y - worldBefore.y) < 1e-9);
  const clamped = wheelZoom({ scale: 16, offset: { x: 0, y: 0 } }, -200, cursor, center, baseFactor, { min: 0.125, max: 16 });
  assert.equal(clamped.scale, 16);
  assert.equal(wheelDeltaY(120, 0), 120);
  assert.equal(wheelDeltaY(3, 1), 96);
  assert.equal(wheelDeltaY(-1, 2), -240);
});

test("a focused character read omits map actors and cannot reuse the map query cache", async (context) => {
  const client = new QueryClient();
  context.after(() => client.clear());
  context.mock.method(globalThis, "fetch", async (path: string) => {
    assert.equal(path, "/api/telemetry?focus=7&actors=false");
    return Response.json([]);
  });
  const summary = telemetryFallbackOptions("viewer", 7, false);
  await client.fetchQuery(summary);
  assert.equal(client.getQueryData(telemetryFallbackOptions("viewer", 7).queryKey), undefined);
});
