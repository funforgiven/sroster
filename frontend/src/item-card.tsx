import { Popover } from "@base-ui/react/popover";
import { lazy, Suspense, useState } from "react";
const ItemPicture = lazy(() => import("./item-picture"));
import { itemCategories, type ItemCategory } from "./lib/item-categories";
import type { ItemFacts } from "./lib/api";

export type CardItem = {
  name: string;
  quantity?: number;
  plus?: number;
  durability?: number;
  model?: number | null;
  category?: Exclude<ItemCategory, "all"> | null;
  unit_gold?: number;
  rare?: boolean;
  facts?: ItemFacts;
};
export type CardTarget = { character: number; source: string; index: number };

export function ItemCard({
  item,
  label = item.name,
  target,
}: {
  item: CardItem;
  label?: string;
  target?: CardTarget;
}) {
  const [picture, setPicture] = useState(false);
  const facts: [string, string | number | null | undefined][] = [
    ["Type", item.category && itemCategories[item.category]],
    ["Model", item.model],
    ["Quantity", item.quantity],
    ["Enhancement", item.plus != null ? `+${item.plus}` : null],
    ["Durability", item.durability],
    ["Item level", item.facts?.level],
    ["Max stack", item.facts?.max_stack],
    ["Cash item", item.facts?.cash_item == null ? null : item.facts.cash_item ? "Yes" : "No"],
    ["Gold per item", item.unit_gold],
    ["Drop", item.rare == null ? null : item.rare ? "Rare" : "Standard"],
  ];
  return (
    <Popover.Root
      onOpenChange={(open) => {
        if (!open) setPicture(false);
      }}
    >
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
            {target && (
              <button
                type="button"
                className="item-card-close"
                aria-expanded={picture}
                onClick={() => setPicture(!picture)}
              >
                Item picture
              </button>
            )}
            {target && picture && (
              <Suspense fallback={<p role="status">Opening picture…</p>}>
                <ItemPicture item={item} target={target} />
              </Suspense>
            )}
            <Popover.Close className="item-card-close">Close</Popover.Close>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
