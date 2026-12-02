import { Button } from "./components/ui/button";
import { Gameplay } from "./gameplay";
import type { Character } from "./lib/api";
import { characterTabs } from "./lib/character-tabs";
import { useCopy, useLocale } from "./lib/locale";
import { profileFieldLabel } from "./lib/profile-field-copy";
import { socialCopy } from "./lib/social-copy";
import { useCharacterTab } from "./lib/use-character-tab";
import { SavedProfileSettings } from "./profile-settings";
import { PartyRosterLists } from "./party-member-lists";
import { TaxiRoster } from "./social";

const views = Object.values(characterTabs.party);
const viewLabels = { Party: "party", Options: "options", Matching: "matching", Taxi: "taxi", "Taxi Options": "taxiOptions" } as const;

export default function CharacterParty({ reportedCount, canEditAttack, ...gameplay }: {
  id: string; character: Character; csrf: string; canWrite: boolean; canEditAttack: boolean; reportedCount?: number;
}) {
  const t = useCopy(socialCopy);
  const locale = useLocale();
  const [view, setView] = useCharacterTab(gameplay.id, "party");
  const roster = view === "Party";
  const settings = view !== "Party" && view !== "Taxi";
  return <>
    <div className="segmented" role="group" aria-label={t("partyViews")}>
      {views.map((name) => (
        <Button key={name} type="button" variant={view === name ? "default" : "outline"}
          aria-pressed={view === name} onClick={() => setView(name)}>{name === "Forgotten World"
            ? profileFieldLabel(name, locale) : t(viewLabels[name])}</Button>
      ))}
    </div>
    {roster && <>
      <PartyRosterLists id={gameplay.id} character={gameplay.character} csrf={gameplay.csrf}
        permissions={{ party: gameplay.canWrite, attack: canEditAttack }} reportedCount={reportedCount} />
      {gameplay.canWrite && <Gameplay {...gameplay} variant="party" />}
    </>}
    {view === "Taxi" && <TaxiRoster id={gameplay.id} />}
    <SavedProfileSettings {...gameplay} panel="party" section={settings ? view : "Options"} visible={settings} />
  </>;
}
