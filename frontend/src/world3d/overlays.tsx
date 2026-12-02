import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { X } from "lucide-react";
import { EquipmentPaperdoll, SlotGrid } from "../inventory-grid";
import { api, type CharacterDetails, type Item } from "../lib/api";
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
  const locale = useLocale();
  const [tab, setTab] = useState<"bag" | "equipment">("bag");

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
  const jobEquipment = containersQuery.data?.containers?.job_equipment?.contents?.items ?? null;
  const avatarItems = containersQuery.data?.containers?.avatar?.contents?.items ?? null;
  const gold = charQuery.data?.character.gold;

  const isPending = charQuery.isPending && containersQuery.isPending;
  const error = charQuery.error ?? containersQuery.error;

  return (
    <aside className="world3d-overlay-panel world3d-overlay-sro" aria-label={t("characterInventory")}>
      <div className="world3d-overlay-head">
        <div>
          <strong>{t("inventoryTitle", { name: characterName })}</strong>
          <small>
            {t("shortcut")}
            {typeof gold === "number" ? ` · ${gold.toLocaleString(locale)} G` : ""}
          </small>
        </div>
        <button type="button" className="world3d-icon-btn" aria-label={t("closeInventory")} onClick={onClose}>
          <X size={15} />
        </button>
      </div>
      <div className="world3d-overlay-tabs" role="tablist">
        <button
          type="button"
          role="tab"
          aria-selected={tab === "bag"}
          data-selected={tab === "bag" || undefined}
          onClick={() => setTab("bag")}
        >
          {t("bagCount", { count: bagItems.length.toLocaleString(locale) })}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "equipment"}
          data-selected={tab === "equipment" || undefined}
          onClick={() => setTab("equipment")}
        >
          {t("equipped", { count: wornItems.length.toLocaleString(locale) })}
        </button>
      </div>
      <div className="world3d-overlay-body">
        {isPending ? (
          <p role="status">{inventory("loadingInventory")}</p>
        ) : error ? (
          <p role="alert"><RequestErrorText error={error} /></p>
        ) : tab === "equipment" ? (
          <div className="world3d-overlay-section">
            <EquipmentPaperdoll
              characterId={characterId}
              equipment={wornItems}
              jobEquipment={jobEquipment}
              avatar={avatarItems}
            />
          </div>
        ) : (
          <div className="world3d-overlay-section">
            <SlotGrid
              kind="carried"
              items={bagItems}
              size={bagCapacity}
              characterId={characterId}
            />
          </div>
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
  const query = useQuery({
    meta: { characterAccess: true },
    queryKey: ["containers", String(characterId)],
    queryFn: ({ signal }) => api<ContainersResponse>(`/api/characters/${characterId}/containers`, { signal }),
    refetchInterval: 10000,
  });

  const petContents = query.data?.containers?.pickup_pet?.contents ?? null;
  const transportContents = query.data?.containers?.transport?.contents ?? null;
  const activeBag = petContents ?? transportContents;
  const activeKind = petContents ? "pickup_pet" : "transport";
  const items = activeBag?.items ?? [];
  const capacity = Math.max(28, activeBag?.size ?? 28);

  return (
    <aside className="world3d-overlay-panel world3d-overlay-sro world3d-overlay-pet" aria-label={t("petInventory")}>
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
          <SlotGrid
            kind={activeKind}
            items={items}
            size={capacity}
            characterId={characterId}
          />
        )}
      </div>
    </aside>
  );
}
