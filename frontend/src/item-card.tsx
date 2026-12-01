import { Popover } from "@base-ui/react/popover";
import { lazy, Suspense, useState } from "react";
const ItemPicture = lazy(() => import("./item-picture"));
import type { ItemCategory } from "./lib/item-categories";
import type { ItemFacts } from "./lib/api";
import { historyItemCopy } from "./lib/history-copy";
import { inventoryCopy } from "./lib/inventory-copy";
import { pictureItemName } from "./lib/item-picture-copy";
import { useCopy, useLocale } from "./lib/locale";

export type CardItem = {
  name: string;
  name_known?: boolean | null;
  quantity?: number;
  plus?: number;
  durability?: number;
  model?: number | null;
  category?: Exclude<ItemCategory, "all"> | null;
  unit_gold?: number;
  rare?: boolean | null;
  facts?: ItemFacts;
};
export type CardTarget = { character: number; source: string; index: number };

export function ItemCard({
  item,
  label,
  target,
}: {
  item: CardItem;
  label?: string;
  target?: CardTarget;
}) {
  const [picture, setPicture] = useState(false);
  const t = useCopy(inventoryCopy);
  const itemCategory = useCopy(historyItemCopy);
  const locale = useLocale();
  const name = pictureItemName(item, locale);
  const rarity = item.facts?.rare;
  const rare = rarity === true || item.rare === true;
  const facts: [keyof typeof inventoryCopy, string | number | null | undefined][] = [
    ["type", item.category && itemCategory(item.category)],
    ["model", item.model],
    ["quantity", item.quantity],
    ["enhancement", item.plus != null ? `+${item.plus}` : null],
    ["durability", item.durability],
    ["itemLevel", item.facts?.level],
    ["maxStack", item.facts?.max_stack],
    ["cashItem", item.facts?.cash_item == null ? null : t(item.facts.cash_item ? "yes" : "no")],
    ["rarity", rarity == null ? null : t(rarity ? "rare" : "standard")],
    ["goldPerItem", item.unit_gold],
    ["drop", item.rare == null ? null : t(item.rare ? "rare" : "standard")],
  ];
  return (
    <Popover.Root
      onOpenChange={(open) => {
        if (!open) setPicture(false);
      }}
    >
      <Popover.Trigger
        className="item-name"
        data-rare={rare || undefined}
        openOnHover
        delay={180}
        closeDelay={140}
      >
        {label ?? name}
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner
          className="item-card-position"
          side="bottom"
          align="start"
          sideOffset={6}
          collisionPadding={8}
        >
          <Popover.Popup className="item-card" lang={locale} data-rare={rare || undefined}>
            <Popover.Title>{name}</Popover.Title>
            <dl>
              {facts
                .filter(([, value]) => value != null)
                .map(([name, value]) => (
                  <div key={name}>
                    <dt>{t(name)}</dt>
                    <dd>{typeof value === "number" && name !== "model" ? value.toLocaleString(locale) : value}</dd>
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
                {t("itemPicture")}
              </button>
            )}
            {target && picture && (
              <Suspense fallback={<p role="status">{t("openingPicture")}</p>}>
                <ItemPicture item={item} target={target} />
              </Suspense>
            )}
            <Popover.Close className="item-card-close">{t("close")}</Popover.Close>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
