import type { AutoMastery, Mastery } from "../character-activity";

type Book = NonNullable<Mastery["catalog"]>[number];
type LearnedSkill = NonNullable<Mastery["skills"]>[number];

export function masteryBooks(catalog: Mastery["catalog"]) {
  const tree = new Map<number, Map<number | null, Book[]>>();
  const sorted = [...(catalog ?? [])].sort((a, b) => a.mastery - b.mastery
    || (a.series ?? 65536) - (b.series ?? 65536) || a.required_level - b.required_level || a.id - b.id);
  for (const book of sorted) {
    const branches = tree.get(book.mastery) ?? new Map<number | null, Book[]>();
    const books = branches.get(book.series) ?? [];
    books.push(book);
    branches.set(book.series, books);
    tree.set(book.mastery, branches);
  }
  return tree;
}

export function learnedBookLevels(skills: Mastery["skills"]) {
  const levels = new Map<string, number>();
  for (const skill of skills ?? []) {
    if (skill.mastery === null || skill.book === undefined || skill.level === null) continue;
    const key = `${skill.mastery}:${skill.book}`;
    levels.set(key, Math.max(levels.get(key) ?? 0, skill.level));
  }
  return levels;
}

export function learnedSkillsOutsideBooks(skills: Mastery["skills"], catalog: Mastery["catalog"]) {
  const bookNames = new Map((catalog ?? []).map((book) => [`${book.mastery}:${book.id}`, book.name]));
  const byMastery = new Map<number, LearnedSkill[]>();
  for (const skill of skills ?? []) {
    if (skill.mastery === null || (skill.book !== undefined && bookNames.get(`${skill.mastery}:${skill.book}`) === skill.name)) continue;
    const rows = byMastery.get(skill.mastery) ?? [];
    rows.push(skill);
    byMastery.set(skill.mastery, rows);
  }
  return byMastery;
}

export function applyAutoNames(current: string[], names: string[], enable: boolean) {
  const target = new Set(names);
  if (enable) {
    for (const name of current) target.delete(name);
    return target.size ? [...current, ...target] : current;
  }
  const remaining = current.filter((name) => !target.has(name));
  return remaining.length !== current.length ? remaining : current;
}

export function missingAutoNames(saved: string[], requested: string[], available: string[]) {
  const known = new Set([...saved, ...available]);
  return requested.filter((name) => !known.has(name));
}

export function autoMasteryChanges(saved: AutoMastery, requested: AutoMastery): Partial<AutoMastery> {
  const changes: Partial<AutoMastery> = {};
  if (saved.gap !== requested.gap) changes.gap = requested.gap;
  for (const list of ["masteries", "skills"] as const) {
    if (saved[list].length !== requested[list].length || saved[list].some((name, index) => name !== requested[list][index])) {
      changes[list] = requested[list];
    }
  }
  return changes;
}
