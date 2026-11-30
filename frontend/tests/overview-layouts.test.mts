import assert from "node:assert/strict";
import { test } from "node:test";
import { activeLayout, deleteLayout, fallbackBoard, setOverride, type Settings } from "../src/lib/overview-layouts.ts";

const settings: Settings = {
  revision: 3,
  defaults: { computer: "raid", phone: "compact" },
  layouts: ["raid", "compact"].map((id) => ({ id, name: id, devices: { computer: [], phone: [] } })),
  overrides: [],
};

test("the offline layout fallback has the same ordered Now and Pace tiles for both devices", () => {
  for (const device of ["computer", "phone"] as const) {
    const board = fallbackBoard(device);
    const now = board.find(({ kind }) => kind === "now")!.tiles!;
    assert.deepEqual(now.filter(({ visible }) => visible).map(({ kind }) => kind), [
      "hp_vitals", "mp_vitals", "xp_percent", "gold", "job",
    ]);
    const tiles = board.find(({ kind }) => kind === "pace")!.tiles!;
    assert.deepEqual(tiles.filter(({ visible }) => visible).map(({ kind }) => kind), [
      "xp_percent_per_hour", "level_eta_seconds", "gold_per_hour", "kills_per_hour",
      "botting_seconds", "session_deaths", "gold_today",
    ]);
    assert.deepEqual(tiles.filter(({ visible }) => !visible).map(({ kind }) => kind), ["xp_per_hour", "sp_per_hour"]);
  }
});

test("an explicit preset override is distinct from device inheritance", () => {
  let next = setOverride(settings, 1, "phone", null);
  assert.equal(activeLayout(next, 1, "phone"), null);
  assert.equal(activeLayout(next, 1, "computer"), "raid");
  assert.equal(activeLayout(next, 2, "phone"), "compact");
  next = setOverride(next, 1, "phone", undefined);
  assert.equal(activeLayout(next, 1, "phone"), "compact");
});

test("deleting a layout repairs its defaults and overrides without changing other choices", () => {
  let next = setOverride(settings, 1, "phone", "raid");
  next = setOverride(next, 2, "phone", null);
  next = deleteLayout(next, "raid");
  assert.deepEqual(next.layouts.map((layout) => layout.id), ["compact"]);
  assert.equal(activeLayout(next, 1, "computer"), null);
  assert.equal(activeLayout(next, 1, "phone"), "compact");
  assert.equal(activeLayout(next, 2, "phone"), null);
  assert.deepEqual(settings.overrides, []);
});
