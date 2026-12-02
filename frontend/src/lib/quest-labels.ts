import { nativeNameMatcher, type NativeSearchLocale } from "./native-labels.ts";

export type QuestTarget = { code: string; name: string | null };
export type ActiveQuestNpc = { model: number; name: string | null };

type ActiveQuest = { id: number; name: string; code: string | null; npcs: readonly ActiveQuestNpc[] };
type QuestTargets = { npcs: readonly QuestTarget[]; monsters: readonly QuestTarget[] };

export function targetLabel(targets: readonly QuestTarget[]) {
  return targets.map((target) => target.name ?? target.code).join(", ");
}

export function questNpcLabel(observed: readonly ActiveQuestNpc[] | undefined, definition: readonly QuestTarget[] | undefined,
  labelModel: (id: number) => string) {
  return observed?.length ? observed.map((npc) => npc.name ?? labelModel(npc.model)).join(", ")
    : targetLabel(definition ?? []);
}

export function activeQuestMatcher(search: string, locale?: NativeSearchLocale) {
  const matchesName = nativeNameMatcher(search, locale);
  const matchesCode = nativeNameMatcher(search);
  const matchesTarget = ({ code, name }: QuestTarget) => matchesCode(code) || (name !== null && name !== code && matchesName(name));
  return (quest: ActiveQuest, definition?: QuestTargets) => {
    if ((quest.name !== quest.code && matchesName(quest.name))
        || matchesCode(String(quest.id)) || (quest.code !== null && matchesCode(quest.code))) return true;
    const npcMatches = quest.npcs.length > 0
      ? quest.npcs.some(({ model, name }) => matchesCode(String(model)) || (name !== null && matchesName(name)))
      : definition?.npcs.some(matchesTarget);
    return npcMatches === true || definition?.monsters.some(matchesTarget) === true;
  };
}
