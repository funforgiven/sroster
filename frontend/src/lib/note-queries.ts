export const notesKey = (scope: string | null) => ["notes", scope] as const;
export const notePageKey = (scope: string | null, filter: string) =>
  [...notesKey(scope), "list", filter] as const;
export const noteDetailKey = (scope: string, note: string) =>
  [...notesKey(scope), "detail", note] as const;
