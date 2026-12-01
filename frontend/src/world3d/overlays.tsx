import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { X } from "lucide-react";
import { api, type CharacterDetails, type Item } from "../lib/api";
import { equipmentSlotCopy } from "../lib/equipment-slot-copy";
import { containerCopy, inventoryCopy } from "../lib/inventory-copy";
import { useCopy, useLocale } from "../lib/locale";
import { RequestErrorText } from "../request-error-text";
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

const EQUIP_SLOT_LABELS: Partial<Record<number, keyof typeof equipmentSlotCopy>> = {
  0: "head",
  1: "chest",
  2: "shoulders",
  3: "hands",
  4: "legs",
  5: "feet",
  6: "weapon",
  7: "shield",
  9: "earrings",
  10: "necklace",
  11: "leftRing",
  12: "rightRing",
};

export function CharacterInventoryOverlay({
  characterId,
  characterName,
  onClose,
}: {
  characterId: number;
  characterName: string;
  onClose: () => void;
}) {
  const t = useCopy(viewerInventoryCopy);
  const inventory = useCopy(inventoryCopy);
  const slots = useCopy(equipmentSlotCopy);
  const locale = useLocale();
  const [page, setPage] = useState(0);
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
  const pages = Math.max(1, Math.ceil(bagCapacity / 32));
  const safePage = Math.min(page, pages - 1);
  const startSlot = 13 + safePage * 32;
  const bagBySlot = new Map<number, Item>(bagItems.map((item) => [item.slot, item]));
  const wornItems = containersQuery.data?.containers?.equipment?.contents?.items ?? [];

  const isPending = charQuery.isPending && containersQuery.isPending;
  const error = charQuery.error ?? containersQuery.error;

  return (
    <aside className="world3d-overlay-panel" aria-label={t("characterInventory")}>
      <div className="world3d-overlay-head">
        <div>
          <strong>{t("inventoryTitle", { name: characterName })}</strong>
          <small>{t("shortcut")}</small>
        </div>
        <button type="button" className="world3d-icon-btn" aria-label={t("closeInventory")} onClick={onClose}>
          <X size={15} />
        </button>
      </div>
      <div className="world3d-overlay-body">
        {isPending ? (
          <p role="status">{inventory("loadingInventory")}</p>
        ) : error ? (
          <p role="alert"><RequestErrorText error={error} /></p>
        ) : (
          <>
            <div className="world3d-overlay-section">
              <div className="world3d-settings-heading">{t("equipped", { count: wornItems.length.toLocaleString(locale) })}</div>
              {wornItems.length > 0 ? (
                <ul className="world3d-equip-list">
                  {wornItems.map((item) => {
                    const label = EQUIP_SLOT_LABELS[item.slot];
                    return (
                      <li key={item.slot}>
                        <span className="world3d-slot-tag">{label ? slots(label) : `#${item.slot}`}</span>
                        <span className={item.facts?.rare ? "world3d-item-rare" : undefined}>
                          {item.name}
                          {typeof item.plus === "number" && item.plus > 0 ? ` +${item.plus}` : ""}
                        </span>
                      </li>
                    );
                  })}
                </ul>
              ) : (
                <p className="muted">{inventory("noEquipment")}</p>
              )}
            </div>

            <div className="world3d-overlay-section">
              <div className="world3d-overlay-bag-head">
                <span className="world3d-settings-heading">{t("bagCount", { count: bagItems.length.toLocaleString(locale) })}</span>
                {pages > 1 && (
                  <div className="world3d-bag-pages" role="group" aria-label={slots("containerPages")}>
                    {Array.from({ length: pages }, (_, idx) => (
                      <button
                        key={idx}
                        type="button"
                        data-selected={safePage === idx || undefined}
                        aria-label={slots("page", { number: (idx + 1).toLocaleString(locale) })}
                        aria-pressed={safePage === idx}
                        onClick={() => setPage(idx)}
                      >
                        {(idx + 1).toLocaleString(locale)}
                      </button>
                    ))}
                  </div>
                )}
              </div>
              <div className="world3d-slot-grid">
                {Array.from({ length: 32 }, (_, idx) => {
                  const slot = startSlot + idx;
                  const item = bagBySlot.get(slot);
                  return (
                    <div
                      key={slot}
                      className="world3d-slot-cell"
                      data-filled={Boolean(item) || undefined}
                      data-rare={Boolean(item?.facts?.rare) || undefined}
                      title={
                        item
                          ? `${item.name}${item.plus ? ` +${item.plus}` : ""}${item.quantity && item.quantity > 1 ? ` ×${item.quantity.toLocaleString(locale)}` : ""}`
                          : slots("emptySlot", { slot: slots("slot", { number: String(slot) }) })
                      }
                    >
                      {item ? (
                        <>
                          <span className="world3d-slot-name">{item.name}</span>
                          {typeof item.plus === "number" && item.plus > 0 && (
                            <span className="world3d-slot-plus">+{item.plus}</span>
                          )}
                          {typeof item.quantity === "number" && item.quantity > 1 && (
                            <span className="world3d-slot-qty">{item.quantity.toLocaleString(locale)}</span>
                          )}
                        </>
                      ) : null}
                    </div>
                  );
                })}
              </div>
            </div>
          </>
        )}
      </div>
    </aside>
  );
}

export function PetInventoryOverlay({
  characterId,
  characterName,
  onClose,
}: {
  characterId: number;
  characterName: string;
  onClose: () => void;
}) {
  const t = useCopy(viewerInventoryCopy);
  const container = useCopy(containerCopy);
  const slots = useCopy(equipmentSlotCopy);
  const locale = useLocale();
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
  const bySlot = new Map<number, Item>(items.map((item) => [item.slot, item]));

  return (
    <aside className="world3d-overlay-panel" aria-label={t("petInventory")}>
      <div className="world3d-overlay-head">
        <div>
          <strong>{t("petTitle", { name: characterName })}</strong>
          <small>{petContents ? container("pickup_pet") : transportContents ? container("transport") : t("noSummonedBag")}</small>
        </div>
        <button type="button" className="world3d-icon-btn" aria-label={t("closePet")} onClick={onClose}>
          <X size={15} />
        </button>
      </div>
      <div className="world3d-overlay-body">
        {query.isPending ? (
          <p role="status">{t("loadingPet")}</p>
        ) : query.isError ? (
          <p role="alert"><RequestErrorText error={query.error} /></p>
        ) : !activeBag ? (
          <p className="muted">{t("noPet")}</p>
        ) : (
          <div className="world3d-slot-grid">
            {Array.from({ length: Math.min(32, capacity) }, (_, slot) => {
              const item = bySlot.get(slot);
              return (
                <div
                  key={slot}
                  className="world3d-slot-cell"
                  data-filled={Boolean(item) || undefined}
                  data-rare={Boolean(item?.facts?.rare) || undefined}
                  title={item ? `${item.name}${item.quantity && item.quantity > 1 ? ` ×${item.quantity.toLocaleString(locale)}` : ""}`
                    : slots("emptySlot", { slot: slots("slot", { number: String(slot) }) })}
                >
                  {item ? (
                    <>
                      <span className="world3d-slot-name">{item.name}</span>
                      {typeof item.quantity === "number" && item.quantity > 1 && (
                        <span className="world3d-slot-qty">{item.quantity.toLocaleString(locale)}</span>
                      )}
                    </>
                  ) : null}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </aside>
  );
}
