export type SkillGroup = "attack" | "buff" | "healing" | "resurrect" | "imbue";
export type SkillOption = { name: string; level: number | null; groups: SkillGroup[]; normal_only: boolean };

export function nativeSkillMatcher(search: string, searchLocale?: "tr" | null) {
  const lower = searchLocale === "tr" ? (value: string) => value.toLocaleLowerCase("tr") : (value: string) => value.toLowerCase();
  const term = lower(search.trim());
  return (name: string) => lower(name).includes(term);
}

export function allowsSkill(option: SkillOption, group: SkillGroup) {
  return option.normal_only || group === "resurrect" || group === "imbue" ? option.groups.includes(group) : true;
}

export function unavailableSkillAdditions(saved: string[], draft: string[], group: SkillGroup, choices: SkillOption[]) {
  const remaining = new Map<string, number>();
  for (const name of saved) remaining.set(name, (remaining.get(name) ?? 0) + 1);
  const choicesByName = new Set(choices.filter((option) => allowsSkill(option, group)).map(({ name }) => name));
  const unavailable = new Set<string>();
  for (const name of draft) {
    const count = remaining.get(name);
    if (count !== undefined && count > 0) {
      remaining.set(name, count - 1);
    } else if (count === 0 || !choicesByName.delete(name)) {
      unavailable.add(name);
    }
  }
  return [...unavailable];
}
