import { useState, type ComponentProps } from "react";
import { Button } from "./components/ui/button";
import { PickRuleTable } from "./pick-rule-table";
import { SavedProfileSettings } from "./profile-settings";

const sections = {
  "Pick Filter": ["Items"],
  Options: ["Options", "Store attributes", "Sell attributes"],
  "Store Gold": ["Gold storage"],
  Dismantle: ["Dismantle", "Degrees"],
} as const;
type View = keyof typeof sections;
type Section = (typeof sections)[View][number];
type Settings = Pick<ComponentProps<typeof SavedProfileSettings>, "id" | "character" | "csrf" | "canWrite">;

export default function CharacterPickFilter(settings: Settings) {
  const [active, setActive] = useState<{ view: View; section: Section }>({ view: "Pick Filter", section: "Items" });
  const showsItems = active.view === "Pick Filter";
  const storesGold = active.view === "Store Gold";
  const choices = sections[active.view];

  return <div className="stack">
    <div className="actions" role="group" aria-label="Pick filter views">
      {(Object.keys(sections) as View[]).map((view) => (
        <Button key={view} type="button" variant={active.view === view ? "default" : "outline"}
          aria-pressed={active.view === view} onClick={() => setActive({ view, section: sections[view][0] })}>{view}</Button>
      ))}
    </div>
    {choices.length > 1 && <div className="actions" role="group" aria-label={`${active.view} sections`}>
      {choices.map((section) => (
        <Button key={section} type="button" variant={active.section === section ? "default" : "outline"}
          aria-pressed={active.section === section} onClick={() => setActive({ view: active.view, section })}>
          {section === active.view ? "General" : section}
        </Button>
      ))}
    </div>}
    {showsItems && <PickRuleTable id={settings.id} revision={settings.character.pick_rules_revision} />}
    <SavedProfileSettings {...settings} panel="pick_filter" section={storesGold || showsItems ? "Options" : active.section}
      visible={!storesGold && !showsItems} />
    <SavedProfileSettings {...settings} panel="town" section="Gold storage" visible={storesGold} />
  </div>;
}
