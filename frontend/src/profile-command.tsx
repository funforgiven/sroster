import { useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";

export type ProfileChange = { expected_profile: string; profile: string };

export function profileLabel(profile: string) {
  return profile || "Default profile";
}

function profiles(member: Character) {
  if (
    member.bot_controls !== true ||
    typeof member.profile !== "string" ||
    !Array.isArray(member.available_profiles)
  ) {
    return [];
  }
  return member.available_profiles.flatMap((value) =>
    typeof value === "string" ? [value] : [],
  );
}

export function ProfileCommand({
  members,
  disabled,
  send,
}: {
  members: Character[];
  disabled: boolean;
  send: (changes: { character: number; parameters: ProfileChange }[]) => void;
}) {
  const [selected, setSelected] = useState<string | null>(null);
  if (!members.length) return null;
  const choices = profiles(members[0]).filter(
    (profile) =>
      members.every((member) => profiles(member).includes(profile)) &&
      members.some((member) => member.profile !== profile),
  );
  if (!choices.length) return null;
  const index = selected === null ? -1 : choices.indexOf(selected);
  const ready = !disabled && index >= 0 && members.every((member) => member.online);
  return (
    <form className="actions" onSubmit={(event) => {
      event.preventDefault();
      if (!ready || selected === null) return;
      send(members.flatMap((member) =>
        typeof member.profile === "string" && member.profile !== selected
          ? [{ character: member.id, parameters: { expected_profile: member.profile, profile: selected } }]
          : [],
      ));
    }}>
      <label>
        Profile
        <select
          value={index < 0 ? "" : String(index)}
          disabled={disabled}
          onChange={(event) => {
            setSelected(event.target.value ? choices[Number(event.target.value)] : null);
          }}
        >
          <option value="">Choose a profile</option>
          {choices.map((profile, position) => (
            <option key={profile} value={position}>{profileLabel(profile)}</option>
          ))}
        </select>
      </label>
      <Button type="submit" variant="outline" disabled={!ready}>
        {members.length === 1 ? "Change profile" : "Change selected profiles"}
      </Button>
    </form>
  );
}
