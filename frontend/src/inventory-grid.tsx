import { useMemo, useState } from "react";
import { ItemCard, ItemIcon, type CardTarget } from "./item-card";
import { Button } from "./components/ui/button";
import type { Item } from "./lib/api";
import { equipmentSlotCopy } from "./lib/equipment-slot-copy";
import type { containerCopy } from "./lib/inventory-copy";
import { inventoryPickCopy } from "./lib/inventory-pick-copy";
import { hasInventoryRuleModel } from "./lib/inventory-pick-rules";
import { useCopy, useLocale } from "./lib/locale";

export type GridContainerKind = keyof typeof containerCopy;

export const FIRST_CARRIED_SLOT = 13;

const equipmentTopSlots = [
  { slot: 6, label: "weapon", short: "weaponShort" },
  { slot: 7, label: "shield", short: "shieldShort" },
] as const;

const equipmentLeftSlots = [
  { slot: 0, label: "head", short: "head" },
  { slot: 1, label: "chest", short: "chest" },
  { slot: 4, label: "legs", short: "legs" },
  { slot: 9, label: "earrings", short: "earringsShort" },
  { slot: 11, label: "leftRing", short: "ringShort" },
] as const;

const equipmentRightSlots = [
  { slot: 2, label: "shoulders", short: "shouldersShort" },
  { slot: 3, label: "hands", short: "hands" },
  { slot: 5, label: "feet", short: "feet" },
  { slot: 10, label: "necklace", short: "necklaceShort" },
  { slot: 12, label: "rightRing", short: "ringShort" },
] as const;

function SlotTile({
  item,
  target,
  emptyLabel,
  emptyShort,
  locked = false,
  onPickRules,
}: {
  item?: Item;
  target: Omit<CardTarget, "index">;
  emptyLabel?: string;
  emptyShort?: string;
  locked?: boolean;
  onPickRules?: (item: Item & { model: number }, origin: HTMLButtonElement) => void;
}) {
  const locale = useLocale();
  const rules = useCopy(inventoryPickCopy);
  const t = useCopy(equipmentSlotCopy);
  if (locked) {
    return <span className="sro-slot sro-slot-locked" aria-hidden="true" />;
  }
  if (!item) {
    const label = emptyLabel ? t("emptySlot", { slot: emptyLabel }) : undefined;
    return (
      <span
        className="sro-slot sro-slot-empty"
        title={label}
        aria-label={label}
      >
        {emptyShort && <span className="sro-slot-placeholder" aria-hidden="true">{emptyShort}</span>}
      </span>
    );
  }
  const openRule = onPickRules && hasInventoryRuleModel(item)
    ? (origin: HTMLButtonElement) => onPickRules(item, origin)
    : undefined;
  const cardTarget: CardTarget = { ...target, index: item.slot };
  const label = [
    emptyLabel,
    item.name,
    item.plus ? `+${item.plus}` : null,
    item.quantity && item.quantity > 1 ? `×${item.quantity.toLocaleString(locale)}` : null,
  ].filter(Boolean).join(" · ");

  return (
    <ItemCard
      item={item}
      target={cardTarget}
      triggerClassName="sro-slot sro-slot-filled"
      ariaLabel={label}
      onContextMenu={openRule ? (event) => {
        event.preventDefault();
        openRule(event.currentTarget);
      } : undefined}
      footer={openRule ? (
        <button
          type="button"
          className="item-tip-action"
          data-pick-rules
          onClick={(event) => openRule(event.currentTarget)}
        >
          <span>{rules("pickRules")}</span>
        </button>
      ) : undefined}
    >
      <ItemIcon item={item} target={cardTarget} size={44} fallback />
      {item.plus != null && item.plus > 0 && (
        <span className="sro-slot-plus" aria-hidden="true">+{item.plus}</span>
      )}
      {item.quantity != null && item.quantity > 1 && (
        <span className="sro-slot-qty" aria-hidden="true">{item.quantity.toLocaleString(locale)}</span>
      )}
    </ItemCard>
  );
}

export function EquipmentPaperdoll({
  characterId,
  equipment,
  jobEquipment,
  avatar,
}: {
  characterId: number;
  equipment?: Item[] | null;
  jobEquipment?: Item[] | null;
  avatar?: Item[] | null;
}) {
  const t = useCopy(equipmentSlotCopy);
  const bySlot = useMemo(() => {
    const map = new Map<number, Item>();
    for (const item of equipment ?? []) map.set(item.slot, item);
    return map;
  }, [equipment]);
  const jobItem = jobEquipment?.find((item) => item.slot === 8) ?? bySlot.get(8);
  const jobSource = jobEquipment?.some((item) => item.slot === 8) ? "job_equipment" : "equipment";
  const spiritItem = avatar?.find((item) => item.avatar_kind === "spirit");
  const equipTarget = { character: characterId, source: "equipment" };

  return (
    <div className="sro-paperdoll" aria-label={t("equippedGear")}>
      <div className="sro-paperdoll-top">
        {equipmentTopSlots.map(({ slot, label, short }) => (
          <SlotTile
            key={slot}
            item={bySlot.get(slot)}
            target={equipTarget}
            emptyLabel={t(label)}
            emptyShort={t(short)}
          />
        ))}
      </div>
      <div className="sro-paperdoll-body">
        <div className="sro-paperdoll-col">
          {equipmentLeftSlots.map(({ slot, label, short }) => (
            <SlotTile
              key={slot}
              item={bySlot.get(slot)}
              target={equipTarget}
              emptyLabel={t(label)}
              emptyShort={t(short)}
            />
          ))}
        </div>
        <div className="sro-paperdoll-figure" aria-hidden="true">
          <svg viewBox="0 0 80 180" fill="none" stroke="currentColor" strokeWidth="1.5">
            <circle cx="40" cy="24" r="14" />
            <path d="M18 62 C18 46 62 46 62 62 L58 112 L52 170 L42 170 L40 124 L38 170 L28 170 L22 112 Z" />
          </svg>
        </div>
        <div className="sro-paperdoll-col">
          {equipmentRightSlots.map(({ slot, label, short }) => (
            <SlotTile
              key={slot}
              item={bySlot.get(slot)}
              target={equipTarget}
              emptyLabel={t(label)}
              emptyShort={t(short)}
            />
          ))}
        </div>
      </div>
      <div className="sro-paperdoll-bottom">
        {spiritItem ? (
          <div className="sro-spirit-pill">
            <SlotTile
              item={spiritItem}
              target={{ character: characterId, source: "avatar" }}
              emptyLabel={t("spirit")}
              emptyShort={t("spiritShort")}
            />
            <span className="sro-spirit-name" title={spiritItem.name}>{spiritItem.name}</span>
          </div>
        ) : (
          <SlotTile
            item={undefined}
            target={{ character: characterId, source: "avatar" }}
            emptyLabel={t("spirit")}
            emptyShort={t("spiritShort")}
          />
        )}
        <SlotTile
          item={jobItem}
          target={{ character: characterId, source: jobSource }}
          emptyLabel={t("jobSuit")}
          emptyShort={t("jobShort")}
        />
      </div>
    </div>
  );
}

function gridGeometry(kind: GridContainerKind, size: number) {
  switch (kind) {
    case "carried":
      return { cols: 4, rows: 8, offset: FIRST_CARRIED_SLOT };
    case "avatar":
      return { cols: Math.max(5, Math.min(6, size)), rows: size > 6 ? 2 : 1, offset: 0 };
    case "pickup_pet":
      return { cols: 7, rows: 4, offset: 0 };
    case "storage":
    case "guild":
      return { cols: 6, rows: 5, offset: 0 };
    case "transport":
    case "job_pouch":
      return size <= 16 ? { cols: 4, rows: Math.max(1, Math.ceil(size / 4)), offset: 0 }
        : { cols: 7, rows: 4, offset: 0 };
    case "job_equipment":
      return { cols: 3, rows: 1, offset: 8 };
    default:
      return { cols: 4, rows: 4, offset: 0 };
  }
}

export function SlotGrid({
  kind,
  items,
  size,
  characterId,
  onPickRules,
}: {
  kind: GridContainerKind;
  items: Item[];
  size: number;
  characterId: number;
  onPickRules?: (item: Item & { model: number }, origin: HTMLButtonElement) => void;
}) {
  const t = useCopy(equipmentSlotCopy);
  const locale = useLocale();
  const [page, setPage] = useState(0);
  const { cols, rows, offset } = gridGeometry(kind, size);
  const pageSize = cols * rows;
  const maxSlotIndex = items.reduce((max, item) => Math.max(max, item.slot - offset + 1), 0);
  const capacity = Math.max(size, maxSlotIndex);
  const pageCount = Math.max(1, Math.ceil(capacity / pageSize));
  const safePage = Math.min(page, pageCount - 1);
  const bySlot = useMemo(() => {
    const map = new Map<number, Item>();
    for (const item of items) map.set(item.slot, item);
    return map;
  }, [items]);
  const start = safePage * pageSize;
  const target = { character: characterId, source: kind };

  return (
    <div className="sro-bag-frame">
      {pageCount > 1 && (
        <div className="segmented sro-bag-pages" role="group" aria-label={t("containerPages")}>
          {Array.from({ length: pageCount }, (_, index) => (
            <Button
              key={index}
              type="button"
              size="sm"
              variant="ghost"
              aria-pressed={safePage === index}
              onClick={() => setPage(index)}
            >
              {t("page", { number: (index + 1).toLocaleString(locale) })}
            </Button>
          ))}
        </div>
      )}
      <div
        className="sro-slot-grid"
        style={{ gridTemplateColumns: `repeat(${cols}, var(--sro-slot))` }}
      >
        {Array.from({ length: pageSize }, (_, index) => {
          const relative = start + index;
          const slot = offset + relative;
          const locked = relative >= capacity;
          const item = locked ? undefined : bySlot.get(slot);
          const avatarName = kind === "avatar" && item?.avatar_kind ? t(item.avatar_kind) : undefined;
          const jobSuit = kind === "job_equipment" && relative === 0;
          return (
            <SlotTile
              key={slot}
              item={item}
              target={target}
              locked={locked}
              emptyLabel={avatarName ?? (jobSuit ? t("jobSuit") : t("slot", { number: String(slot) }))}
              emptyShort={jobSuit ? t("jobShort") : undefined}
              onPickRules={onPickRules}
            />
          );
        })}
      </div>
      <div className="sro-bag-footer">
        {items.length.toLocaleString(locale)} / {capacity.toLocaleString(locale)}
      </div>
    </div>
  );
}

export function ItemCountSummary({
  items,
  characterId,
  source,
}: {
  items: Item[];
  characterId: number;
  source: string;
}) {
  const locale = useLocale();
  const t = useCopy(equipmentSlotCopy);
  const grouped = useMemo(() => {
    const map = new Map<string, { item: Item; total: number; slots: number }>();
    for (const item of items) {
      const key = item.model != null ? `m:${item.model}:${item.plus ?? 0}` : `n:${item.name}:${item.plus ?? 0}`;
      const qty = item.quantity ?? 1;
      const existing = map.get(key);
      if (existing) {
        existing.total += qty;
        existing.slots += 1;
      } else {
        map.set(key, { item, total: qty, slots: 1 });
      }
    }
    return [...map.values()].sort((a, b) => b.total - a.total || a.item.name.localeCompare(b.item.name));
  }, [items]);

  return (
    <div className="sro-count-wrap">
      <div className="card-label">{t("count")}</div>
      {grouped.length === 0 ? (
        <section className="panel empty">
          <p>{t("noItems")}</p>
        </section>
      ) : (
        <section className="panel sro-count-card">
          <ul className="divided-list">
            {grouped.map(({ item, total, slots }) => {
              const target: CardTarget = { character: characterId, source, index: item.slot };
              return (
                <li className="sro-count-row" key={`${item.slot}:${item.name}`}>
                  <ItemCard
                    item={slots === 1 ? item : {
                      ...item, stat_rolls: undefined, stat_values: undefined, blue_options: undefined, blue_attributes: undefined,
                    }}
                    label={item.plus ? `${item.name} (+${item.plus})` : item.name}
                    target={target}
                    iconSize={26}
                  />
                  <span className="sro-count-qty">×{total.toLocaleString(locale)}</span>
                </li>
              );
            })}
          </ul>
        </section>
      )}
    </div>
  );
}
