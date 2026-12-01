import { Popover } from "@base-ui/react/popover";
import { useQuery } from "@tanstack/react-query";
import { lazy, Suspense, useState, type MouseEventHandler, type ReactNode } from "react";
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

type Detail = [string, string | number | null | undefined];

function ItemDetails({ rows }: { rows: Detail[] }) {
  const locale = useLocale();
  const visible = rows.filter(([, value]) => value != null);
  if (!visible.length) return null;
  return <dl>{visible.map(([label, value]) => (
    <div key={label}>
      <dt>{label}</dt>
      <dd>{typeof value === "number" ? value.toLocaleString(locale) : value}</dd>
    </div>
  ))}</dl>;
}

export function ItemIcon({
  item,
  target,
  size = 24,
  fallback = false,
}: {
  item: CardItem;
  target: CardTarget;
  size?: number;
  fallback?: boolean;
}) {
  const session = useSession(false);
  const [failed, setFailed] = useState<string>();
  const canFetch = Boolean(session.data?.item_art && item.model && (item.code || item.name_known !== false));
  const query = new URLSearchParams(item.code ? { code: item.code } : { name: item.name });
  const url = item.model ? `/api/characters/${target.character}/item-icons/${item.model}?${query}` : "";
  const readiness = useQuery({
    queryKey: ["native-item-icon", url],
    queryFn: async ({ signal }) => {
      const response = await fetch(url, { signal });
      await response.body?.cancel();
      return response.status;
    },
    enabled: canFetch && !!url && failed === url && !!session.data?.native_asset_discovery,
    refetchInterval: ({ state }) => state.data === 202 && state.dataUpdateCount < 26 ? 3000 : false,
    meta: { characterAccess: true },
    retry: false,
  });
  if (!canFetch || !url || failed === `${url}#retry` || (failed === url && readiness.data !== 200)) {
    if (!fallback) return null;
    const initials = item.name.trim().split(/\s+/).slice(0, 2).map((part) => part[0] ?? "").join("").toUpperCase() || "?";
    return <span className="sro-slot-glyph" aria-hidden="true">{initials}</span>;
  }
  return <img className="item-icon" data-seal={item.facts?.rare || undefined}
    src={url} alt="" width={size} height={size}
    loading="lazy" decoding="async" onError={() => setFailed(readiness.data === 200 ? `${url}#retry` : url)} />;
}

export function ItemCard({
  item,
  label,
  target,
  children,
  triggerClassName,
  ariaLabel,
  onContextMenu,
  footer,
}: {
  item: CardItem;
  label?: string;
  target?: CardTarget;
  children?: ReactNode;
  triggerClassName?: string;
  ariaLabel?: string;
  onContextMenu?: MouseEventHandler<HTMLButtonElement>;
  footer?: ReactNode;
}) {
  const [picture, setPicture] = useState(false);
  const t = useCopy(inventoryCopy);
  const itemCategory = useCopy(historyItemCopy);
  const statLabel = useCopy(equipmentStatCopy);
  const locale = useLocale();
  const name = pictureItemName(item, locale);
  const enhancedName = item.plus ? `${name} (+${item.plus.toLocaleString(locale)})` : name;
  const rarity = item.facts?.rare;
  const rare = rarity === true || item.rare === true;
  const baseStats = equipmentStatKeys.flatMap((key) => {
    const bounds = item.facts?.base_stats?.[key];
    return bounds ? [{ key, display: equipmentRange(key, bounds, locale) }] : [];
  });
  const details: Detail[] = [
    [t("quantity"), item.quantity],
    [t("maxStack"), item.facts?.max_stack],
    [t("goldPerItem"), unitPrice(item, locale)],
    [t("totalGold"), stackPrice(item, locale)],
    [t("cashItem"), item.facts?.cash_item == null ? null : t(item.facts.cash_item ? "yes" : "no")],
    [t("drop"), item.rare == null ? null : t(item.rare ? "rare" : "standard")],
    [t("model"), item.model?.toString()],
  ];
  return (
    <Popover.Root
      onOpenChange={(open) => {
        if (!open) setPicture(false);
      }}
    >
      <Popover.Trigger
        className={triggerClassName ?? "item-name"}
        data-rare={rare || undefined}
        aria-label={ariaLabel}
        onContextMenu={onContextMenu}
        openOnHover
        delay={180}
        closeDelay={140}
      >
        {children ?? <>
          {target && item.model != null && <ItemIcon item={item} target={target} />}
          {label ?? name}
        </>}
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
            <Popover.Title className="item-card-heading">
              {target && <ItemIcon item={item} target={target} />}
              <span>{enhancedName}</span>
            </Popover.Title>
            <ItemDetails rows={[
              [t("rarity"), rarity == null ? null : t(rarity ? "rare" : "standard")],
              [t("type"), item.category && itemCategory(item.category)],
              [t("itemLevel"), item.facts?.level],
              [t("durability"), item.durability],
            ]} />
            {baseStats.length > 0 && <section className="item-card-section" aria-label={t("baseEquipmentStats")}>
              <h3>{t("baseEquipmentStats")}</h3>
              <ItemDetails rows={baseStats.map(({ key, display }) => [statLabel(key), display])} />
            </section>}
            {(item.blue_options != null || !!item.blue_attributes?.length) && (
              <section className="item-card-section" aria-label={t("blueOptions")}>
                <h3>{t("blueOptions")} {item.blue_options?.toLocaleString(locale)}</h3>
                {!!item.blue_attributes?.length && <ul className="item-blue-attributes">
                  {item.blue_attributes.map((attribute, index) => (
                    <li key={`${attribute.id}-${index}`}>{attribute.label}</li>
                  ))}
                </ul>}
              </section>
            )}
            <ItemDetails rows={details} />
            {footer}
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
