import type { Item } from "./api";

export type AlchemyChoice = { item: Item; revision?: string; key: string };

export function matchesAlchemyPlusReview(choice: AlchemyChoice | undefined, review: {
  key: string; slot: number; expected_revision: string; target: number;
}) {
  return choice?.key === review.key && choice.revision === review.expected_revision && choice.item.slot === review.slot
    && choice.item.plus !== undefined && choice.item.plus < review.target;
}

export function alchemyChoices(items: Item[], revisions: Record<string, string> | undefined, showAll: boolean): AlchemyChoice[] {
  return items.flatMap((item) => {
    const revision = item.plus !== undefined && item.plus < 255 ? revisions?.[item.slot] : undefined;
    if (!showAll && !revision) return [];
    const key = JSON.stringify([item.slot, item.model, item.name, item.quantity, item.plus, item.durability, revision]);
    return [{ item, revision, key }];
  });
}
