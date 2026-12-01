import assert from "node:assert/strict";
import { test } from "node:test";
import { inMapArea, itineraryArea, itineraryRegion, outdoorRegion, routePointArea, routeTerrainAnchor,
  walkingDestinationRegion } from "../src/lib/map-coordinates.ts";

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
  assert.deepEqual(routeTerrainAnchor(legs, 0), { leg: 0, position: { ...outdoors, region: 25001 } });
  assert.equal(routeTerrainAnchor(legs, 32771), null);
});
