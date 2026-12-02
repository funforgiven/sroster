import assert from "node:assert/strict";
import { test } from "node:test";
import {
  isCurrentOverlaySource,
  reviewOverlayDraft,
  type OverlayDraft,
  type OverlaySettings,
} from "../src/lib/overlay-settings.ts";

const settings: OverlaySettings = {
  characters: [1, 2, 3],
  corner: "top_left",
  hide_names: false,
  split: false,
  panels: true,
  level_xp: true,
  hp_mp: true,
  job: false,
  drops: true,
  drop_filter: "all",
  session_totals: false,
  theme: "dark",
  scale: 100,
  drop_seconds: 8,
  keep_drops: false,
};

test("reviewing an OBS draft preserves edits and the latest untouched settings", () => {
  const draft: OverlayDraft = {
    revision: 2,
    base: settings,
    settings: { ...settings, characters: [3, 2, 1], hide_names: true },
  };
  const current = {
    revision: 4,
    settings: { ...settings, characters: [1, 3], scale: 125 },
    characters: [{ id: 1 }, { id: 3 }, { id: 4 }],
  };
  const reviewed = reviewOverlayDraft(draft, current);
  assert.equal(reviewed.revision, 4);
  assert.equal(reviewed.base, current.settings);
  assert.deepEqual(reviewed.settings, { ...current.settings, characters: [3, 1], hide_names: true });
  assert.deepEqual(draft.settings.characters, [3, 2, 1]);

  const untouchedCharacters = { ...draft, settings: { ...draft.settings, characters: [1, 2, 3] } };
  assert.deepEqual(reviewOverlayDraft(untouchedCharacters, current).settings.characters, [1, 3]);
});

test("OBS addresses survive settings edits but cannot reappear after rotation or revocation", () => {
  const source = { revision: 4, source_version: "source-a" };
  assert.equal(isCurrentOverlaySource(source, { active: true, revision: 3, source_version: "source-a" }), false);
  assert.equal(isCurrentOverlaySource(source, { active: true, revision: 4, source_version: "source-a" }), true);
  assert.equal(isCurrentOverlaySource(source, { active: true, revision: 5, source_version: "source-a" }), true);
  assert.equal(isCurrentOverlaySource(source, { active: true, revision: 6, source_version: "source-b" }), false);
  assert.equal(isCurrentOverlaySource(source, { active: false, revision: 7, source_version: null }), false);
  assert.equal(isCurrentOverlaySource({ revision: 4 }, { active: true, revision: 4 }), true);
  assert.equal(isCurrentOverlaySource({ revision: 4 }, { active: true, revision: 5 }), false);
});
