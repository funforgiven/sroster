import { test } from "node:test";
import assert from "node:assert/strict";

import { trainingConditionChange } from "../src/lib/training-condition-edit.ts";

const type = { kind: "level", min: 1, max: 255, default: 1 } as const;
const target = { area: "İpek Yolu", level: String(type.default) };
const areas = [{ name: target.area }, { name: "Gorge" }];

test("training changes use the published bounds and exact saved area names", () => {
  const add = { operation: "add" } as const;
  assert.deepEqual(trainingConditionChange(add, target, [], areas, type),
    { operation: "add", area: target.area, level: 1 });
  assert.equal(trainingConditionChange(add, { ...target, area: "İpek yolu" }, [], areas, type), null);
  assert.equal(trainingConditionChange(add, { ...target, level: "256" }, [], areas, type), null);
  assert.equal(trainingConditionChange(add, { ...target, level: "1e2" }, [], areas, type), null);
  assert.equal(trainingConditionChange(add, target, [], areas, { ...type, min: 20 }), null);
});

test("training reviews keep their exact row and preserve opaque entries", () => {
  const level = { kind: "level", area: target.area, level: 80 } as const;
  const opaque = { kind: "unsupported" } as const;
  const replace = { operation: "replace", index: 0, previous: level } as const;
  assert.deepEqual(trainingConditionChange(replace, target, [level, opaque], areas, type),
    { operation: "replace", index: 0, area: target.area, level: 1 });
  assert.equal(trainingConditionChange(replace, target, [opaque, level], areas, type), null);
  assert.equal(trainingConditionChange(replace, { ...target, level: "80" }, [level], areas, type), null);
  const remove = { operation: "remove", index: 0, previous: level } as const;
  assert.deepEqual(trainingConditionChange(remove, target, [level, opaque], areas, type), { operation: "remove", index: 0 });
  assert.equal(trainingConditionChange(remove, target, [opaque, level], areas, type), null);
  assert.equal(trainingConditionChange({ operation: "clear" }, target, [level, opaque], areas, type), null);
  assert.deepEqual(trainingConditionChange({ operation: "clear" }, target, [level], areas, type), { operation: "clear" });
  assert.equal(trainingConditionChange({ operation: "add" }, target, Array.from({ length: 128 }, () => opaque), areas, type), null);
});
