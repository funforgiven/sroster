import { useEffect, useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { commandActionLabel } from "./lib/console-events";
import { gameplayCopy } from "./lib/gameplay-copy";
import { copyFor, useCopy, useLocale, type Locale } from "./lib/locale";
import { profileEditorCopy } from "./lib/profile-editor-copy";

export const nativeSelections = ["set_profile", "set_training_area", "start_trace"] as const;
export type NativeSelection = (typeof nativeSelections)[number];
export type TrainingAreaSelection = { expected_profile: string; expected_camp: string | null; revision: string; area: string };
export type NativeChoiceParameters =
  | { expected_profile: string; profile: string }
  | TrainingAreaSelection
  | { player: string };
export type NativeChoiceTarget = { character: number; parameters: NativeChoiceParameters };

export function profileLabel(profile: string, locale: Locale = "en") {
  return profile || copyFor(profileEditorCopy, locale)("defaultProfile");
}

const fieldLabels = {
  set_profile: ["profile", "chooseProfile", "batchProfile"],
  set_training_area: ["area", "chooseArea", "batchArea"],
  start_trace: ["player", "choosePlayer", "batchTrace"],
} as const satisfies Record<NativeSelection, readonly (keyof typeof gameplayCopy)[]>;

function names(value: Character[string]) {
  return Array.isArray(value)
    ? value.filter((entry): entry is string => typeof entry === "string")
    : [];
}

export function trainingAreaChoices(character: Character) {
  const choices = new Map<string, TrainingAreaSelection | null>();
  const profile = character.profile;
  const revision = character.training_area_revision;
  const expected_camp = character.camp ?? null;
  if (character.bot_controls === true && typeof profile === "string" && typeof revision === "string") {
    for (const area of names(character.training_area_options)) {
      choices.set(area, area === expected_camp ? null : { expected_profile: profile, expected_camp, revision, area });
    }
  }
  return choices;
}

function choicesFor(character: Character, action: NativeSelection): Map<string, NativeChoiceParameters | null> {
  if (action === "set_training_area") return trainingAreaChoices(character);
  const choices = new Map<string, NativeChoiceParameters | null>();
  if (character.bot_controls !== true) return choices;
  if (action === "start_trace") {
    if (character.dead !== true) {
      for (const player of names(character.trace_targets)) choices.set(player, { player });
    }
    return choices;
  }
  const profile = character.profile;
  if (typeof profile !== "string") return choices;
  for (const name of names(character.available_profiles)) {
    choices.set(name, name === profile ? null : { expected_profile: profile, profile: name });
  }
  return choices;
}

export function NativeSelectionCommand({
  members,
  action,
  disabled,
  send,
  showUnavailable = false,
}: {
  members: Character[];
  action: NativeSelection;
  disabled: boolean;
  send: (targets: NativeChoiceTarget[]) => void;
  showUnavailable?: boolean;
}) {
  const t = useCopy(gameplayCopy);
  const locale = useLocale();
  const [selected, setSelected] = useState<string | null>(null);
  const entries = members.map((member) => ({ member, options: choicesFor(member, action) }));
  const choices = [...(entries[0]?.options.keys() ?? [])].filter(
    (choice) =>
      entries.every(({ options }) => options.has(choice)) &&
      entries.some(({ options }) => options.get(choice) !== null),
  );
  const index = selected === null ? -1 : choices.indexOf(selected);
  const liveTrace = action === "start_trace" && members.some((member) => member.trace_targets_live === true);
  const targetGone = liveTrace && selected !== null && members.some((member) => member.dead === true ||
    (Array.isArray(member.trace_targets) && !member.trace_targets.includes(selected)));
  useEffect(() => {
    if (targetGone) setSelected(null);
  }, [targetGone]);
  if (!choices.length && !liveTrace) return showUnavailable ? <p role="status">{t("noCommonChoices")}</p> : null;
  const ready = !disabled && index >= 0 && members.every((member) => member.online);
  const [label, choose, groupLabel] = fieldLabels[action];
  return (
    <form className="actions" onSubmit={(event) => {
      event.preventDefault();
      if (!ready || selected === null) return;
      send(entries.flatMap(({ member, options }) => {
        const parameters = options.get(selected);
        return parameters ? [{ character: member.id, parameters }] : [];
      }));
    }}>
      <label>
        {t(label)}
        <select
          value={index < 0 ? "" : String(index)}
          disabled={disabled || !choices.length}
          onChange={(event) =>
            setSelected(event.target.value ? choices[Number(event.target.value)] : null)
          }
        >
          <option value="">{t(choose)}</option>
          {choices.map((choice, position) => (
            <option key={choice} value={position}>{action === "set_profile" ? profileLabel(choice, locale) : choice}</option>
          ))}
        </select>
      </label>
      <Button type="submit" variant="outline" disabled={!ready}>
        {members.length === 1 ? commandActionLabel(action, locale) : t(groupLabel)}
      </Button>
    </form>
  );
}
