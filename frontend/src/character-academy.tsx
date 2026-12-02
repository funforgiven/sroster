import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { characterTabs } from "./lib/character-tabs";
import { useCopy } from "./lib/locale";
import { socialCopy } from "./lib/social-copy";
import { useCharacterTab } from "./lib/use-character-tab";
import { SavedProfileSettings } from "./profile-settings";
import { AcademyRoster } from "./social";

const sections = Object.values(characterTabs.academy);
const labels = { Academy: "academy", Options: "options", Matching: "matching" } as const;

export default function CharacterAcademy(props: {
  id: string;
  character: Character;
  csrf: string;
  canWrite: boolean;
}) {
  const t = useCopy(socialCopy);
  const [section, setSection] = useCharacterTab(props.id, "academy");
  return <div className="stack">
    <div className="segmented" role="group" aria-label={t("academySections")}>
      {sections.map((label) => <Button key={label} variant={section === label ? "default" : "outline"}
        aria-pressed={section === label} onClick={() => setSection(label)}>{t(labels[label])}</Button>)}
    </div>
    {section === "Academy" && <AcademyRoster id={props.id} />}
    <SavedProfileSettings {...props} panel="academy" section={section === "Academy" ? "Options" : section}
      visible={section !== "Academy"} />
  </div>;
}
