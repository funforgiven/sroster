import { Popover } from "@base-ui/react/popover";
import { lazy, Suspense, useState } from "react";
const ItemPicture = lazy(() => import("./item-picture"));
import type { ItemCategory } from "./lib/item-categories";
import type { BlueAttribute, ItemFacts } from "./lib/api";
import { equipmentRange, equipmentStatCopy, equipmentStatKeys } from "./lib/equipment-stats";
import { historyItemCopy } from "./lib/history-copy";
import { inventoryCopy } from "./lib/inventory-copy";
import { pictureItemName } from "./lib/item-picture-copy";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { stackPrice, unitPrice } from "./lib/stall-price";

export type CardItem = {
  name: string;
  name_known?: boolean | null;
  quantity?: number;
  plus?: number;
  durability?: number;
  model?: number | null;
  code?: string | null;
  category?: Exclude<ItemCategory, "all"> | null;
  unit_gold?: number | null;
  total_gold?: string | null;
  rare?: boolean | null;
  blue_options?: number;
  blue_attributes?: BlueAttribute[];
  facts?: ItemFacts;
};
export type CardTarget = { character: number; source: string; index: number };

function ItemIcon({ item, target }: { item: CardItem; target: CardTarget }) {
  const session = useSession(false);
  const [failed, setFailed] = useState<string>();
  if (!session.data?.item_art || !item.model || (!item.code && item.name_known === false)) return null;
  const query = new URLSearchParams(item.code ? { code: item.code } : { name: item.name });
  const url = `/api/characters/${target.character}/item-icons/${item.model}?${query}`;
  return failed === url ? null : <img className="item-icon" src={url} alt="" width="24" height="24"
    loading="lazy" decoding="async" onError={() => setFailed(url)} />;
}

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
  const statLabel = useCopy(equipmentStatCopy);
  const locale = useLocale();
  const name = pictureItemName(item, locale);
  const rarity = item.facts?.rare;
  const rare = rarity === true || item.rare === true;
  const baseStats = equipmentStatKeys.flatMap((key) => {
    const bounds = item.facts?.base_stats?.[key];
    return bounds ? [{ key, display: equipmentRange(key, bounds, locale) }] : [];
  });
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
    ["blueOptions", item.blue_options],
    ["goldPerItem", unitPrice(item, locale)],
    ["totalGold", stackPrice(item, locale)],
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
        {target && item.model != null && <ItemIcon item={item} target={target} />}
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
            <Popover.Title>{target && item.model != null && <ItemIcon item={item} target={target} />}{name}</Popover.Title>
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
            {baseStats.length > 0 && <section aria-label={t("baseEquipmentStats")}>
              <h3>{t("baseEquipmentStats")}</h3>
              <dl>{baseStats.map(({ key, display }) => <div key={key}>
                <dt>{statLabel(key)}</dt><dd>{display}</dd>
              </div>)}</dl>
            </section>}
            {!!item.blue_attributes?.length && (
              <ul className="item-blue-attributes" aria-label={t("blueOptions")}>
                {item.blue_attributes.map((attribute, index) => (
                  <li key={`${attribute.id}-${index}`}>{attribute.label}</li>
                ))}
              </ul>
            )}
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
