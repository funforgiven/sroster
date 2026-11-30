import assert from "node:assert/strict";
import { test } from "node:test";
import { applyLiveVisibility } from "../src/lib/dashboard-visibility.ts";

test("hiding Live preserves advanced geometry and leaves other blocks visible", () => {
  const board = [
    { kind: "characters", visible: true, x: 0, y: 0, width: 7, height: 16 },
    { kind: "live", visible: true, x: 7, y: 0, width: 5, height: 16 },
  ];
  const hidden = applyLiveVisibility(board, true);
  assert.equal(hidden[0], board[0]);
  assert.deepEqual(hidden[1], { ...board[1], visible: false });
  assert.equal(board[1].visible, true);
  assert.equal(applyLiveVisibility(board, false), board);
});

test("showing Live respects a layout that intentionally hides the block", () => {
  const board = [{ kind: "live", visible: false, width: 2 }];
  assert.equal(applyLiveVisibility(board, false)[0].visible, false);
  assert.equal(applyLiveVisibility(board, true)[0].visible, false);
});
