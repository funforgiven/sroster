import type { BlueAttribute, ItemFacts } from "./api";
import type { EquipmentRanges, EquipmentRolls } from "./equipment-stats";
import type { ItemCategory } from "./item-categories";

export type CardItem = {
  name: string;
  name_known?: boolean | null;
  quantity?: number | null;
  plus?: number | null;
  durability?: number | null;
  model?: number | null;
  code?: string | null;
  category?: Exclude<ItemCategory, "all"> | null;
  unit_gold?: number | null;
  total_gold?: string | null;
  rare?: boolean | null;
  blue_options?: number;
  blue_attributes?: BlueAttribute[];
  stat_rolls?: EquipmentRolls;
  stat_values?: EquipmentRanges;
  facts?: ItemFacts;
};

export type CardTarget = { character: number; source: string; index: number };

export type CardDetails = {
  item: CardItem;
  character: string;
  can_share: boolean;
  fingerprint: string;
};

export function sameCardModel(visible: CardItem, current: CardItem) {
  if (visible.model != null && current.model != null) {
    return visible.model === current.model && (!visible.code || !current.code || visible.code === current.code);
  }
  if (visible.code && current.code) return visible.code === current.code;
  if (visible.model != null || current.model != null || visible.code || current.code) return false;
  if (visible.name_known === false || current.name_known === false) {
    return visible.name_known === false && current.name_known === false;
  }
  return visible.name === current.name;
}
