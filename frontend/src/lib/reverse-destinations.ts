export function sharedReverseChoices(reported: readonly unknown[]): string[] | undefined {
  const [first, ...remaining] = reported;
  if (!Array.isArray(first) || !remaining.every(Array.isArray)) return undefined;

  const otherChoices = remaining.map((names) => new Set(names));
  const names = new Set(first.filter((name): name is string => typeof name === "string" && name !== ""));
  return [...names].filter((name) => otherChoices.every((choices) => choices.has(name)));
}

export function matchReversePlaces(places: readonly string[], search: string) {
  const query = search.trim().toLowerCase();
  return places.filter((name) => name.toLowerCase().includes(query));
}
