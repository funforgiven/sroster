import { useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { gameplayCopy } from "./lib/gameplay-copy";
import { useCopy, useLocale } from "./lib/locale";
import { profileSwitchChoices } from "./lib/profile-switch";
import { profileSwitchCopy } from "./lib/profile-workflow-copy";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";

type SwitchRequest = {
  action: "set_profile";
  request_id: string;
  parameters: { expected_profile: string; profile: string };
};

function SwitchForm({ active, choices, character, blocked, send }: {
  active: string;
  choices: string[];
  character: Character;
  blocked: boolean;
  send: (destination: string) => void;
}) {
  const t = useCopy(profileSwitchCopy);
  const locale = useLocale();
  const [destination, setDestination] = useState(active);
  const [review, setReview] = useState(false);
  const ready = !blocked && destination !== active && choices.includes(destination);

  return <form className="stack" onSubmit={(event) => {
    event.preventDefault();
    if (!ready) return;
    if (!review) {
      setReview(true);
      return;
    }
    send(destination);
    setReview(false);
    setDestination(active);
  }}>
    <div className="actions">
      <label>{t("profile")}{" "}<select value={destination} disabled={blocked} onChange={(event) => {
        setDestination(event.target.value);
        setReview(false);
      }}>
        {choices.map((profile) => {
          const label = profileLabel(profile, locale);
          return <option key={profile} value={profile}>{profile === active ? t("current", { profile: label }) : label}</option>;
        })}
      </select></label>
    </div>
    {review && <p role="status">{t("prompt", {
      from: profileLabel(active, locale), to: profileLabel(destination, locale), name: character.name, server: character.server,
    })}</p>}
    <div className="actions">
      <Button type="submit" disabled={!ready}>{t(review ? "confirm" : "review")}</Button>
      {review && <Button type="button" variant="outline" onClick={() => {
        setReview(false);
        setDestination(active);
      }}>{t("cancelReview")}</Button>}
    </div>
  </form>;
}

export function ProfileSwitch({ id, character, canWrite, csrf }: {
  id: string; character: Character; canWrite: boolean; csrf: string;
}) {
  const labels = useCopy(gameplayCopy);
  const t = useCopy(profileSwitchCopy);
  const locale = useLocale();
  const active = typeof character.profile === "string" ? character.profile : null;
  const choices = active !== null && character.bot_controls === true
    ? profileSwitchChoices(active, character.available_profiles) : null;
  const save = useProfileSave<SwitchRequest>(id, csrf, canWrite);

  return <section className="panel stack" aria-label={labels("activeProfile")}>
    <h2>{labels("activeProfile")}</h2>
    <p>{active === null ? labels("profileUnavailable") : profileLabel(active, locale)}</p>
    {canWrite && active !== null && <>
      {!character.online ? <p>{t("offline")}</p>
        : choices === null ? <p>{t("choicesUnavailable")}</p>
        : choices.length === 1 ? <p>{labels("noProfiles")}</p>
        : <SwitchForm key={JSON.stringify([active, choices])} active={active} choices={choices}
          character={character} blocked={save.blocked} send={(destination) => save.submit({
            action: "set_profile", request_id: crypto.randomUUID(),
            parameters: { expected_profile: active, profile: destination },
          })} />}
    </>}
    {canWrite && <ProfileSaveFeedback save={save} label={t("feedback")} />}
  </section>;
}
