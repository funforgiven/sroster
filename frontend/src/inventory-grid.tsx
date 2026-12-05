import { useMemo, useState, type ReactNode } from "react";
import { ItemCard, type CardItem, type CardTarget } from "./item-card";
import { Button } from "./components/ui/button";
import type { InventoryCount, Item } from "./lib/api";
import { FIRST_CARRIED_SLOT } from "./lib/carried-bag";
import {
  equipmentLeftSlots, equipmentRightSlots, equipmentSlotCopy, equipmentTopSlots,
} from "./lib/equipment-slot-copy";
import { inventoryCopy, type containerCopy } from "./lib/inventory-copy";
import { inventoryPickCopy } from "./lib/inventory-pick-copy";
import { hasInventoryRuleModel } from "./lib/inventory-pick-rules";
import { itemSearchCopy } from "./lib/item-search-copy";
import { useCopy, useLocale } from "./lib/locale";

export type GridContainerKind = keyof typeof containerCopy;

type SlotItemRenderer = (item: Item, slotLabel: string) => ReactNode;
type SlotSource = { characterId: number; renderSlotItem?: never }
  | { characterId?: never; renderSlotItem: SlotItemRenderer };

function SlotTile({
  item,
  target,
  renderSlotItem,
  slotLabel,
  emptyShort,
  locked = false,
  onPickRules,
}: {
  item?: Item;
  target?: Omit<CardTarget, "index">;
  renderSlotItem?: SlotItemRenderer;
  slotLabel: string;
  emptyShort?: string;
  locked?: boolean;
  onPickRules?: (item: Item & { model: number }, origin: HTMLButtonElement) => void;
}) {
  const rules = useCopy(inventoryPickCopy);
  const t = useCopy(equipmentSlotCopy);
  if (locked) {
    return <span className="sro-slot sro-slot-locked" aria-hidden="true" />;
  }
  if (!item) {
    const label = t("emptySlot", { slot: slotLabel });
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
  if (renderSlotItem) return renderSlotItem(item, slotLabel);
  const openRule = onPickRules && hasInventoryRuleModel(item)
    ? (origin: HTMLButtonElement) => onPickRules(item, origin)
    : undefined;

  return (
    <ItemCard
      item={item}
      target={target && { ...target, index: item.slot }}
      slotLabel={slotLabel}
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
    />
  );
}

export function EquipmentPaperdoll({
  characterId,
  equipment,
  jobEquipment,
  avatar,
  renderSlotItem,
}: SlotSource & {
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
  const equipTarget = characterId === undefined ? undefined : { character: characterId, source: "equipment" };

  return (
    <div className="sro-paperdoll" role="group" aria-label={t("equippedGear")}>
      <div className="sro-paperdoll-top">
        {equipmentTopSlots.map(({ slot, label, short }) => (
          <SlotTile
            key={slot}
            item={bySlot.get(slot)}
            target={equipTarget}
            renderSlotItem={renderSlotItem}
            slotLabel={t(label)}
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
              renderSlotItem={renderSlotItem}
              slotLabel={t(label)}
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
              renderSlotItem={renderSlotItem}
              slotLabel={t(label)}
              emptyShort={t(short)}
            />
          ))}
        </div>
      </div>
      {characterId !== undefined && <div className="sro-paperdoll-bottom">
        {spiritItem ? (
          <div className="sro-spirit-pill">
            <SlotTile
              item={spiritItem}
              target={{ character: characterId, source: "avatar" }}
              slotLabel={t("spirit")}
              emptyShort={t("spiritShort")}
            />
            <span className="sro-spirit-name" title={spiritItem.name}>{spiritItem.name}</span>
          </div>
        ) : (
          <SlotTile
            item={undefined}
            target={{ character: characterId, source: "avatar" }}
            slotLabel={t("spirit")}
            emptyShort={t("spiritShort")}
          />
        )}
        <SlotTile
          item={jobItem}
          target={{ character: characterId, source: jobSource }}
          slotLabel={t("jobSuit")}
          emptyShort={t("jobShort")}
        />
      </div>}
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
  renderSlotItem,
  onPickRules,
}: SlotSource & {
  kind: GridContainerKind;
  items: Item[];
  size: number | null;
  onPickRules?: (item: Item & { model: number }, origin: HTMLButtonElement) => void;
}) {
  const t = useCopy(equipmentSlotCopy);
  const locale = useLocale();
  const [page, setPage] = useState(0);
  const { cols, rows, offset } = gridGeometry(kind, size ?? 0);
  const pageSize = cols * rows;
  const maxSlotIndex = items.reduce((max, item) => Math.max(max, item.slot - offset + 1), 0);
  const capacity = Math.max(size ?? 0, maxSlotIndex);
  const pageCount = Math.max(1, Math.ceil(capacity / pageSize));
  const safePage = Math.min(page, pageCount - 1);
  const bySlot = useMemo(() => {
    const map = new Map<number, Item>();
    for (const item of items) map.set(item.slot, item);
    return map;
  }, [items]);
  const start = safePage * pageSize;
  const target = characterId === undefined ? undefined : { character: characterId, source: kind };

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
          if (locked && size === null) return <span key={slot} className="sro-slot sro-slot-empty" aria-hidden="true" />;
          const item = locked ? undefined : bySlot.get(slot);
          const avatarName = kind === "avatar" && item?.avatar_kind ? t(item.avatar_kind) : undefined;
          const jobSuit = kind === "job_equipment" && relative === 0;
          const slotLabel = avatarName ?? (jobSuit ? t("jobSuit") :
            t("slot", { number: slot.toLocaleString(locale, { useGrouping: false }) }));
          return (
            <SlotTile
              key={slot}
              item={item}
              target={target}
              renderSlotItem={renderSlotItem}
              locked={locked}
              slotLabel={slotLabel}
              emptyShort={jobSuit ? t("jobShort") : undefined}
              onPickRules={onPickRules}
            />
          );
        })}
      </div>
      {size !== null && <div className="sro-bag-footer">
        {items.length.toLocaleString(locale)} / {capacity.toLocaleString(locale)}
      </div>}
    </div>
  );
}

export function ItemCountSummary({
  items,
  groups,
  slotTargets = true,
  loading = false,
  characterId,
  source,
}: {
  items: Item[];
  groups?: InventoryCount[] | null;
  slotTargets?: boolean;
  loading?: boolean;
  characterId: number;
  source: GridContainerKind;
}) {
  const locale = useLocale();
  const inventory = useCopy(inventoryCopy);
  const search = useCopy(itemSearchCopy);
  const t = useCopy(equipmentSlotCopy);
  const bySlot = useMemo(() => new Map(items.map((item) => [item.slot, item])), [items]);

  return (
    <div className="sro-count-wrap">
      <div className="card-label">{t("count")}</div>
      {groups == null ? (
        <section className="panel empty"><p role="status">
          {inventory(loading ? "loadingInventory" : "containerUnavailable")}
        </p></section>
      ) : groups.length === 0 ? (
        <section className="panel empty">
          <p>{t("noItems")}</p>
        </section>
      ) : (
        <section className="panel sro-count-card">
          <ul className="divided-list">
            {groups.map(({ quantity_total, unknown_quantity_places, slots }) => {
              const item = bySlot.get(slots[0]);
              if (!item) return null;
              const target = slotTargets && slots.length === 1 ? { character: characterId, source, index: item.slot } : undefined;
              const key = item.model == null ? `slot:${item.slot}` : JSON.stringify([item.model, item.code, item.plus]);
              const card: CardItem = target ? item : {
                name: item.name, model: item.model, code: item.code, plus: item.plus, facts: item.facts,
              };
              const unknown = unknown_quantity_places > 0 ? search(
                unknown_quantity_places === 1 ? "missingQuantityOne" : "missingQuantityMany",
                { count: unknown_quantity_places.toLocaleString(locale) },
              ) : null;
              return (
                <li className="sro-count-row" key={key}>
                  <ItemCard
                    item={card}
                    label={item.plus ? `${item.name} (+${item.plus.toLocaleString(locale)})` : item.name}
                    target={target}
                    artCharacter={characterId}
                    iconSize={26}
                  />
                  <span className="sro-count-qty">
                    {unknown_quantity_places === slots.length ? "—" : `×${BigInt(quantity_total).toLocaleString(locale)}`}
                    {unknown && <small>{unknown}</small>}
                  </span>
                </li>
              );
            })}
          </ul>
        </section>
      )}
    </div>
  );
}
