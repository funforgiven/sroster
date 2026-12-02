import assert from "node:assert/strict";
import test from "node:test";
import { samePlacement } from "../src/lib/layout-placement.ts";

test("a released placement needs a preview of every coordinate in the same gesture", () => {
  const gesture = { revision: 3, device: "computer" };
  const released = { gesture, geometry: { x: 2, y: 6, width: 7, height: 3 } };
  assert.equal(samePlacement(released, null), false);
  assert.equal(samePlacement(released, { gesture, geometry: { ...released.geometry } }), true);
  for (const axis of ["x", "y", "width", "height"] as const) {
    const earlier = { ...released.geometry, [axis]: released.geometry[axis] - 1 };
    assert.equal(samePlacement(released, { gesture, geometry: earlier }), false, axis);
  }
});

test("repeating an exact rectangle cannot reuse another gesture's preview", () => {
  const gesture = { revision: 3, device: "computer" };
  const released = { gesture, geometry: { x: 0, y: 3, width: 8, height: 5 } };
  const oldPreview = { gesture: { ...gesture }, geometry: released.geometry };
  assert.equal(samePlacement(released, oldPreview), false);
});
