import test from "node:test";
import assert from "node:assert/strict";
import { resolveReminderTarget } from "../src/lib/reminder-target.ts";

const blade = { id: 1 };
const bard = { id: 2 };

test("new required reminders default to the sole linked character", () => {
  assert.deepEqual(resolveReminderTarget(undefined, [], false), { status: "choose" });
  assert.deepEqual(resolveReminderTarget(undefined, [blade], false), { status: "ready", character: 1 });
  assert.deepEqual(resolveReminderTarget(undefined, [blade, bard], false), { status: "choose" });
});

test("unavailable required targets stay unavailable even with one remaining link", () => {
  assert.deepEqual(resolveReminderTarget(blade.id, [bard], false), { status: "unavailable" });
  assert.deepEqual(resolveReminderTarget(blade.id, [], false), { status: "unavailable" });
  assert.deepEqual(resolveReminderTarget(bard.id, [bard], false), { status: "ready", character: 2 });
});

test("timed reminders preserve a lost character choice until the user chooses again", () => {
  assert.deepEqual(resolveReminderTarget(bard.id, [blade], true), { status: "unavailable" });
  assert.deepEqual(resolveReminderTarget(bard.id, [], true), { status: "unavailable" });
  assert.deepEqual(resolveReminderTarget(null, [blade], true), { status: "ready", character: null });
  assert.deepEqual(resolveReminderTarget(null, [], true), { status: "ready", character: null });
});

test("reordering authorized characters preserves the selected identity", () => {
  for (const optional of [false, true]) {
    assert.deepEqual(resolveReminderTarget(bard.id, [blade, bard], optional), { status: "ready", character: 2 });
    assert.deepEqual(resolveReminderTarget(bard.id, [bard, blade], optional), { status: "ready", character: 2 });
  }
});
