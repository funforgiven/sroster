import type { ComponentProps } from "react";
import { Button } from "./components/ui/button";
import { EzPickFilter } from "./ez-pick-filter";
import { useCopy } from "./lib/locale";
import { pickFilterCopy } from "./lib/pick-filter-copy";
import { useCharacterTab } from "./lib/use-character-tab";
import { PickRuleTable } from "./pick-rule-table";
import { SavedProfileSettings } from "./profile-settings";

const sections = {
  "Pick Filter": ["Items"],
  "EZ Filter": ["Groups"],
  Options: ["Options", "Store attributes", "Sell attributes"],
  "Store Gold": ["Gold storage"],
  Dismantle: ["Dismantle", "Degrees"],
} as const;
type View = keyof typeof sections;
type Section = (typeof sections)[View][number];
const views = Object.keys(sections) as View[];
type Settings = Pick<ComponentProps<typeof SavedProfileSettings>, "id" | "character" | "csrf" | "canWrite">;

export default function CharacterPickFilter({ canEditRules, canEditGold, ...settings }: Settings & {
  canEditRules: boolean;
  canEditGold: boolean;
}) {
  const t = useCopy(pickFilterCopy);
  const [section, setSection] = useCharacterTab(settings.id, "pick-filter");
  const active = views.find((view) => (sections[view] as readonly Section[]).includes(section)) ?? "Pick Filter";
  const showsItems = active === "Pick Filter";
  const showsEz = active === "EZ Filter";
  const storesGold = active === "Store Gold";
  const choices = sections[active];

  return <div className="stack">
    <div className="segmented" role="group" aria-label={t("views")}>
      {views.map((view) => (
        <Button key={view} type="button" variant={active === view ? "default" : "outline"}
          aria-pressed={active === view} onClick={() => setSection(sections[view][0])}>{t(view)}</Button>
      ))}
    </div>
    {choices.length > 1 && <div className="segmented" role="group" aria-label={t("sections", { panel: t(active) })}>
      {choices.map((choice) => (
        <Button key={choice} type="button" variant={section === choice ? "default" : "outline"}
          aria-pressed={section === choice} onClick={() => setSection(choice)}>
          {t(choice === active ? "general" : choice)}
        </Button>
      ))}
    </div>}
    {showsItems && <PickRuleTable key={`items:${settings.id}:${canEditRules}`} {...settings} canWrite={canEditRules} />}
    {showsEz && <EzPickFilter key={`ez:${settings.id}:${canEditRules}`} {...settings} canWrite={canEditRules} />}
    <SavedProfileSettings key={`settings:${settings.id}:${settings.canWrite}`} {...settings}
      panel="pick_filter" section={storesGold || showsItems || showsEz ? "Options" : section}
      visible={!storesGold && !showsItems && !showsEz} />
    <SavedProfileSettings key={`gold:${settings.id}:${canEditGold}`} {...settings} canWrite={canEditGold}
      panel="town" section="Gold storage" visible={storesGold} />
  </div>;
}
