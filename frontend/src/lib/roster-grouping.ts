export type RosterGroup = { id: string; name: string; members: number[]; collapsed: boolean };
export type Organization = { revision: number; order: number[]; groups: RosterGroup[] };

export function organizeCharacters<T extends { id: number }>(characters: readonly T[], organization?: Organization) {
  const rank = new Map(organization?.order.map((id, index) => [id, index]));
  const ordered = rank.size ? [...characters].sort(
    (a, b) => (rank.get(a.id) ?? rank.size) - (rank.get(b.id) ?? rank.size),
  ) : [...characters];
  const byMember = new Map<number, T[]>();
  const groups = (organization?.groups ?? []).map((group) => {
    const members: T[] = [];
    for (const id of group.members) byMember.set(id, members);
    return { group, members };
  });
  const ungrouped: T[] = [];
  for (const member of ordered) {
    (byMember.get(member.id) ?? ungrouped).push(member);
  }
  return { ordered, groups, ungrouped };
}

export function characterSections<T extends { id: number }>(characters: readonly T[], organization?: Organization) {
  const { groups, ungrouped } = organizeCharacters(characters, organization);
  const visible: { group: RosterGroup | null; members: T[] }[] = groups.filter(({ members }) => members.length);
  if (ungrouped.length) visible.push({ group: null, members: ungrouped });
  return visible;
}
