import { ItemCard, type CardTarget } from "./item-card";
import type { Item } from "./lib/api";
import { display } from "./measurements";

export default function ItemTable({
  items,
  target,
}: {
  items: Item[];
  target?: Omit<CardTarget, "index">;
}) {
  return (
    <div className="table-scroll">
      <table>
        <thead>
          <tr>
            {["Slot", "Item", "Quantity", "Plus", "Durability"].map((h) => (
              <th key={h}>{h}</th>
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
              <td>{display(i.quantity)}</td>
              <td>{display(i.plus)}</td>
              <td>{display(i.durability)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
