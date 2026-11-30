import { useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";

const destinations = {
  last_return: "Last return point",
  last_death: "Last death point",
  party_member: "A party member",
  place: "A place",
} as const;
type Mode = keyof typeof destinations;
export type ReverseParameters = { mode: Mode; expected_scrolls: number; target?: string };
export type ReverseTarget = { character: number; parameters: ReverseParameters };

export function reverseDestination(mode: unknown, target?: string) {
  if (typeof mode !== "string" || !Object.hasOwn(destinations, mode)) return "Reverse return";
  return target || destinations[mode as Mode];
}

function sharedChoices(members: Character[], field: "reverse_party_targets" | "reverse_places") {
  const first = members[0]?.[field];
  if (!Array.isArray(first)) return [];
  return first.filter((name): name is string => typeof name === "string" && members.every((member) => {
    const names = member[field];
    return Array.isArray(names) && names.some((entry) => entry === name);
  }));
}

export function ReverseCommand({ members, disabled, send }: {
  members: Character[];
  disabled: boolean;
  send: (changes: ReverseTarget[]) => void;
}) {
  const [mode, setMode] = useState<Mode>("last_return");
  const [target, setTarget] = useState("");
  const [search, setSearch] = useState("");
  const [confirmation, setConfirmation] = useState("");
  if (!members.length || !members.every((member) => member.bot_controls === true
    && typeof member.reverse_scrolls === "number" && typeof member.reverse_busy === "boolean")) return null;

  const players = sharedChoices(members, "reverse_party_targets");
  const places = sharedChoices(members, "reverse_places");
  const choices = mode === "party_member" ? players : places;
  const needsTarget = mode === "party_member" || mode === "place";
  const filtered = mode === "place"
    ? choices.filter((name) => name.toLowerCase().includes(search.trim().toLowerCase()))
    : choices;
  const unavailable = members.some((m) => !m.online || m.dead === true);
  const busy = members.some((m) => m.reverse_busy === true);
  const noScrolls = members.some((m) => m.reverse_scrolls === 0);
  const ready = !disabled && !unavailable && !busy && !noScrolls
    && (!needsTarget || filtered.includes(target));
  const changes = members.map((member): ReverseTarget => ({
    character: member.id,
    parameters: {
      mode,
      expected_scrolls: Number(member.reverse_scrolls),
      ...(needsTarget ? { target } : {}),
    },
  }));
  const fingerprint = JSON.stringify(changes);
  const confirming = ready && confirmation === fingerprint;

  return (
    <form className="actions" aria-label="Reverse return" onSubmit={(event) => {
      event.preventDefault();
      if (!ready) return;
      if (!confirming) {
        setConfirmation(fingerprint);
        return;
      }
      setConfirmation("");
      send(changes);
    }}>
      <label>
        Reverse destination
        <select value={mode} disabled={disabled} onChange={(event) => {
          setMode(event.target.value as Mode);
          setTarget("");
          setSearch("");
          setConfirmation("");
        }}>
          <option value="last_return">{destinations.last_return}</option>
          <option value="last_death">{destinations.last_death}</option>
          <option value="party_member" disabled={!players.length}>{destinations.party_member}</option>
          <option value="place" disabled={!places.length}>{destinations.place}</option>
        </select>
      </label>
      {mode === "place" && (
        <label>
          Search places
          <input value={search} disabled={disabled} onChange={(event) => {
            setSearch(event.target.value);
            setTarget("");
            setConfirmation("");
          }} />
        </label>
      )}
      {needsTarget && (
        <label>
          {mode === "place" ? "Place" : "Party member"}
          <select value={filtered.includes(target) ? target : ""} disabled={disabled || !filtered.length}
            onChange={(event) => {
              setTarget(event.target.value);
              setConfirmation("");
            }}>
            <option value="">{filtered.length ? "Choose a destination" : "No matching destinations"}</option>
            {filtered.map((choice) => <option key={choice} value={choice}>{choice}</option>)}
          </select>
        </label>
      )}
      {unavailable ? <p>Each character must be online and alive.</p>
        : busy ? <p>A recent Reverse request is still settling.</p>
        : noScrolls && <p>Each character needs a Reverse Return Scroll.</p>}
      {confirming && (
        <p role="status">
          Use one Reverse Return Scroll on {members.map((m) => m.name).join(", ")} to travel to {reverseDestination(mode, target)}?
        </p>
      )}
      <Button type="submit" variant="outline" disabled={!ready}>
        {confirming ? "Confirm Reverse" : "Review Reverse"}
      </Button>
      {confirming && <Button type="button" variant="outline" onClick={() => setConfirmation("")}>Cancel</Button>}
    </form>
  );
}
