import assert from "node:assert/strict";
import { test } from "node:test";
import { advanceSavedScheduleDraft } from "../src/lib/schedule-draft.ts";

test("saving a schedule clears only the submitted draft", () => {
  const submitted = { id: "schedule", revision: 0, time: "12:00" };
  assert.equal(advanceSavedScheduleDraft(submitted, submitted, 1), null);

  const updated = { ...submitted, time: "13:30" };
  assert.deepEqual(advanceSavedScheduleDraft(updated, submitted, 1), { ...updated, revision: 1 });
  assert.equal(updated.revision, 0);

  const anotherDraft = { ...submitted, id: "other" };
  assert.equal(advanceSavedScheduleDraft(anotherDraft, submitted, 1), anotherDraft);

  const newerRevision = { ...submitted, revision: 2 };
  assert.equal(advanceSavedScheduleDraft(newerRevision, submitted, 1), newerRevision);
});
