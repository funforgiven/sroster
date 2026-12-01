import { useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { SavedProfileSettings } from "./profile-settings";
import { AcademyRoster } from "./social";

const sections = ["Academy", "Options", "Matching"] as const;

export default function CharacterAcademy(props: {
  id: string;
  character: Character;
  csrf: string;
  canWrite: boolean;
}) {
  const [section, setSection] = useState<(typeof sections)[number]>("Academy");
  return <div className="stack">
    <div className="segmented" role="group" aria-label="Academy sections">
      {sections.map((label) => <Button key={label} variant={section === label ? "default" : "outline"}
        aria-pressed={section === label} onClick={() => setSection(label)}>{label}</Button>)}
    </div>
    {section === "Academy" && <AcademyRoster id={props.id} />}
    <SavedProfileSettings {...props} panel="academy" section={section === "Academy" ? "Options" : section}
      visible={section !== "Academy"} />
  </div>;
}
