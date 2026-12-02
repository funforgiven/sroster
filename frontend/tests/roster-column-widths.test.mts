import assert from "node:assert/strict";
import { test } from "node:test";
import { latestPreferenceRevision } from "../src/lib/preference-revision.ts";
import {
  clampColumnWidth,
  compactRosterWidth,
  defaultColumnWidth,
  distributeRosterColumns,
  fitRosterColumns,
  keyboardColumnWidth,
  withColumnWidth,
} from "../src/lib/roster-column-widths.ts";

const limits = { min: 64, max: 640 };

test("pointer and keyboard adjustments obey the same width limits", () => {
  assert.equal(clampColumnWidth(63, limits), 64);
  assert.equal(clampColumnWidth(200.6, limits), 201);
  assert.equal(clampColumnWidth(641, limits), 640);
  assert.equal(keyboardColumnWidth("ArrowLeft", 65, limits), 64);
  assert.equal(keyboardColumnWidth("ArrowRight", 636, limits), 640);
  assert.equal(keyboardColumnWidth("Home", 200, limits), 64);
  assert.equal(keyboardColumnWidth("End", 200, limits), 640);
  assert.equal(keyboardColumnWidth("Enter", 200, limits), null);
  assert.equal(keyboardColumnWidth("Tab", 200, limits), undefined);
});

test("resetting a single track preserves hidden or unrelated overrides", () => {
  const saved = { status: 92, gold: 284, camp: 160 };
  assert.deepEqual(withColumnWidth(saved, "status", null),
    { gold: 284, camp: 160 });
  assert.deepEqual(withColumnWidth(saved, "gold", defaultColumnWidth("gold")), { status: 92, camp: 160 });
  assert.deepEqual(withColumnWidth(saved, "camp", 200), { status: 92, gold: 284, camp: 200 });
  assert.deepEqual(saved, { status: 92, gold: 284, camp: 160 });
});

const required = ["character", "status"];
const tracks = ["character", "server", "status", "level", "hp", "xp_rate", "camp", "gold"].map((column) => ({
  column, width: defaultColumnWidth(column),
}));

test("a narrow roster reserves required columns and fits optional columns in saved order", () => {
  const columns = (width: number, controls = 44) =>
    fitRosterColumns(tracks, required, width, controls).map(({ column }) => column);
  assert.deepEqual(columns(350), ["character", "status"]);
  assert.deepEqual(columns(408), ["character", "status", "level"]);
  assert.deepEqual(columns(530), ["character", "server", "status", "level"]);
  assert.deepEqual(columns(600, 132), ["character", "server", "status", "level"]);
  assert.equal(compactRosterWidth(760), true);
  assert.deepEqual(columns(760), ["character", "server", "status", "level", "hp", "xp_rate"]);
  assert.equal(compactRosterWidth(761), false);
  assert.strictEqual(fitRosterColumns(tracks, required, 761, 44), tracks);
  assert.strictEqual(fitRosterColumns(tracks, required, null, 44), tracks);
});

test("compact arrangements shrink required tracks when saved widths exceed the available space", () => {
  const saved = [{ column: "status", width: 640 }, { column: "gold", width: 128 }, { column: "character", width: 500 }];
  const compact = fitRosterColumns(saved, required, 310, 132);
  assert.deepEqual(compact.map(({ column }) => column), ["status", "character"]);
  assert.ok(compact.every(({ width }) => width >= 64));
  assert.ok(compact.reduce((width, track) => width + track.width, 132) <= 310);
  assert.deepEqual(saved.map(({ width }) => width), [640, 128, 500]);
  assert.strictEqual(fitRosterColumns(saved, required, 900, 132), saved);
});

test("a late preference response cannot roll back column widths or visibility", () => {
  const old = { revision: 1, visible: ["character", "status", "gold"], widths: { gold: 180 } };
  const current = { revision: 2, visible: ["character", "status"], widths: { gold: 240 } };
  assert.equal(latestPreferenceRevision(current, old), current);
  assert.equal(latestPreferenceRevision(old, current), current);
  assert.equal(latestPreferenceRevision(undefined, current), current);

  const catalogUpdate = { ...current, available: ["character", "status", "gold", "inventory"] };
  assert.equal(latestPreferenceRevision(current, catalogUpdate), catalogUpdate);
});

test("wide rosters distribute surplus container space across visible columns without leaving a right-hand void", () => {
  const expanded = distributeRosterColumns(tracks, 1380, 44);
  const sum = expanded.reduce((total, track) => total + track.width, 44);
  assert.equal(sum, 1380);
  const charTrack = expanded.find((t) => t.column === "character")!;
  const levelTrack = expanded.find((t) => t.column === "level")!;
  assert.ok(charTrack.width > defaultColumnWidth("character"));
  assert.ok(charTrack.width - defaultColumnWidth("character") > levelTrack.width - defaultColumnWidth("level"));
  assert.strictEqual(distributeRosterColumns(tracks, 760, 44), tracks);
  assert.strictEqual(distributeRosterColumns(tracks, 820, 44), tracks);
});
