import { useQuery } from "@tanstack/react-query";
import type { Item } from "./lib/api";
import { equipmentLeftSlots, equipmentRightSlots, equipmentSlotCopy, equipmentTopSlots } from "./lib/equipment-slot-copy";
import { useCopy, useLocale } from "./lib/locale";
import { publicRead, usePublicStream, usePublicToken } from "./lib/public";
import {
  publicFactCopy, publicFacts, publicFactValue, publicLinkCopy, publicSectionCopy,
} from "./lib/public-character-copy";
import { Inventory, ItemTable } from "./measurements";

type PublicItem = Pick<Item, "slot" | "name" | "quantity" | "plus" | "durability">;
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

export function SharedCharacter() {
  const token = usePublicToken();
  const locale = useLocale();
  const t = useCopy(publicLinkCopy);
  const sectionLabel = useCopy(publicSectionCopy);
  const factLabel = useCopy(publicFactCopy);
  const slotLabel = useCopy(equipmentSlotCopy);
  const { live, rejected } = usePublicStream(token, profileKey, "/api/public/profile/live", validProfile);
  const query = useQuery({
    queryKey: [profileKey, token],
    enabled: !!token && !live && !rejected,
    gcTime: 0,
    retry: false,
    refetchInterval: live || rejected ? false : 10000,
    queryFn: ({ signal }) => publicRead<PublicProfile>("/api/public/profile", token, signal),
  });
  if (!token || rejected || query.isError) return <p role="status" lang={locale}>{t("unavailable")}</p>;
  if (!query.data) return <p role="status" lang={locale}>{t("loading")}</p>;
  const { character, sections } = query.data;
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
      {"worn" in sections && <section className="panel">
        <h2>{sectionLabel("worn")}</h2>
        {sections.worn?.length ? <ItemTable items={sections.worn} slotName={(number) => {
          const slot = wornSlots.find((entry) => entry.slot === number);
          return slot ? slotLabel(slot.label) : slotLabel("slot", { number: number.toLocaleString(locale) });
        }} /> : <p>{t(sections.worn ? "wornEmpty" : "emptySection")}</p>}
      </section>}
      {"inventory" in sections && <Inventory items={sections.inventory} />}
    </div>
  );
}
