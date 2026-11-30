import { useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";

type RestoreRequest = {
  action: "restore_profile_backup";
  request_id: string;
  parameters: { profile: string; expected_revision: string; backup_id: string };
};

type Choice = { id: string; revision: string; destination: string; review: boolean };

export function ProfileBackups({ id, character, canWrite, csrf }: {
  id: string; character: Character; canWrite: boolean; csrf: string;
}) {
  const save = useProfileSave<RestoreRequest>(id, csrf, canWrite);
  const [selection, setSelection] = useState<Choice | null>(null);
  const catalog = character.profile_backups;
  const destination = typeof character.profile === "string" ? character.profile : null;
  const current = selection && catalog?.revision === selection.revision && destination === selection.destination
    ? selection : null;
  const backup = catalog?.choices.find(({ id }) => id === current?.id);
  const enabled = character.online && character.bot_controls === true && !save.blocked;

  function confirm() {
    if (!enabled || !current?.review || !backup) return;
    save.submit({
      action: "restore_profile_backup",
      request_id: crypto.randomUUID(),
      parameters: { profile: current.destination, expected_revision: current.revision, backup_id: backup.id },
    });
    setSelection(null);
  }

  return <section className="panel stack" aria-label="Restore profile backup">
    <h2>Restore profile backup</h2>
    {!catalog || destination === null ? <p>Profile backups are unavailable from this reporter.</p>
      : !catalog.choices.length ? <p>No dated backups are available for this character.</p>
      : <>
        <p>Active profile · {profileLabel(destination)}</p>
        <label>Backup{" "}<select value={backup?.id ?? ""} disabled={save.pending}
          onChange={(event) => {
            const id = event.target.value;
            setSelection(id ? { id, revision: catalog.revision, destination, review: false } : null);
          }}>
          <option value="">Choose a backup</option>
          {catalog.choices.map((choice) => <option key={choice.id} value={choice.id}>
            {choice.date} · {profileLabel(choice.profile)}
          </option>)}
        </select></label>
        {canWrite && (current?.review && backup ? <>
          <p>Replace the saved settings in {profileLabel(destination)} for {character.name} on {character.server}
            {" "}with the {backup.date} backup of {profileLabel(backup.profile)}?
            phBot will reload the destination profile. Its current settings are saved locally before replacement.</p>
          <div className="actions">
            <Button type="button" disabled={!enabled} onClick={confirm}>Confirm restore</Button>
            <Button type="button" variant="outline" onClick={() => setSelection({ ...current, review: false })}>
              Cancel review
            </Button>
          </div>
        </> : <Button type="button" disabled={!enabled || !current || !backup} onClick={() => {
          if (current) setSelection({ ...current, review: true });
        }}>Review restore</Button>)}
      </>}
    {canWrite && <ProfileSaveFeedback save={save} label="Profile restore" />}
  </section>;
}
