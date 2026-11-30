import type { Item } from "./api";

export type AlchemyChoice = { item: Item; revision?: string; key: string };

export function alchemyChoices(items: Item[], revisions: Record<string, string> | undefined, showAll: boolean): AlchemyChoice[] {
  return items.flatMap((item) => {
    const revision = item.plus !== undefined && item.plus < 255 ? revisions?.[item.slot] : undefined;
    if (!showAll && !revision) return [];
    const key = JSON.stringify([item.slot, item.model, item.name, item.quantity, item.plus, item.durability, revision]);
    return [{ item, revision, key }];
  });
}
