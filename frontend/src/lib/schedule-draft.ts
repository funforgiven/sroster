export function advanceSavedScheduleDraft<Draft extends { id: string; revision: number }>(
  current: Draft,
  submitted: Draft,
  revision: number,
): Draft | null {
  if (current === submitted) return null;
  if (current.id !== submitted.id || current.revision !== submitted.revision) return current;
  return { ...current, revision };
}
