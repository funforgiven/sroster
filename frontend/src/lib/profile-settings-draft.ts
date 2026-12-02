export type PartyBuffAssignments = Record<string, string[]>;
export type Setting = number | boolean | string | string[] | PartyBuffAssignments;
export type Draft = Exclude<Setting, number>;

export type ProfileSettingsDraft = {
  values: Record<string, Draft>;
  reviewRevision: string | null;
  selectedSkillList?: string;
};

export function emptyProfileSettingsDraft(): ProfileSettingsDraft {
  return { values: {}, reviewRevision: null };
}

export function changeProfileSettingsDraft(draft: ProfileSettingsDraft, changes: Record<string, Draft | undefined>) {
  const values = { ...draft.values };
  for (const [key, value] of Object.entries(changes)) {
    if (value === undefined) delete values[key];
    else values[key] = value;
  }
  return { ...draft, values, reviewRevision: null };
}

export function discardProfileSettingsDraft(draft: ProfileSettingsDraft) {
  return { ...emptyProfileSettingsDraft(), selectedSkillList: draft.selectedSkillList };
}

export function profileReviewState(draft: ProfileSettingsDraft, revision: string) {
  if (draft.reviewRevision === null) return "unreviewed";
  return draft.reviewRevision === revision ? "current" : "changed";
}

export function sameSetting(first: Setting | undefined, second: Setting | undefined) {
  if (!Array.isArray(first) || !Array.isArray(second)) return first === second;
  return first.length === second.length && first.every((name, index) => name === second[index]);
}

export function partyBuffDraftView(saved: PartyBuffAssignments, draft: PartyBuffAssignments) {
  return Object.fromEntries(Object.entries(saved).map(([skill, names]) => [
    skill, Object.hasOwn(draft, skill) ? draft[skill] : names,
  ]));
}

export function partyBuffDraftChanges(saved: PartyBuffAssignments, draft: PartyBuffAssignments) {
  return Object.fromEntries(Object.entries(draft).filter(([skill, names]) =>
    Object.hasOwn(saved, skill) && !sameSetting(saved[skill], names)));
}
