import assert from "node:assert/strict";
import { test } from "node:test";
import { activeLayout, deleteLayout, setOverride, type Settings } from "../src/lib/overview-layouts.ts";

const settings: Settings = {
  revision: 3,
  defaults: { computer: "raid", phone: "compact" },
  layouts: ["raid", "compact"].map((id) => ({ id, name: id, devices: { computer: [], phone: [] } })),
  overrides: [],
};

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
