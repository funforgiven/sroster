import { Popover } from "@base-ui/react/popover";
import { itemCategories, type ItemCategory } from "./lib/item-categories";

export type CardItem = {
  name: string;
  quantity?: number;
  plus?: number;
  durability?: number;
  model?: number | null;
  category?: Exclude<ItemCategory, "all"> | null;
  unit_gold?: number;
  rare?: boolean;
};

export function ItemCard({
  item,
  label = item.name,
}: {
  item: CardItem;
  label?: string;
}) {
  const facts: [string, string | number | null | undefined][] = [
    ["Type", item.category && itemCategories[item.category]],
    ["Model", item.model],
    ["Quantity", item.quantity],
    ["Enhancement", item.plus != null ? `+${item.plus}` : null],
    ["Durability", item.durability],
    ["Gold per item", item.unit_gold],
    ["Drop", item.rare == null ? null : item.rare ? "Rare" : "Standard"],
  ];
  return (
    <Popover.Root>
      <Popover.Trigger
        className="item-name"
        openOnHover
        delay={180}
        closeDelay={140}
      >
        {label}
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner
          className="item-card-position"
          side="bottom"
          align="start"
          sideOffset={6}
          collisionPadding={8}
        >
          <Popover.Popup className="item-card">
            <Popover.Title>{item.name}</Popover.Title>
            <dl>
              {facts
                .filter(([, value]) => value != null)
                .map(([name, value]) => (
                  <div key={name}>
                    <dt>{name}</dt>
                    <dd>{typeof value === "number" ? String(value) : value}</dd>
                  </div>
                ))}
            </dl>
            <Popover.Close className="item-card-close">Close</Popover.Close>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
