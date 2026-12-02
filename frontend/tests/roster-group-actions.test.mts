import assert from "node:assert/strict";
import test from "node:test";
import type { Character } from "../src/lib/api.ts";
import { groupActionEnabled, groupReviewScope } from "../src/lib/roster-group-actions.ts";

const blade: Character = {
  id: 1, name: "Blade", server: "Legion", level: 110, received_at: 20, online: true, access: "owner",
  bot_controls: true, return_controls: true, disconnect_controls: true,
};
const friend: Character = { ...blade, id: 2, server: "Second server", access: "read", permissions: ["run_bot"] };

test("group commands require every saved member, current permission, and an available control", () => {
  const group = [blade, friend];
  assert.equal(groupActionEnabled("return_to_town", group, 2, true), true);
  assert.equal(groupActionEnabled("set_profile", group, 2, true), true);
  assert.equal(groupActionEnabled("set_training_area", group, 2, true), false);
  assert.equal(groupActionEnabled("set_training_area", [blade, { ...friend, permissions: ["training_area"] }], 2, true), true);
  assert.equal(groupActionEnabled("return_to_town", [blade, { ...friend, return_controls: false }], 2, true), false);
  assert.equal(groupActionEnabled("disconnect", [blade, { ...friend, online: false }], 2, true), false);
  assert.equal(groupActionEnabled("disconnect", [blade], 2, true), false);
  assert.equal(groupActionEnabled("set_profile", group, 2, false), false);
});

test("private marks, group shares, and selection follow their own access rules", () => {
  const readers = [blade, { ...friend, online: false, permissions: [] }];
  assert.equal(groupActionEnabled("mark", readers, 2, true), true);
  assert.equal(groupActionEnabled("share", readers, 2, true), false);
  assert.equal(groupActionEnabled("share", [blade], 1, true), true);
  assert.equal(groupActionEnabled("mark", [blade], 2, true), false);
  assert.equal(groupActionEnabled("mark", [], 0, true), false);
  assert.equal(groupActionEnabled("pick", [blade], 2, false), true);
  assert.equal(groupActionEnabled("pick", [], 2, true), false);
});

test("group reviews close on membership or grant changes and survive reorder and telemetry updates", () => {
  const operator: Character = { ...friend, permissions: ["run_bot", "training_area"] };
  const scope = groupReviewScope([blade, operator], 2);
  assert.equal(groupReviewScope([{ ...operator, permissions: ["training_area", "run_bot"] }, { ...blade, received_at: 21 }], 2), scope);
  assert.notEqual(groupReviewScope([blade, friend], 2), scope);
  assert.notEqual(groupReviewScope([blade], 2), scope);
  assert.notEqual(groupReviewScope([blade, { ...operator, id: 3 }], 2), scope);
});
