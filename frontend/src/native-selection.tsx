import { useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";

export const nativeSelectionLabels = {
  set_profile: "Change profile",
  set_training_area: "Change training area",
};
export type NativeSelection = keyof typeof nativeSelectionLabels;
export type NativeChoiceParameters =
  | { expected_profile: string; profile: string }
  | { expected_profile: string; expected_camp: string | null; revision: string; area: string };
export type NativeChoiceTarget = { character: number; parameters: NativeChoiceParameters };

export function profileLabel(profile: string) {
  return profile || "Default profile";
}

function choicesFor(character: Character, action: NativeSelection) {
  if (character.bot_controls !== true || typeof character.profile !== "string") return null;
  const selectingProfile = action === "set_profile";
  const options = selectingProfile ? character.available_profiles : character.training_area_options;
  const revision = character.training_area_revision;
  if (!Array.isArray(options) || (!selectingProfile && typeof revision !== "string")) return null;
  return {
    profile: character.profile,
    current: selectingProfile ? character.profile : character.camp ?? null,
    revision: typeof revision === "string" ? revision : "",
    options: options.filter((value): value is string => typeof value === "string"),
  };
}

export function NativeSelectionCommand({
  members,
  action,
  disabled,
  send,
}: {
  members: Character[];
  action: NativeSelection;
  disabled: boolean;
  send: (targets: NativeChoiceTarget[]) => void;
}) {
  const [selected, setSelected] = useState<string | null>(null);
  const entries = members.map((member) => ({ member, state: choicesFor(member, action) }));
  const choices = entries[0]?.state?.options.filter(
    (choice) =>
      entries.every(({ state }) => state?.options.includes(choice)) &&
      entries.some(({ state }) => state?.current !== choice),
  ) ?? [];
  if (!choices.length) return null;
  const index = selected === null ? -1 : choices.indexOf(selected);
  const ready = !disabled && index >= 0 && members.every((member) => member.online);
  const selectingProfile = action === "set_profile";
  const label = selectingProfile ? "Profile" : "Training area";
  return (
    <form className="actions" onSubmit={(event) => {
      event.preventDefault();
      if (!ready || selected === null) return;
      send(entries.flatMap(({ member, state }) => {
        if (!state || state.current === selected) return [];
        const parameters = selectingProfile
          ? { expected_profile: state.profile, profile: selected }
          : { expected_profile: state.profile, expected_camp: state.current, revision: state.revision, area: selected };
        return [{ character: member.id, parameters }];
      }));
    }}>
      <label>
        {label}
        <select
          value={index < 0 ? "" : String(index)}
          disabled={disabled}
          onChange={(event) =>
            setSelected(event.target.value ? choices[Number(event.target.value)] : null)
          }
        >
          <option value="">Choose a {label.toLowerCase()}</option>
          {choices.map((choice, position) => (
            <option key={choice} value={position}>{selectingProfile ? profileLabel(choice) : choice}</option>
          ))}
        </select>
      </label>
      <Button type="submit" variant="outline" disabled={!ready}>
        {members.length === 1 ? nativeSelectionLabels[action] : `Change selected ${label.toLowerCase()}s`}
      </Button>
    </form>
  );
}
