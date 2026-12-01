import { useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { formatProfileBackupDate, profileBackupCopy } from "./lib/profile-workflow-copy";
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
  const locale = useLocale();
  const t = useCopy(profileBackupCopy);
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

  return <section className="panel stack" aria-label={t("title")}>
    <h2>{t("title")}</h2>
    {!catalog || destination === null ? <p>{t("unavailable")}</p>
      : !catalog.choices.length ? <p>{t("empty")}</p>
      : <>
        <p>{t("active", { profile: profileLabel(destination, locale) })}</p>
        <label>{t("backup")}{" "}<select value={backup?.id ?? ""} disabled={save.pending}
          onChange={(event) => {
            const id = event.target.value;
            setSelection(id ? { id, revision: catalog.revision, destination, review: false } : null);
          }}>
          <option value="">{t("choose")}</option>
          {catalog.choices.map((choice) => <option key={choice.id} value={choice.id}>
            {t("choice", { date: formatProfileBackupDate(choice.date, locale), profile: profileLabel(choice.profile, locale) })}
          </option>)}
        </select></label>
        {canWrite && (current?.review && backup ? <>
          <p>{t("prompt", { destination: profileLabel(destination, locale), character: character.name, server: character.server,
            date: formatProfileBackupDate(backup.date, locale), source: profileLabel(backup.profile, locale) })} {t("effect")}</p>
          <div className="actions">
            <Button type="button" disabled={!enabled} onClick={confirm}>{t("confirm")}</Button>
            <Button type="button" variant="outline" onClick={() => setSelection({ ...current, review: false })}>
              {t("cancelReview")}
            </Button>
          </div>
        </> : <Button type="button" disabled={!enabled || !current || !backup} onClick={() => {
          if (current) setSelection({ ...current, review: true });
        }}>{t("review")}</Button>)}
      </>}
    {canWrite && <ProfileSaveFeedback save={save} label={t("feedback")} />}
  </section>;
}
