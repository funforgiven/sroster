import { useState, type ComponentProps } from "react";
import { Button } from "./components/ui/button";
import { EzPickFilter } from "./ez-pick-filter";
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
type Settings = Pick<ComponentProps<typeof SavedProfileSettings>, "id" | "character" | "csrf" | "canWrite">;

export default function CharacterPickFilter({ canEditRules, canEditGold, ...settings }: Settings & {
  canEditRules: boolean;
  canEditGold: boolean;
}) {
  const [active, setActive] = useState<{ view: View; section: Section }>({ view: "Pick Filter", section: "Items" });
  const showsItems = active.view === "Pick Filter";
  const showsEz = active.view === "EZ Filter";
  const storesGold = active.view === "Store Gold";
  const choices = sections[active.view];

  return <div className="stack">
    <div className="segmented" role="group" aria-label="Pick filter views">
      {(Object.keys(sections) as View[]).map((view) => (
        <Button key={view} type="button" variant={active.view === view ? "default" : "outline"}
          aria-pressed={active.view === view} onClick={() => setActive({ view, section: sections[view][0] })}>{view}</Button>
      ))}
    </div>
    {choices.length > 1 && <div className="segmented" role="group" aria-label={`${active.view} sections`}>
      {choices.map((section) => (
        <Button key={section} type="button" variant={active.section === section ? "default" : "outline"}
          aria-pressed={active.section === section} onClick={() => setActive({ view: active.view, section })}>
          {section === active.view ? "General" : section}
        </Button>
      ))}
    </div>}
    {showsItems && <PickRuleTable key={`items:${settings.id}:${canEditRules}`} {...settings} canWrite={canEditRules} />}
    {showsEz && <EzPickFilter key={`ez:${settings.id}:${canEditRules}`} {...settings} canWrite={canEditRules} />}
    <SavedProfileSettings key={`settings:${settings.id}:${settings.canWrite}`} {...settings}
      panel="pick_filter" section={storesGold || showsItems || showsEz ? "Options" : active.section}
      visible={!storesGold && !showsItems && !showsEz} />
    <SavedProfileSettings key={`gold:${settings.id}:${canEditGold}`} {...settings} canWrite={canEditGold}
      panel="town" section="Gold storage" visible={storesGold} />
  </div>;
}
