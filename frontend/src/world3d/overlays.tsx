import { useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { X } from "lucide-react";
import { api, type CharacterDetails, type Item } from "../lib/api";
import { containerCopy, inventoryCopy } from "../lib/inventory-copy";
import { useCopy, useLocale } from "../lib/locale";
import { RequestErrorText } from "../request-error-text";
import type { World3dAssetManager } from "./asset-manager";
import { EquipmentPreview3d } from "./equipment-preview";
import type { CatalogDefaults3d, EquipmentPiece3d } from "./types";
import { viewerInventoryCopy } from "./viewer-copy";

interface ContainerContents {
  size?: number | null;
  items?: Item[] | null;
  gold?: number | null;
  observed?: boolean;
}

interface ContainerEntry {
  at?: number;
  changed_at?: number;
  contents?: ContainerContents | null;
}

interface ContainersResponse {
  containers: Record<string, ContainerEntry | null | undefined>;
}

const LEFT_EQUIP_SLOTS = [
  { slot: 0, skinKey: "slot_head" },
  { slot: 1, skinKey: "slot_chest" },
  { slot: 2, skinKey: "slot_legs" },
  { slot: 9, skinKey: "slot_earring" },
  { slot: 11, skinKey: "slot_l_ring" },
] as const;

const RIGHT_EQUIP_SLOTS = [
  { slot: 6, skinKey: "slot_weapon" },
  { slot: 7, skinKey: "slot_shield" },
  { slot: 3, skinKey: "slot_shoulders" },
  { slot: 4, skinKey: "slot_hands" },
  { slot: 5, skinKey: "slot_feet" },
  { slot: 10, skinKey: "slot_necklace" },
  { slot: 12, skinKey: "slot_r_ring" },
] as const;

function isRareItem(item?: Item | null): boolean {
  if (!item) return false;
  return Boolean(item.facts?.seal_grade || item.facts?.rare || (item.code ?? "").includes("RARE"));
}

/** Resolve authentic Silkroad .ddj item icons in one batch via World3dAssetManager catalogs. */
function useNativeItemIcons(
  items: Item[],
  assetManager?: World3dAssetManager | null,
): { icons: Record<number, string>; resolved: boolean } {
  const [icons, setIcons] = useState<Record<number, string>>({});
  const [resolved, setResolved] = useState(false);

  const modelsKey = useMemo(() => {
    const uniq = new Set<number>();
    for (const it of items) {
      if (typeof it.model === "number" && it.model > 0) uniq.add(it.model);
    }
    return [...uniq].sort((a, b) => a - b).join(",");
  }, [items]);

  useEffect(() => {
    let alive = true;
    if (!assetManager || assetManager.source === "procedural" || !modelsKey) {
      setIcons({});
      setResolved(true);
      return;
    }
    setResolved(false);
    const models = modelsKey.split(",").map(Number);
    void (async () => {
      const cats = await Promise.all(models.map(async (m) => [m, await assetManager.loadItemCatalog(m)] as const));
      if (!alive) return;
      const texKeys: string[] = [];
      const modelToKey = new Map<number, string>();
      for (const [m, cat] of cats) {
        if (cat?.icon) {
          modelToKey.set(m, cat.icon);
          texKeys.push(cat.icon);
        }
      }
      const urls = texKeys.length > 0 ? await assetManager.ensureTexturesAvailable(texKeys) : {};
      if (!alive) return;
      const out: Record<number, string> = {};
      for (const [m, key] of modelToKey) {
        if (urls[key]) out[m] = urls[key];
      }
      setIcons(out);
      setResolved(true);
    })();
    return () => {
      alive = false;
    };
  }, [assetManager, modelsKey]);

  return { icons, resolved };
}

function NativeEquipSlot({
  characterId,
  item,
  backdropUrl,
  iconUrl,
  allowApiIconFallback,
  large = false,
}: {
  characterId: number;
  item?: Item | null;
  backdropUrl?: string | null;
  iconUrl?: string | null;
  allowApiIconFallback: boolean;
  large?: boolean;
}) {
  const [imgFailed, setImgFailed] = useState(false);
  const model = item?.model;
  const fallbackSrc =
    allowApiIconFallback && typeof model === "number" && model > 0
      ? `/api/characters/${characterId}/item-icons/${model}`
      : null;
  const iconSrc = iconUrl ?? fallbackSrc;

  useEffect(() => {
    setImgFailed(false);
  }, [iconSrc]);

  const isRare = isRareItem(item);
  const title = item
    ? `${item.name}${typeof item.plus === "number" && item.plus > 0 ? ` (+${item.plus})` : ""}`
    : undefined;

  return (
    <div
      className={large ? "world3d-sro-equip-slot world3d-sro-equip-slot-lg" : "world3d-sro-equip-slot"}
      data-rare={isRare || undefined}
      title={title}
      style={backdropUrl ? { backgroundImage: `url("${backdropUrl}")` } : undefined}
    >
      {item && (
        <>
          {iconSrc && !imgFailed ? (
            <img
              src={iconSrc}
              alt={item.name}
              className="world3d-sro-equip-icon"
              onError={() => setImgFailed(true)}
            />
          ) : (
            <span className="world3d-sro-equip-abbr">{item.name.slice(0, 2)}</span>
          )}
          {typeof item.plus === "number" && item.plus > 0 && (
            <span className="world3d-sro-equip-plus">+{item.plus}</span>
          )}
        </>
      )}
    </div>
  );
}

function NativeBagGrid({
  characterId,
  items,
  capacity,
  slotOffset,
  columns,
  pageSize,
  icons,
  allowApiIconFallback,
}: {
  characterId: number;
  items: Item[];
  capacity: number;
  slotOffset: number;
  columns: number;
  pageSize: number;
  icons: Record<number, string>;
  allowApiIconFallback: boolean;
}) {
  const t = useCopy(viewerInventoryCopy);
  const totalPages = Math.max(1, Math.ceil(capacity / pageSize));
  const [page, setPage] = useState(0);
  const safePage = Math.min(page, totalPages - 1);

  const bySlot = useMemo(() => {
    const map = new Map<number, Item>();
    for (const item of items) {
      map.set(item.slot, item);
    }
    return map;
  }, [items]);

  const startIndex = safePage * pageSize;
  const cells = Array.from({ length: pageSize }, (_, idx) => {
    const absIdx = startIndex + idx;
    const unlocked = absIdx < capacity;
    const item = unlocked ? bySlot.get(slotOffset + absIdx) ?? null : null;
    return { absIdx, unlocked, item };
  });

  return (
    <div className="world3d-sro-bag-inner">
      {totalPages > 1 && (
        <div className="world3d-sro-bag-pages" role="tablist">
          {Array.from({ length: totalPages }, (_, idx) => (
            <button
              key={idx}
              type="button"
              role="tab"
              className="world3d-sro-bag-page-btn"
              aria-selected={safePage === idx}
              data-selected={safePage === idx || undefined}
              onClick={() => setPage(idx)}
            >
              {t("pageLabel", { page: String(idx + 1) })}
            </button>
          ))}
        </div>
      )}
      <div
        className="world3d-sro-bag-grid"
        style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}
      >
        {cells.map(({ absIdx, unlocked, item }) => {
          const model = item?.model;
          const nativeSrc = typeof model === "number" ? icons[model] ?? null : null;
          const iconSrc =
            nativeSrc ??
            (allowApiIconFallback && typeof model === "number" && model > 0
              ? `/api/characters/${characterId}/item-icons/${model}`
              : null);
          const rare = isRareItem(item);
          const qty = item?.quantity ?? 1;
          const title = item
            ? `${item.name}${typeof item.plus === "number" && item.plus > 0 ? ` (+${item.plus})` : ""}${qty > 1 ? ` ×${qty}` : ""}`
            : undefined;
          return (
            <div
              key={absIdx}
              className="world3d-sro-bag-cell"
              data-locked={!unlocked || undefined}
              data-filled={Boolean(item) || undefined}
              data-rare={rare || undefined}
              title={title}
            >
              {item && (
                <>
                  {iconSrc ? (
                    <img src={iconSrc} alt={item.name} className="world3d-sro-bag-icon" />
                  ) : (
                    <span className="world3d-sro-equip-abbr">{item.name.slice(0, 2)}</span>
                  )}
                  {typeof item.plus === "number" && item.plus > 0 && (
                    <span className="world3d-sro-bag-plus">+{item.plus}</span>
                  )}
                  {qty > 1 && <span className="world3d-sro-bag-qty">{qty}</span>}
                </>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

export function CharacterInventoryOverlay({
  characterId,
  characterName,
  assetManager,
  characterModel,
  characterRace,
  characterGender,
  sceneEquipment,
  onClose,
}: {
  characterId: number;
  characterName: string;
  assetManager?: World3dAssetManager | null;
  characterModel?: number | null;
  characterRace?: string;
  characterGender?: string;
  sceneEquipment?: EquipmentPiece3d[] | null;
  onClose: () => void;
}) {
  const t = useCopy(viewerInventoryCopy);
  const inventory = useCopy(inventoryCopy);
  const locale = useLocale();
  const [equipTab, setEquipTab] = useState<"equipment" | "avatar" | "job">("equipment");
  const [uiSkins, setUiSkins] = useState<Record<string, string>>({});
  const [uiDefaults, setUiDefaults] = useState<CatalogDefaults3d["ui"] | null>(null);

  useEffect(() => {
    let alive = true;
    if (!assetManager || assetManager.source === "procedural") return;
    void (async () => {
      const defs = await assetManager.loadDefaults();
      if (!alive || !defs?.ui) return;
      setUiDefaults(defs.ui);
      const keys = [
        ...Object.values(defs.ui.inventory ?? {}),
        ...Object.values(defs.ui.equipment ?? {}),
      ].filter((v): v is string => typeof v === "string");
      const resolved = await assetManager.ensureTexturesAvailable(keys);
      if (alive) setUiSkins(resolved);
    })();
    return () => {
      alive = false;
    };
  }, [assetManager]);

  const charQuery = useQuery({
    meta: { characterAccess: true },
    queryKey: ["character", String(characterId)],
    queryFn: ({ signal }) => api<CharacterDetails>(`/api/characters/${characterId}`, { signal }),
    refetchInterval: 10000,
  });
  const containersQuery = useQuery({
    meta: { characterAccess: true },
    queryKey: ["containers", String(characterId)],
    queryFn: ({ signal }) => api<ContainersResponse>(`/api/characters/${characterId}/containers`, { signal }),
    refetchInterval: 10000,
  });

  const bagItems = charQuery.data?.character.inventory ?? [];
  const rawInvSize = charQuery.data?.character.inventory_size;
  const maxSlot = bagItems.reduce((acc, item) => Math.max(acc, item.slot - 12), 0);
  const bagCapacity = Math.max(
    32,
    typeof rawInvSize === "number" && rawInvSize > 0 ? rawInvSize : 32,
    maxSlot,
  );
  const wornItems = containersQuery.data?.containers?.equipment?.contents?.items ?? [];
  const jobEquipment = containersQuery.data?.containers?.job_equipment?.contents?.items ?? [];
  const avatarItems = containersQuery.data?.containers?.avatar?.contents?.items ?? [];
  const gold = charQuery.data?.character.gold;

  const activeEquipList =
    equipTab === "avatar" ? avatarItems : equipTab === "job" ? jobEquipment : wornItems;
  const itemBySlot = new Map<number, Item>();
  for (const item of activeEquipList) {
    itemBySlot.set(item.slot, item);
  }

  const allOverlayItems = useMemo(
    () => [...bagItems, ...activeEquipList],
    [bagItems, activeEquipList],
  );
  const isProcedural = !assetManager || assetManager.source === "procedural";
  const { icons: nativeIcons } = useNativeItemIcons(allOverlayItems, assetManager);

  const eqSkin = (k: string) => {
    const p = uiDefaults?.equipment?.[k];
    return p ? uiSkins[p] ?? null : null;
  };
  const invSkin = (k: string) => {
    const p = uiDefaults?.inventory?.[k];
    return p ? uiSkins[p] ?? null : null;
  };

  const isPending = charQuery.isPending && containersQuery.isPending;
  const error = charQuery.error ?? containersQuery.error;
  const closeImg = invSkin("close");
  const goldImg = invSkin("gold_icon");

  return (
    <aside className="world3d-sro-window world3d-sro-inv-window" aria-label={t("characterInventory")}>
      <div className="world3d-sro-win-head">
        <strong className="world3d-sro-win-title">{t("inventoryTitle", { name: characterName })}</strong>
        <span className="world3d-sro-win-shortcut">{t("shortcut")}</span>
        <button type="button" className="world3d-sro-win-close" aria-label={t("closeInventory")} onClick={onClose}>
          {closeImg ? <img src={closeImg} alt="" aria-hidden="true" /> : <X size={14} />}
        </button>
      </div>

      <div className="world3d-sro-inv-body">
        {isPending ? (
          <p className="world3d-sro-win-status" role="status">{inventory("loadingInventory")}</p>
        ) : error ? (
          <p className="world3d-sro-win-status" role="alert"><RequestErrorText error={error} /></p>
        ) : (
          <div className="world3d-sro-inv-split">
            {/* Left Pane: Native 1:1 Silkroad 4x8 Paged Bag + Gold Footer (matches real client I window!) */}
            <div className="world3d-sro-bag-pane">
              <NativeBagGrid
                characterId={characterId}
                items={bagItems}
                capacity={bagCapacity}
                slotOffset={13}
                columns={4}
                pageSize={32}
                icons={nativeIcons}
                allowApiIconFallback={isProcedural}
              />
              <div className="world3d-sro-gold-bar">
                {goldImg && <img src={goldImg} alt="" className="world3d-sro-gold-icon" aria-hidden="true" />}
                <span className="world3d-sro-gold-val">
                  {typeof gold === "number" ? gold.toLocaleString(locale) : "—"}
                </span>
              </div>
            </div>

            {/* Right Pane: Native 1:1 Silkroad Equipment Paperdoll + Live 3D Character Preview */}
            <div className="world3d-sro-equip-pane">
              <div className="world3d-sro-equip-tabs" role="tablist">
                <button
                  type="button"
                  role="tab"
                  aria-selected={equipTab === "equipment"}
                  data-selected={equipTab === "equipment" || undefined}
                  onClick={() => setEquipTab("equipment")}
                >
                  {t("equipmentTab")}
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={equipTab === "avatar"}
                  data-selected={equipTab === "avatar" || undefined}
                  onClick={() => setEquipTab("avatar")}
                >
                  {t("avatarTab")}
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={equipTab === "job"}
                  data-selected={equipTab === "job" || undefined}
                  onClick={() => setEquipTab("job")}
                >
                  {t("jobTab")}
                </button>
              </div>

              <div className="world3d-sro-paperdoll-top">
                <NativeEquipSlot
                  characterId={characterId}
                  item={itemBySlot.get(6)}
                  backdropUrl={eqSkin("slot_weapon")}
                  iconUrl={typeof itemBySlot.get(6)?.model === "number" ? nativeIcons[itemBySlot.get(6)!.model!] : null}
                  allowApiIconFallback={isProcedural}
                  large
                />
                <NativeEquipSlot
                  characterId={characterId}
                  item={itemBySlot.get(7)}
                  backdropUrl={eqSkin("slot_shield")}
                  iconUrl={typeof itemBySlot.get(7)?.model === "number" ? nativeIcons[itemBySlot.get(7)!.model!] : null}
                  allowApiIconFallback={isProcedural}
                  large
                />
              </div>

              <div className="world3d-sro-paperdoll-grid">
                <div className="world3d-sro-equip-col">
                  {LEFT_EQUIP_SLOTS.map((s) => {
                    const it = itemBySlot.get(s.slot);
                    return (
                      <NativeEquipSlot
                        key={s.slot}
                        characterId={characterId}
                        item={it}
                        backdropUrl={eqSkin(s.skinKey)}
                        iconUrl={typeof it?.model === "number" ? nativeIcons[it.model] : null}
                        allowApiIconFallback={isProcedural}
                      />
                    );
                  })}
                </div>

                <EquipmentPreview3d
                  assetManager={assetManager}
                  model={characterModel}
                  race={characterRace}
                  gender={characterGender}
                  equipment={sceneEquipment}
                  rotateIcons={{
                    left: eqSkin("rotate_left") ?? undefined,
                    right: eqSkin("rotate_right") ?? undefined,
                    reset: eqSkin("rotate_reset") ?? undefined,
                  }}
                />

                <div className="world3d-sro-equip-col">
                  {RIGHT_EQUIP_SLOTS.filter((s) => s.slot !== 6 && s.slot !== 7).map((s) => {
                    const it = itemBySlot.get(s.slot);
                    return (
                      <NativeEquipSlot
                        key={s.slot}
                        characterId={characterId}
                        item={it}
                        backdropUrl={eqSkin(s.skinKey)}
                        iconUrl={typeof it?.model === "number" ? nativeIcons[it.model] : null}
                        allowApiIconFallback={isProcedural}
                      />
                    );
                  })}
                </div>
              </div>
            </div>
          </div>
        )}
      </div>
    </aside>
  );
}

export function PetInventoryOverlay({
  characterId,
  characterName,
  assetManager,
  onClose,
}: {
  characterId: number;
  characterName: string;
  assetManager?: World3dAssetManager | null;
  onClose: () => void;
}) {
  const t = useCopy(viewerInventoryCopy);
  const container = useCopy(containerCopy);
  const [closeImg, setCloseImg] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    if (!assetManager || assetManager.source === "procedural") return;
    void assetManager.loadDefaults().then((defs) => {
      const k = defs?.ui?.inventory?.close;
      if (!alive || !k) return;
      void assetManager.ensureTextureAvailable(k).then((url) => {
        if (alive && url) setCloseImg(url);
      });
    });
    return () => {
      alive = false;
    };
  }, [assetManager]);

  const query = useQuery({
    meta: { characterAccess: true },
    queryKey: ["containers", String(characterId)],
    queryFn: ({ signal }) => api<ContainersResponse>(`/api/characters/${characterId}/containers`, { signal }),
    refetchInterval: 10000,
  });

  const petContents = query.data?.containers?.pickup_pet?.contents ?? null;
  const transportContents = query.data?.containers?.transport?.contents ?? null;
  const activeBag = petContents ?? transportContents;
  const items = activeBag?.items ?? [];
  const capacity = Math.max(28, activeBag?.size ?? 28);
  const isProcedural = !assetManager || assetManager.source === "procedural";
  const { icons: nativeIcons } = useNativeItemIcons(items, assetManager);

  return (
    <aside className="world3d-sro-window world3d-sro-pet-window" aria-label={t("petInventory")}>
      <div className="world3d-sro-win-head">
        <strong className="world3d-sro-win-title">{t("petTitle", { name: characterName })}</strong>
        <span className="world3d-sro-win-shortcut">
          {petContents ? container("pickup_pet") : transportContents ? container("transport") : t("noSummonedBag")}
        </span>
        <button type="button" className="world3d-sro-win-close" aria-label={t("closePet")} onClick={onClose}>
          {closeImg ? <img src={closeImg} alt="" aria-hidden="true" /> : <X size={14} />}
        </button>
      </div>
      <div className="world3d-sro-inv-body">
        {query.isPending ? (
          <p className="world3d-sro-win-status" role="status">{t("loadingPet")}</p>
        ) : query.isError ? (
          <p className="world3d-sro-win-status" role="alert"><RequestErrorText error={query.error} /></p>
        ) : !activeBag ? (
          <p className="world3d-sro-win-status">{t("noPet")}</p>
        ) : (
          <NativeBagGrid
            characterId={characterId}
            items={items}
            capacity={capacity}
            slotOffset={0}
            columns={4}
            pageSize={28}
            icons={nativeIcons}
            allowApiIconFallback={isProcedural}
          />
        )}
      </div>
    </aside>
  );
}
