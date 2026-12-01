import { ItemCard, type CardTarget } from "./item-card";
import type { Item } from "./lib/api";
import { inventoryCopy } from "./lib/inventory-copy";
import { useCopy, useLocale } from "./lib/locale";

const columns = ["slot", "item", "quantity", "plus", "durability"] as const;

export default function ItemTable({
  items,
  target,
  showEquipmentDetails = true,
}: {
  items: Item[];
  target?: Omit<CardTarget, "index">;
  showEquipmentDetails?: boolean;
}) {
  const t = useCopy(inventoryCopy);
  const locale = useLocale();
  const number = (value: number | undefined) => value?.toLocaleString(locale, { maximumFractionDigits: 1 }) ?? "—";
  return (
    <div className="table-scroll" lang={locale}>
      <table>
        <thead>
          <tr>
            {(showEquipmentDetails ? columns : columns.slice(0, 3)).map((column) => (
              <th key={column} scope="col">{t(column)}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {items.map((i) => (
            <tr key={i.slot}>
              <td>{i.slot}</td>
              <td>
                <ItemCard
                  item={i}
                  target={target && { ...target, index: i.slot }}
                />
              </td>
              <td>{number(i.quantity)}</td>
              {showEquipmentDetails && <>
                <td>{number(i.plus)}</td>
                <td>{number(i.durability)}</td>
              </>}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
