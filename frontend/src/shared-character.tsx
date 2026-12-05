import { useState } from "react";
import { LayoutGrid, List } from "lucide-react";
import { Button } from "./components/ui/button";
import { readableQueryData, type Item } from "./lib/api";
import { equipmentLeftSlots, equipmentRightSlots, equipmentSlotCopy, equipmentTopSlots } from "./lib/equipment-slot-copy";
import { useItemArtUrl } from "./lib/item-art";
import { inventoryCopy } from "./lib/inventory-copy";
import { useCopy, useLocale } from "./lib/locale";
import { usePublicToken, usePublicView } from "./lib/public";
import {
  publicFactCopy, publicFacts, publicFactValue, publicLinkCopy, publicSectionCopy,
} from "./lib/public-character-copy";
import { ItemTable } from "./measurements";
import { ItemCard } from "./item-card";
import { EquipmentPaperdoll, SlotGrid } from "./inventory-grid";

type PublicItem = Pick<Item, "slot" | "name" | "quantity" | "plus" | "durability"> & { icon?: string };
type PublicProfile = {
  character: { name: string; server: string; level: number | null; role?: string | null };
  sections: Partial<Record<keyof typeof publicFacts, Record<string, unknown>>> & {
    inventory?: PublicItem[] | null;
    worn?: PublicItem[] | null;
  };
};

const profileKey = "public-profile";
const wornSlots = [...equipmentTopSlots, ...equipmentLeftSlots, ...equipmentRightSlots];
function validProfile(frame: PublicProfile) {
  return typeof frame?.character?.name === "string" && typeof frame.character.server === "string"
    && frame.sections != null && typeof frame.sections === "object" && !Array.isArray(frame.sections);
}

function SharedItem({ item, token, slotLabel }: { item: PublicItem; token: string; slotLabel?: string }) {
  const icon = typeof item.icon === "string" && /^[a-f0-9]{64}$/.test(item.icon) ? item.icon : undefined;
  const url = useItemArtUrl(icon ? "/api/public/profile/icons/" + icon : null, token);
  return <ItemCard item={item} slotLabel={slotLabel} publicIconIdentity={icon} publicIconUrl={url} />;
}

function SharedGear({ sections, token }: { sections: PublicProfile["sections"]; token: string }) {
  const [layout, setLayout] = useState<"grid" | "list">("grid");
  const locale = useLocale();
  const t = useCopy(publicLinkCopy);
  const inventory = useCopy(inventoryCopy);
  const sectionLabel = useCopy(publicSectionCopy);
  const slotLabel = useCopy(equipmentSlotCopy);
  const hasItems = Boolean(sections.inventory?.length || sections.worn?.length);
  const renderItem = (item: PublicItem) => <SharedItem item={item} token={token} />;
  const renderSlotItem = (item: PublicItem, label: string) => <SharedItem item={item} token={token} slotLabel={label} />;
  const wornSlotLabel = (number: number) => {
    const slot = wornSlots.find((entry) => entry.slot === number);
    return slot ? slotLabel(slot.label) : slotLabel("slot", { number: number.toLocaleString(locale) });
  };

  return (
    <div className="shared-gear stack">
      {hasItems && <div className="actions">
        <div className="segmented" role="group" aria-label={inventory("inventoryLayout")}>
          <Button type="button" size="sm" variant="ghost" aria-pressed={layout === "grid"} onClick={() => setLayout("grid")}>
            <LayoutGrid aria-hidden="true" />{inventory("grid")}
          </Button>
          <Button type="button" size="sm" variant="ghost" aria-pressed={layout === "list"} onClick={() => setLayout("list")}>
            <List aria-hidden="true" />{inventory("list")}
          </Button>
        </div>
      </div>}
      <div className={layout === "grid" ? "columns" : "stack"}>
        {(["inventory", "worn"] as const).map((section) => {
          if (!(section in sections)) return null;
          const items = sections[section];
          const worn = section === "worn";
          const label = sectionLabel(section);
          let content;
          if (!items?.length) {
            content = <p>{worn ? t(items ? "wornEmpty" : "emptySection") : inventory(items ? "bagEmpty" : "bagUnavailable")}</p>;
          } else if (layout === "list") {
            content = <ItemTable items={items} label={label} renderItem={renderItem} slotName={worn ? wornSlotLabel : undefined} />;
          } else if (worn) {
            content = <EquipmentPaperdoll equipment={items} renderSlotItem={renderSlotItem} />;
          } else {
            content = <SlotGrid kind="carried" items={items} size={null} renderSlotItem={renderSlotItem} />;
          }
          return <section key={section} className="panel stack">
            <h2>{label}</h2>
            <div className={layout === "grid" && items?.length ? "shared-gear-grid" : undefined}>{content}</div>
          </section>;
        })}
      </div>
    </div>
  );
}

export function SharedCharacter() {
  const token = usePublicToken();
  const locale = useLocale();
  const t = useCopy(publicLinkCopy);
  const sectionLabel = useCopy(publicSectionCopy);
  const factLabel = useCopy(publicFactCopy);
  const query = usePublicView(token, profileKey, "/api/public/profile", validProfile, 10000);
  const data = readableQueryData(query);
  if (!token || data === null || (!data && query.isError)) return <p role="status" lang={locale}>{t("unavailable")}</p>;
  if (!data) return <p role="status" lang={locale}>{t("loading")}</p>;
  const { character, sections } = data;
  const sharedFacts = (Object.keys(publicFacts) as (keyof typeof publicFacts)[])
    .filter((section) => sections[section] != null);
  return (
    <div className="stack" lang={locale}>
      <div>
        <p className="eyebrow">{t("shared")}</p>
        <h1>{character.name}</h1>
        <p>
          {character.server}
          {character.level != null && <> · {t("level", { level: character.level.toLocaleString(locale) })}</>}
          {character.role && ` · ${character.role}`}
        </p>
      </div>
      {!!sharedFacts.length && <div className="columns">
        {sharedFacts.map((section) => {
          const report = sections[section];
          const facts = publicFacts[section].flatMap((key) => {
            const value = publicFactValue(key, report?.[key], locale);
            return value === null ? [] : [{ key, value }];
          });
          return (
            <section className="panel" key={section}>
              <h2>{sectionLabel(section)}</h2>
              {facts.length ? (
                <dl>
                  {facts.map(({ key, value }) => (
                    <div key={key}>
                      <dt>{factLabel(key)}</dt>
                      <dd>{value}</dd>
                    </div>
                  ))}
                </dl>
              ) : <p>{t("emptySection")}</p>}
            </section>
          );
        })}
      </div>}
      {("inventory" in sections || "worn" in sections) && <SharedGear key={token} sections={sections} token={token} />}
    </div>
  );
}
