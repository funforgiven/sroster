import { ItemCard } from "./item-card";
import type { Item } from "./lib/api";
import { display } from "./measurements";

export default function ItemTable({ items }: { items: Item[] }) {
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
                <ItemCard item={i} />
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
