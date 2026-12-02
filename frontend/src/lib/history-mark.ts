export function historyMarkTargetIds(targets: readonly { id: number }[]): number[] {
  return targets.map(({ id }) => id).sort((left, right) => left - right);
}

export function historyMarkScopeMatches(reviewed: readonly number[], current: readonly number[]): boolean {
  return reviewed.length === current.length && reviewed.every((id, index) => id === current[index]);
}

export function historyMarkDraftKey(session: string | null | undefined, editor: string) {
  return ["history-mark-draft", session ?? null, editor] as const;
}
