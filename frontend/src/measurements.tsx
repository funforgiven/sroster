import type { Item } from "./lib/api";

const numeric = new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 });
export function display(value: unknown): string {
  if (value == null) return "—";
  if (typeof value === "number") return numeric.format(value);
  if (typeof value === "boolean") return value ? "Yes" : "No";
  if (Array.isArray(value)) return value.join(", ") || "—";
  if (typeof value === "object")
    return (
      Object.entries(value)
        .map(([k, v]) => `${k} ${v}`)
        .join(", ") || "—"
    );
  return String(value);
}
export function Inventory({ items }: { items?: Item[] | null }) {
  return (
    <section className="panel">
      <h2>Inventory</h2>
      {items?.length ? (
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
                  <td>{i.name}</td>
                  <td>{display(i.quantity)}</td>
                  <td>{display(i.plus)}</td>
                  <td>{display(i.durability)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <p>{items ? "Bag is empty." : "Waiting for an inventory report."}</p>
      )}
    </section>
  );
}
