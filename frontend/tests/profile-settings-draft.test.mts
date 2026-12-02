import assert from "node:assert/strict";
import { test } from "node:test";
import { copyFor, localeNames, type Locale } from "../src/lib/locale.ts";
import { profileEditorCopy } from "../src/lib/profile-editor-copy.ts";
import {
  changeProfileSettingsDraft, discardProfileSettingsDraft, emptyProfileSettingsDraft, partyBuffDraftChanges,
  partyBuffDraftView, profileReviewState,
} from "../src/lib/profile-settings-draft.ts";

test("native updates expire approval while preserving the raw editing state", () => {
  const before = { ...emptyProfileSettingsDraft(), selectedSkillList: "skill-list" };
  const changed = changeProfileSettingsDraft(before, { "hp-percent": "55.25" });
  const reviewed = { ...changed, reviewRevision: "first" };
  assert.equal(profileReviewState(reviewed, "first"), "current");
  assert.equal(profileReviewState(reviewed, "second"), "changed");
  assert.equal(reviewed.selectedSkillList, "skill-list");
  assert.equal(reviewed.values["hp-percent"], "55.25");
  assert.equal(profileReviewState({ ...reviewed, reviewRevision: "second" }, "second"), "current");
});

test("a party buff draft changes only explicitly edited native assignments", () => {
  const saved = { First: ["Original"], Second: ["NewRecipient"], Third: [] };
  const touched = { First: [], Third: [], Removed: ["PreviousRecipient"] };
  assert.deepEqual(partyBuffDraftView(saved, touched), { First: [], Second: ["NewRecipient"], Third: [] });
  assert.deepEqual(partyBuffDraftChanges(saved, touched), { First: [] });
  assert.deepEqual(touched.Removed, ["PreviousRecipient"]);
});

test("editing, undoing or discarding a draft expires the review", () => {
  const before = { values: { first: "55", second: false }, reviewRevision: "first", selectedSkillList: "skill-list" };
  const edited = changeProfileSettingsDraft(before, { first: "56", second: undefined });
  assert.deepEqual(edited.values, { first: "56" });
  assert.equal(profileReviewState(edited, "first"), "unreviewed");
  const discarded = discardProfileSettingsDraft(before);
  assert.deepEqual(discarded.values, {});
  assert.equal(discarded.selectedSkillList, "skill-list");
  assert.equal(profileReviewState(discarded, "first"), "unreviewed");
});

test("saved settings and draft status messages are distinct in all five locales", () => {
  const locales = Object.keys(localeNames) as Locale[];
  assert.equal(locales.length, 5);
  for (const key of ["draftSettingUnavailable", "savedSettingsChanged", "waitingForSavedSettings"] as const) {
    const messages = locales.map((locale) => copyFor(profileEditorCopy, locale)(key));
    assert.ok(messages.every((value) => value.trim() !== "" && value.includes("phBot")));
    assert.equal(new Set(messages).size, 5);
  }
});
