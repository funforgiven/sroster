import assert from "node:assert/strict";
import { test } from "node:test";
import { activeLayout, addOverviewLayout, deleteLayout, fallbackBoard, newOverviewLayout,
  setOverride, type Settings } from "../src/lib/overview-layouts.ts";
import { reorderLayoutRows } from "../src/lib/layout-reordering.ts";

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

test("dropping a Simple card in either direction gives it the destination index", () => {
  const computer = fallbackBoard("computer");
  const phone = fallbackBoard("phone");
  const start = computer.map(({ kind }) => kind);
  const now = computer[0];
  const target = computer[4];
  const movedDown = reorderLayoutRows(computer, now.kind, target.kind)!;
  assert.equal(movedDown[4], now);
  assert.equal(movedDown[3], target);
  assert.deepEqual(movedDown[4].tiles, now.tiles);
  assert.deepEqual(reorderLayoutRows(movedDown, now.kind, movedDown[0].kind), computer);
  assert.deepEqual(computer.map(({ kind }) => kind), start);
  assert.deepEqual(phone.map(({ kind }) => kind), start);
});

test("same-row and unknown-row moves have no order to save", () => {
  const board = fallbackBoard("computer");
  assert.equal(reorderLayoutRows(board, "now", "now"), null);
  assert.equal(reorderLayoutRows(board, "missing", "now"), null);
  assert.equal(reorderLayoutRows(board, "now", "missing"), null);
  assert.equal(reorderLayoutRows([], "now", "map"), null);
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

test("a new Overview opens at the requested device default without changing personal exceptions", () => {
  const before = setOverride(settings, 1, "computer", null);
  const preset = { devices: { computer: fallbackBoard("computer"), phone: fallbackBoard("phone") } };
  const layout = newOverviewLayout(before, "fresh", preset);
  const next = addOverviewLayout(before, layout, { device: "computer" });
  assert.equal(layout.name, "Layout 1");
  assert.equal(next.layouts.at(-1), layout);
  assert.equal(next.revision, 3);
  assert.deepEqual(next.defaults, { computer: "fresh", phone: "compact" });
  assert.equal(activeLayout(next, 1, "computer"), null);
  assert.equal(activeLayout(next, 2, "computer"), "fresh");
  assert.equal(activeLayout(next, 2, "phone"), "compact");
  assert.deepEqual(next.overrides, before.overrides);
  assert.equal(before.layouts.length, 2);
});

test("a character-scoped creation replaces only its selected override and library copies stay inactive", () => {
  let before = setOverride(settings, 1, "phone", null);
  before = setOverride(before, 2, "phone", "raid");
  const preset = { devices: { computer: fallbackBoard("computer"), phone: fallbackBoard("phone") } };
  const first = addOverviewLayout(before, newOverviewLayout(before, "first", preset));
  const next = newOverviewLayout(first, "one-phone", preset);
  const created = addOverviewLayout(first, next, { device: "phone", characterId: 1 });
  assert.equal(next.name, "Layout 2");
  assert.deepEqual(created.defaults, before.defaults);
  assert.equal(activeLayout(created, 1, "phone"), "one-phone");
  assert.equal(activeLayout(created, 1, "computer"), "raid");
  assert.equal(activeLayout(created, 2, "phone"), "raid");
  const copy = newOverviewLayout(created, "unselected-copy", preset, next);
  assert.equal(copy.name, "Layout 2 copy");
  const localizedCopy = newOverviewLayout(created, "tr-copy", preset, next, "tr");
  assert.equal(localizedCopy.name, "Layout 2 kopyası");
  assert.deepEqual(localizedCopy.devices, next.devices);
  assert.deepEqual(copy.devices, next.devices);
  const duplicated = addOverviewLayout(created, copy);
  assert.deepEqual(duplicated.overrides, created.overrides);
  assert.deepEqual(duplicated.defaults, created.defaults);
  assert.equal(activeLayout(deleteLayout(duplicated, "one-phone"), 1, "phone"), "compact");
});
