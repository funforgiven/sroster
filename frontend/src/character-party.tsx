import { useState } from "react";
import { Button } from "./components/ui/button";
import { Gameplay } from "./gameplay";
import type { Character } from "./lib/api";
import { SavedProfileSettings } from "./profile-settings";
import { PartyRosterLists } from "./party-member-lists";
import { TaxiRoster } from "./social";

const views = ["Party", "Options", "Matching", "Taxi", "Taxi Options"] as const;

export default function CharacterParty({ reportedCount, ...gameplay }: {
  id: string; character: Character; csrf: string; canWrite: boolean; reportedCount?: number;
}) {
  const [view, setView] = useState<(typeof views)[number]>("Party");
  const roster = view === "Party";
  const settings = view === "Options" || view === "Matching" || view === "Taxi Options";
  return <>
    <div className="actions" role="group" aria-label="Party views">
      {views.map((name) => (
        <Button key={name} type="button" variant={view === name ? "default" : "outline"}
          aria-pressed={view === name} onClick={() => setView(name)}>{name}</Button>
      ))}
    </div>
    {roster && <>
      <PartyRosterLists {...gameplay} reportedCount={reportedCount} />
      {gameplay.canWrite && <Gameplay {...gameplay} variant="party" />}
    </>}
    {view === "Taxi" && <TaxiRoster id={gameplay.id} />}
    <SavedProfileSettings {...gameplay} panel="party" section={settings ? view : "Options"} visible={settings} />
  </>;
}
