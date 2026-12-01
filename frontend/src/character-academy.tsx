import { useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { useCopy } from "./lib/locale";
import { socialCopy } from "./lib/social-copy";
import { SavedProfileSettings } from "./profile-settings";
import { AcademyRoster } from "./social";

const sections = ["Academy", "Options", "Matching"] as const;
const labels = { Academy: "academy", Options: "options", Matching: "matching" } as const;

export default function CharacterAcademy(props: {
  id: string;
  character: Character;
  csrf: string;
  canWrite: boolean;
}) {
  const t = useCopy(socialCopy);
  const [section, setSection] = useState<(typeof sections)[number]>("Academy");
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
