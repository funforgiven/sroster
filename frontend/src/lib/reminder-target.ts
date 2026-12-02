type ReminderTarget =
  | { status: "ready"; character: number | null }
  | { status: "choose" | "unavailable" };

export function resolveReminderTarget(
  requested: number | null | undefined,
  linkedCharacters: readonly { id: number }[],
  optional: boolean,
): ReminderTarget {
  if (typeof requested === "number") {
    return linkedCharacters.some(({ id }) => id === requested)
      ? { status: "ready", character: requested }
      : { status: "unavailable" };
  }
  if (optional) return { status: "ready", character: null };
  if (linkedCharacters.length === 1) return { status: "ready", character: linkedCharacters[0].id };
  return { status: "choose" };
}
