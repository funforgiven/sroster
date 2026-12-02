import { Popover } from "@base-ui/react/popover";
import { useQuery } from "@tanstack/react-query";
import { Share2, X } from "lucide-react";
import { lazy, Suspense, useCallback, useEffect, useState, type CSSProperties, type MouseEventHandler, type ReactNode } from "react";
import { api, ApiError } from "./lib/api";
import { equipmentSlotItemLabel } from "./lib/equipment-slot-copy";
import { equipmentRange, equipmentStatCopy, equipmentStatKeys, formattedEquipmentInstance } from "./lib/equipment-stats";
import { historyItemCopy } from "./lib/history-copy";
import { inventoryCopy } from "./lib/inventory-copy";
import { itemExpiryLines, sameCardModel, type CardDetails, type CardItem, type CardTarget } from "./lib/item-card";
import { pictureItemName } from "./lib/item-picture-copy";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { stackPrice, unitPrice } from "./lib/stall-price";
import { RequestErrorText } from "./request-error-text";

export type { CardItem, CardTarget } from "./lib/item-card";

const ItemPicture = lazy(() => import("./item-picture"));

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

function ItemExpiry({ expiresAt }: { expiresAt: number }) {
  const locale = useLocale();
  const [, tick] = useState(0);
  const now = Math.floor(Date.now() / 1000);
  useEffect(() => {
    const remaining = expiresAt - now;
    if (remaining <= 0) return;
    const delay = remaining <= 60 ? 1 : Math.min(60, remaining - 60);
    const timer = window.setTimeout(() => tick((count) => count + 1), delay * 1000);
    return () => window.clearTimeout(timer);
  }, [expiresAt, now]);
  return <div className="item-tip-meta">
    {itemExpiryLines(expiresAt, now, locale).map((line) => <div key={line} className="item-tip-line">{line}</div>)}
  </div>;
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
  publicIconIdentity,
  slotLabel,
  onContextMenu,
  footer,
  iconSize = 24,
}: {
  item: CardItem;
  label?: string;
  target?: CardTarget;
  artCharacter?: number;
  publicIconUrl?: string;
  publicIconIdentity?: string;
  slotLabel?: string;
  onContextMenu?: MouseEventHandler<HTMLButtonElement>;
  footer?: ReactNode;
  iconSize?: number;
}) {
  const character = target?.character ?? artCharacter;
  const selection = JSON.stringify([character, target?.source, target?.index, publicIconIdentity ?? publicIconUrl]);
  const [view, setView] = useState<{ selection: string; item: CardItem; picture: boolean } | null>(null);
  const [failedPublicIcon, setFailedPublicIcon] = useState<string>();
  const open = view?.selection === selection && sameCardModel(view.item, item);
  if (view && !open) setView(null);
  const close = useCallback(() => setView(null), []);
  const togglePicture = () => setView((previous) => previous && { ...previous, picture: !previous.picture });
  const locale = useLocale();
  const name = pictureItemName(item, locale);
  const rare = item.facts?.rare === true || item.rare === true;

  function publicIcon(size: number) {
    if (!publicIconUrl || failedPublicIcon === publicIconUrl) return null;
    return <img className="item-icon" src={publicIconUrl} alt="" width={size} height={size}
      loading="lazy" decoding="async" onError={() => setFailedPublicIcon(publicIconUrl)} />;
  }

  function slotIcon() {
    if (character !== undefined) return <ItemIcon item={item} character={character} size={44} fallback />;
    const icon = publicIcon(44);
    const glyph = typeof name === "string" ? Array.from(name.trim())[0] : undefined;
    return <span className="sro-icon-frame">
      {icon ?? <span className="sro-slot-glyph" aria-hidden="true">{glyph ?? "?"}</span>}
    </span>;
  }

  return (
    <Popover.Root
      open={open}
      onOpenChange={(nextOpen) => setView((previous) => nextOpen ? previous ?? { selection, item, picture: false } : null)}
    >
      <Popover.Trigger
        className={slotLabel ? "sro-slot sro-slot-filled" : "item-name"}
        data-rare={rare || undefined}
        aria-label={slotLabel ? equipmentSlotItemLabel(slotLabel, item, locale) : undefined}
        onContextMenu={onContextMenu}
        openOnHover
        delay={110}
        closeDelay={120}
      >
        {slotLabel ? <>
          {slotIcon()}
          {item.plus != null && item.plus > 0 && (
            <span className="sro-slot-plus" aria-hidden="true">+{item.plus.toLocaleString(locale)}</span>
          )}
          {item.quantity != null && item.quantity > 1 && (
            <span className="sro-slot-qty" aria-hidden="true">{item.quantity.toLocaleString(locale)}</span>
          )}
        </> : <>
          {character !== undefined && item.model != null ? <ItemIcon item={item} character={character} size={iconSize} />
            : publicIcon(iconSize)}
          <span className="item-name-text">{label ?? name}</span>
        </>}
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner className="item-card-position" side="right" align="start" sideOffset={8} collisionPadding={10}>
          <Popover.Popup className="item-card" lang={locale}>
            {open && view && (target ? (
              <LiveItemCard target={target} selected={view.item} picture={view.picture} footer={footer}
                close={close} togglePicture={togglePicture} />
            ) : (
              <ItemCardContent item={item} character={character} publicIcon={publicIcon(36)} footer={footer} />
            ))}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

function LiveItemCard({ target, selected, picture, footer, close, togglePicture }: {
  target: CardTarget;
  selected: CardItem;
  picture: boolean;
  footer?: ReactNode;
  close: () => void;
  togglePicture: () => void;
}) {
  const t = useCopy(inventoryCopy);
  const locale = useLocale();
  const path = `/api/characters/${target.character}/cards/${target.source}/${target.index}`;
  const queryKey = ["item-card", path];
  const live = useLiveView({ topic: "item_card", ...target }, queryKey, true, { cacheNull: true });
  const details = useQuery<CardDetails | null>({
    queryKey,
    queryFn: ({ signal }) => api<CardDetails>(path, { signal }),
    meta: { characterAccess: true },
    retry: false,
    gcTime: 0,
    refetchOnWindowFocus: !live,
    refetchInterval: live ? false : 2500,
  });
  const unavailable = details.error instanceof ApiError && [401, 403, 404].includes(details.error.status);
  const replaced = details.data != null && !sameCardModel(selected, details.data.item);
  const closeCard = unavailable || replaced || details.data === null;
  useEffect(() => {
    if (closeCard) close();
  }, [close, closeCard]);

  if (closeCard) return null;
  if (details.error || !details.data) return <>
    <Popover.Title className="item-card-heading">{pictureItemName(selected, locale)}</Popover.Title>
    {details.error ? <p role="alert"><RequestErrorText error={details.error} /></p>
      : <p role="status">{t("loadingItemDetails")}</p>}
    <CloseItemCard />
  </>;

  return (
    <ItemCardContent item={details.data.item} character={target.character} footer={<>
      {footer}
      <button type="button" className="item-tip-action" aria-expanded={picture} onClick={togglePicture}>
        <Share2 aria-hidden="true" />
        <span>{t("itemPicture")}</span>
      </button>
    </>}>
      {picture && <Suspense fallback={<p role="status">{t("openingPicture")}</p>}>
        <ItemPicture details={details.data} path={path} />
      </Suspense>}
    </ItemCardContent>
  );
}

function CloseItemCard() {
  const t = useCopy(inventoryCopy);
  return <Popover.Close className="item-tip-action item-tip-close-icon" aria-label={t("close")} title={t("close")}>
    <X aria-hidden="true" />
  </Popover.Close>;
}

function ItemCardContent({ item, character, publicIcon, footer, children }: {
  item: CardItem;
  character?: number;
  publicIcon?: ReactNode;
  footer?: ReactNode;
  children?: ReactNode;
}) {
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

  return (
    <>
      <div className="item-tip-header">
        {character !== undefined ? <ItemIcon item={item} character={character} size={36} fallback /> : publicIcon}
        <Popover.Title className="item-card-heading" data-tone={titleTone}>{enhancedName}</Popover.Title>
      </div>
      {rare && <div className="item-tip-rare">{item.facts?.seal_grade ?? t("rare")}</div>}
      <TipLines rows={metaRows} className="item-tip-meta" />
      {item.expires_at != null && <ItemExpiry expiresAt={item.expires_at} />}
      <TipLines rows={statRows} className="item-tip-stats" />
      {!!rollRows.length && <div className="item-tip-stats">
        <strong>{t(item.stat_values ? "equipmentValues" : "rolledStats")}</strong>
        <TipLines rows={rollRows} />
      </div>}
      <TipLines rows={priceRows} className="item-tip-prices" />
      {(item.blue_options != null || !!item.blue_attributes?.length) && (
        <div className={hasBlue ? "item-tip-blues" : "item-tip-blues item-tip-blues-none"} aria-label={t("blueOptions")}>
          {item.blue_options != null && item.blue_options !== item.blue_attributes?.length && (
            <div>{t("blueOptions")}: {item.blue_options.toLocaleString(locale)}</div>
          )}
          {item.blue_attributes?.map((attribute, index) => (
            <div key={`${attribute.id}-${index}`}>{attribute.label}</div>
          ))}
        </div>
      )}
      <div className="item-tip-footer">
        {item.model != null ? <span className="item-tip-model">{t("model")} #{item.model}</span> : <span />}
        <div className="item-tip-actions">
          {footer}
          <CloseItemCard />
        </div>
      </div>
      {children}
    </>
  );
}
