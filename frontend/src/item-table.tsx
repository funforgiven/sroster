import { ItemCard, type CardTarget } from "./item-card";
import type { ReactNode } from "react";
import { Button } from "./components/ui/button";
import type { Item } from "./lib/api";
import { inventoryCopy } from "./lib/inventory-copy";
import { inventoryPickCopy } from "./lib/inventory-pick-copy";
import { hasInventoryRuleModel } from "./lib/inventory-pick-rules";
import { useCopy, useLocale } from "./lib/locale";

const columns = ["slot", "item", "quantity", "plus", "durability"] as const;

export default function ItemTable({
  items,
  target,
  slotName,
  label,
  renderItem,
  showEquipmentDetails = true,
  onPickRules,
}: {
  items: Item[];
  target?: Omit<CardTarget, "index">;
  slotName?: (slot: number) => string;
  label?: string;
  renderItem?: (item: Item) => ReactNode;
  showEquipmentDetails?: boolean;
  onPickRules?: (item: Item & { model: number }, origin: HTMLButtonElement) => void;
}) {
  const t = useCopy(inventoryCopy);
  const rules = useCopy(inventoryPickCopy);
  const locale = useLocale();
  const number = (value: number | undefined) => value?.toLocaleString(locale, { maximumFractionDigits: 1 }) ?? "—";
  return (
    <div className="table-scroll" lang={locale} role={label ? "region" : undefined}
      tabIndex={label ? 0 : undefined} aria-label={label}>
      <table>
        <thead>
          <tr>
            {(showEquipmentDetails ? columns : columns.slice(0, 3)).map((column) => (
              <th key={column} scope="col">{t(column)}</th>
            ))}
            {onPickRules && <th scope="col">{rules("pickRules")}</th>}
          </tr>
        </thead>
        <tbody>
          {items.map((i) => {
            const open = onPickRules && hasInventoryRuleModel(i)
              ? (origin: HTMLButtonElement) => onPickRules(i, origin) : undefined;
            return <tr key={i.slot} onContextMenu={open && ((event) => {
              const origin = event.currentTarget.querySelector<HTMLButtonElement>("[data-pick-rules]");
              if (origin) {
                event.preventDefault();
                open(origin);
              }
            })}>
              <td>{slotName?.(i.slot) ?? i.slot.toLocaleString(locale, { useGrouping: false })}</td>
              <td>
                {renderItem ? renderItem(i) : <ItemCard
                  item={i}
                  target={target && { ...target, index: i.slot }}
                />}
              </td>
              <td>{number(i.quantity)}</td>
              {showEquipmentDetails && <>
                <td>{number(i.plus)}</td>
                <td>{number(i.durability)}</td>
              </>}
              {onPickRules && <td>{open && <Button type="button" size="sm" variant="outline" data-pick-rules
                aria-label={rules("openRules", { item: i.name })} onClick={(event) => open(event.currentTarget)}>
                {rules("pickRules")}
              </Button>}</td>}
            </tr>;
          })}
        </tbody>
      </table>
    </div>
  );
}
