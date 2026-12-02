import { Popover } from "@base-ui/react/popover";
import { useQuery } from "@tanstack/react-query";
import { Share2, X } from "lucide-react";
import { lazy, Suspense, useState, type CSSProperties, type MouseEventHandler, type ReactNode } from "react";
const ItemPicture = lazy(() => import("./item-picture"));
import type { ItemCategory } from "./lib/item-categories";
import type { BlueAttribute, ItemFacts } from "./lib/api";
import { equipmentRange, equipmentStatCopy, equipmentStatKeys, formattedEquipmentInstance, type EquipmentRanges, type EquipmentRolls } from "./lib/equipment-stats";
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
  stat_rolls?: EquipmentRolls;
  stat_values?: EquipmentRanges;
  facts?: ItemFacts;
};
export type CardTarget = { character: number; source: string; index: number };

type Line = [string, string | number | null | undefined, string?];

function TipLines({ rows, className }: { rows: Line[]; className?: string }) {
  const locale = useLocale();
  const visible = rows.filter(([, value]) => value != null);
  if (!visible.length) return null;
  return (
    <div className={className}>
      {visible.map(([label, value, key]) => (
        <div key={key ?? label} className="item-tip-line">
          {label}: {typeof value === "number" ? value.toLocaleString(locale) : value}
        </div>
      ))}
    </div>
  );
}

export function ItemIcon({
  item,
  character,
  size = 24,
  fallback = false,
}: {
  item: CardItem;
  character: number;
  size?: number;
  fallback?: boolean;
}) {
  const session = useSession(false);
  const [failed, setFailed] = useState<string>();
  const rare = item.facts?.rare === true || item.rare === true;
  const canFetch = Boolean(session.data?.item_art && item.model && (item.code || item.name_known !== false));
  const query = new URLSearchParams(item.code ? { code: item.code } : { name: item.name });
  const url = item.model ? `/api/characters/${character}/item-icons/${item.model}?${query}` : "";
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
  const frameStyle = { "--icon-size": `${size}px` } as CSSProperties;
  if (!canFetch || !url || failed === `${url}#retry` || (failed === url && readiness.data !== 200)) {
    if (!fallback) return null;
    const initials = item.name.trim().split(/\s+/).slice(0, 2).map((part) => part[0] ?? "").join("").toUpperCase() || "?";
    return (
      <span className="sro-icon-frame sro-icon-fallback" data-rare={rare || undefined} style={frameStyle}>
        <span className="sro-slot-glyph" aria-hidden="true">{initials}</span>
        {rare && <span className="sro-sox-edge" aria-hidden="true" />}
        {rare && <span className="sro-sox-sheen" aria-hidden="true" />}
      </span>
    );
  }
  return (
    <span className="sro-icon-frame" data-rare={rare || undefined} style={frameStyle}>
      <img
        className="item-icon"
        data-seal={rare || undefined}
        src={url}
        alt=""
        width={size}
        height={size}
        loading="lazy"
        decoding="async"
        onError={() => setFailed(readiness.data === 200 ? `${url}#retry` : url)}
      />
      {rare && <span className="sro-sox-edge" aria-hidden="true" />}
      {rare && <span className="sro-sox-sheen" aria-hidden="true" />}
    </span>
  );
}

export function ItemCard({
  item,
  label,
  target,
  artCharacter,
  publicIconUrl,
  children,
  triggerClassName,
  ariaLabel,
  onContextMenu,
  footer,
  iconSize = 24,
}: {
  item: CardItem;
  label?: string;
  target?: CardTarget;
  artCharacter?: number;
  publicIconUrl?: string;
  children?: ReactNode;
  triggerClassName?: string;
  ariaLabel?: string;
  onContextMenu?: MouseEventHandler<HTMLButtonElement>;
  footer?: ReactNode;
  iconSize?: number;
}) {
  const character = target?.character ?? artCharacter;
  const selection = JSON.stringify([character, target?.source, target?.index, publicIconUrl,
    item.model ?? item.code ?? (item.name_known === false ? null : item.name)]);
  const [view, setView] = useState({ selection, open: false, picture: false });
  const [failedPublicIcon, setFailedPublicIcon] = useState<string>();
  const open = view.selection === selection && view.open;
  const picture = open && view.picture;
  if (view.selection !== selection) setView({ selection, open: false, picture: false });
  const t = useCopy(inventoryCopy);
  const itemCategory = useCopy(historyItemCopy);
  const statLabel = useCopy(equipmentStatCopy);
  const locale = useLocale();
  const name = pictureItemName(item, locale);
  const enhancedName = item.plus ? `${name} (+${item.plus.toLocaleString(locale)})` : name;
  const rarity = item.facts?.rare;
  const rare = rarity === true || item.rare === true;
  const hasBlue = (item.blue_attributes?.length ?? 0) > 0 || (item.blue_options != null && item.blue_options > 0);
  const titleTone = rare ? "rare" : hasBlue ? "blue" : "normal";

  function publicIcon(size: number) {
    if (!publicIconUrl || failedPublicIcon === publicIconUrl) return null;
    return <img className="item-icon" src={publicIconUrl} alt="" width={size} height={size}
      loading="lazy" decoding="async" onError={() => setFailedPublicIcon(publicIconUrl)} />;
  }

  const baseStats = equipmentStatKeys.flatMap((key) => {
    const bounds = item.facts?.base_stats?.[key];
    return bounds && !item.stat_values?.[key] ? [{ key, display: equipmentRange(key, bounds, locale) }] : [];
  });
  const rollRows: Line[] = formattedEquipmentInstance(item.stat_rolls, item.stat_values, locale)
    .map(({ key, value }) => [statLabel(key), value]);

  const quantityLine =
    item.quantity != null && item.facts?.max_stack != null && item.facts.max_stack > 1
      ? `${item.quantity.toLocaleString(locale)} / ${item.facts.max_stack.toLocaleString(locale)}`
      : item.quantity;

  const requirements = item.facts?.requirements;
  const hasRequiredLevel = requirements?.level != null || !!requirements?.masteries?.length;
  const metaRows: Line[] = [
    [t("type"), item.category && itemCategory(item.category)],
    [t("itemDegree"), item.facts?.degree],
    [t("itemRace"), requirements?.race && t(requirements.race === "chinese" ? "itemChinese" : "itemEuropean")],
    [t("itemGender"), requirements?.gender && t(requirements.gender === "female" ? "itemFemale" : "itemMale")],
    [t("itemRequiredLevel"), requirements?.level],
    ...(requirements?.masteries ?? []).map(({ id, name, level }): Line =>
      [t("itemRequiredMastery"), `${name} · ${level.toLocaleString(locale)}`, `mastery-${id}`]),
    [t("itemLevel"), hasRequiredLevel ? null : item.facts?.level],
    [t("quantity"), quantityLine],
    [t("maxStack"), item.quantity == null ? item.facts?.max_stack : null],
    [t("cashItem"), item.facts?.cash_item == null ? null : t(item.facts.cash_item ? "yes" : "no")],
    [t("drop"), item.rare != null && rarity == null && !item.rare ? t("standard") : null],
  ];

  const statRows: Line[] = [
    ...baseStats.map(({ key, display }): Line => [statLabel(key), display]),
    [t("durability"), item.durability],
  ];

  const priceRows: Line[] = [
    [t("goldPerItem"), unitPrice(item, locale)],
    [t("totalGold"), stackPrice(item, locale)],
  ];

  const hasFooterContent = Boolean(item.model != null || footer || target);

  return (
    <Popover.Root
      open={open}
      onOpenChange={(nextOpen) => setView({ selection, open: nextOpen, picture: nextOpen && picture })}
    >
      <Popover.Trigger
        className={triggerClassName ?? "item-name"}
        data-rare={rare || undefined}
        aria-label={ariaLabel}
        onContextMenu={onContextMenu}
        openOnHover
        delay={110}
        closeDelay={120}
      >
        {children ?? <>
          {character !== undefined && item.model != null ? <ItemIcon item={item} character={character} size={iconSize} />
            : publicIcon(iconSize)}
          <span className="item-name-text">{label ?? name}</span>
        </>}
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner
          className="item-card-position"
          side="right"
          align="start"
          sideOffset={8}
          collisionPadding={10}
        >
          <Popover.Popup className="item-card" lang={locale} data-rare={rare || undefined}>
            <div className="item-tip-header">
              {character !== undefined ? <ItemIcon item={item} character={character} size={36} fallback /> : publicIcon(36)}
              <Popover.Title className="item-card-heading" data-tone={titleTone}>
                {enhancedName}
              </Popover.Title>
            </div>
            {rare && <div className="item-tip-rare">{item.facts?.seal_grade ?? t("rare")}</div>}
            <TipLines rows={metaRows} className="item-tip-meta" />
            <TipLines rows={statRows} className="item-tip-stats" />
            {!!rollRows.length && <div className="item-tip-stats">
              <strong>{t(item.stat_values ? "equipmentValues" : "rolledStats")}</strong>
              <TipLines rows={rollRows} />
            </div>}
            <TipLines rows={priceRows} className="item-tip-prices" />
            {(item.blue_options != null || !!item.blue_attributes?.length) && (
              <div
                className={hasBlue ? "item-tip-blues" : "item-tip-blues item-tip-blues-none"}
                aria-label={t("blueOptions")}
              >
                {item.blue_options != null && item.blue_options !== item.blue_attributes?.length && (
                  <div>
                    {t("blueOptions")}: {item.blue_options.toLocaleString(locale)}
                  </div>
                )}
                {item.blue_attributes?.map((attribute, index) => (
                  <div key={`${attribute.id}-${index}`}>{attribute.label}</div>
                ))}
              </div>
            )}
            {hasFooterContent && (
              <div className="item-tip-footer">
                {item.model != null ? (
                  <span className="item-tip-model">
                    {t("model")} #{item.model}
                  </span>
                ) : (
                  <span />
                )}
                <div className="item-tip-actions">
                  {footer}
                  {target && (
                    <button
                      type="button"
                      className="item-tip-action"
                      aria-expanded={picture}
                      onClick={() => setView({ selection, open: true, picture: !picture })}
                    >
                      <Share2 aria-hidden="true" />
                      <span>{t("itemPicture")}</span>
                    </button>
                  )}
                  <Popover.Close
                    className="item-tip-action item-tip-close-icon"
                    aria-label={t("close")}
                    title={t("close")}
                  >
                    <X aria-hidden="true" />
                  </Popover.Close>
                </div>
              </div>
            )}
            {!hasFooterContent && (
              <div className="item-tip-footer">
                <span />
                <div className="item-tip-actions">
                  <Popover.Close
                    className="item-tip-action item-tip-close-icon"
                    aria-label={t("close")}
                    title={t("close")}
                  >
                    <X aria-hidden="true" />
                  </Popover.Close>
                </div>
              </div>
            )}
            {target && picture && (
              <Suspense fallback={<p role="status">{t("openingPicture")}</p>}>
                <ItemPicture item={item} target={target} />
              </Suspense>
            )}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
