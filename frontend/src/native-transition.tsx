import { useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { commandActionLabel } from "./lib/console-events";
import { gameplayCopy } from "./lib/gameplay-copy";
import { useCopy, useLocale } from "./lib/locale";

const confirmationCopy = { job_suit_on: "suitOn", job_suit_off: "suitOff", leave_party: "leave" } as const;

export type NativeTransitionAction = keyof typeof confirmationCopy;
export type TransitionParameters = { expected_revision: string };
export type TransitionTarget = { character: number; parameters: TransitionParameters };

function alreadyInState(character: Character, action: NativeTransitionAction) {
  if (action === "leave_party") return character.party_joined === false;
  return character.job_suit_worn === (action === "job_suit_on");
}

export function NativeTransitionControls({ members, actions, disabled, unavailableLabel, send }: {
  members: Character[];
  actions: NativeTransitionAction[];
  disabled: boolean;
  unavailableLabel?: string;
  send: (action: NativeTransitionAction, targets: TransitionTarget[]) => void;
}) {
  const t = useCopy(gameplayCopy);
  const locale = useLocale();
  const [preview, setPreview] = useState<{ action: NativeTransitionAction; fingerprint: string } | null>(null);
  const choices = actions.flatMap((action) => {
    const changed = members.filter((member) => !alreadyInState(member, action));
    const revision = `${action}_revision`;
    if (!changed.length || changed.some((member) => member.bot_controls !== true || typeof member[revision] !== "string")) return [];
    const targets = changed.map((member) => ({
      character: member.id,
      parameters: { expected_revision: String(member[revision]) },
    }));
    return [{ action, changed, targets, fingerprint: JSON.stringify(targets) }];
  });
  const current = preview && choices.find((choice) => preview.action === choice.action && preview.fingerprint === choice.fingerprint);
  const ready = !disabled && members.every((member) => member.online);
  if (!choices.length && !unavailableLabel) return null;

  return <div className="actions" aria-label={t("transitions")}>
    {!choices.length && <Button type="button" variant="outline" disabled>{unavailableLabel}</Button>}
    {choices.map(({ action, fingerprint }) => (
      <Button key={action} type="button" variant="outline" disabled={!ready}
        onClick={() => setPreview({ action, fingerprint })}>
        {commandActionLabel(action, locale)}
      </Button>
    ))}
    {current && ready && <>
      <p role="status">
        {t(confirmationCopy[current.action], {
          names: new Intl.ListFormat(locale).format(current.changed.map((member) => member.name)),
        })}
      </p>
      <Button type="button" onClick={() => {
        setPreview(null);
        send(current.action, current.targets);
      }}>{t("confirm")}</Button>
      <Button type="button" variant="outline" onClick={() => setPreview(null)}>{t("cancel")}</Button>
    </>}
  </div>;
}
