import { Dialog } from "@base-ui/react/dialog";
import { useEffect, useRef, useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { matchReversePlaces, sharedReverseChoices } from "./lib/reverse-destinations";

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

function ReversePlacePicker({ places, selected, disabled, onSelect }: {
  places: string[] | undefined;
  selected: string;
  disabled: boolean;
  onSelect: (name: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const searchField = useRef<HTMLInputElement>(null);
  const matches = matchReversePlaces(places ?? [], search);

  return <Dialog.Root open={open} onOpenChange={(next) => {
    if (next) setSearch("");
    setOpen(next);
  }}>
    <Dialog.Trigger render={<Button type="button" variant="outline" disabled={disabled} />}>
      {selected || "Pick a place"}
    </Dialog.Trigger>
    <Dialog.Portal>
      <Dialog.Backdrop className="pin-backdrop" />
      <Dialog.Popup className="panel pin-dialog stack" initialFocus={searchField}>
        <Dialog.Title>Pick a place</Dialog.Title>
        <Dialog.Description>Choose a Reverse Return destination for the selected characters.</Dialog.Description>
        <label>Search places{" "}<input ref={searchField} type="search" value={search}
          onChange={(event) => setSearch(event.target.value)} /></label>
        {matches.length ? <ul className="reverse-place-results" role="list" aria-label="Places">
          {matches.map((name) => <li key={name}>
            <Button type="button" variant="outline" disabled={disabled} onClick={() => {
              onSelect(name);
              setOpen(false);
            }}>{name}</Button>
          </li>)}
        </ul> : <p role="status">{places === undefined ? "Reverse Return places are unavailable."
          : places.length === 0 ? "There are no places available to every selected character."
          : "No matching places."}</p>}
        <div className="actions">
          <Dialog.Close render={<Button type="button" variant="outline" />}>Cancel</Dialog.Close>
        </div>
      </Dialog.Popup>
    </Dialog.Portal>
  </Dialog.Root>;
}

type ReverseCommandProps = {
  members: Character[];
  disabled: boolean;
  send: (changes: ReverseTarget[]) => void;
};

export function ReverseCommand(props: ReverseCommandProps) {
  const { members } = props;
  if (!members.length || !members.every((member) => member.bot_controls === true
    && typeof member.reverse_scrolls === "number" && typeof member.reverse_busy === "boolean")) return null;
  const scope = JSON.stringify([...members].sort((a, b) => a.id - b.id)
    .map(({ id, name, server }) => [id, server, name]));
  return <ReverseForm key={scope} {...props} />;
}

function ReverseForm({ members, disabled, send }: ReverseCommandProps) {
  const [mode, setMode] = useState<Mode>("last_return");
  const [target, setTarget] = useState("");
  const [confirmation, setConfirmation] = useState("");

  const players = sharedReverseChoices(members.map((member) => member.reverse_party_targets)) ?? [];
  const places = sharedReverseChoices(members.map((member) => member.reverse_places));
  const choices = mode === "party_member" ? players : places;
  const needsTarget = mode === "party_member" || mode === "place";
  const selected = choices?.includes(target) ? target : "";
  const unavailable = members.some((m) => !m.online || m.dead === true);
  const busy = members.some((m) => m.reverse_busy === true);
  const noScrolls = members.some((m) => m.reverse_scrolls === 0);
  const ready = !disabled && !unavailable && !busy && !noScrolls && (!needsTarget || selected !== "");
  const changes = members.map((member): ReverseTarget => ({
    character: member.id,
    parameters: {
      mode,
      expected_scrolls: Number(member.reverse_scrolls),
      ...(needsTarget ? { target: selected } : {}),
    },
  }));
  const fingerprint = JSON.stringify(changes);
  const confirming = ready && confirmation === fingerprint;
  useEffect(() => {
    setConfirmation("");
    if (needsTarget && !selected) setTarget("");
  }, [fingerprint, needsTarget, ready, selected]);

  function chooseTarget(name: string) {
    setTarget(name);
    setConfirmation("");
  }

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
          chooseTarget("");
        }}>
          <option value="last_return">{destinations.last_return}</option>
          <option value="last_death">{destinations.last_death}</option>
          <option value="party_member" disabled={!players.length}>{destinations.party_member}</option>
          <option value="place">{destinations.place}</option>
        </select>
      </label>
      {mode === "place" && (
        <ReversePlacePicker places={places} selected={selected} disabled={disabled} onSelect={chooseTarget} />
      )}
      {mode === "party_member" && (
        <label>
          Party member
          <select value={selected} disabled={disabled || !players.length}
            onChange={(event) => chooseTarget(event.target.value)}>
            <option value="">{players.length ? "Choose a destination" : "No party members available"}</option>
            {players.map((choice) => <option key={choice} value={choice}>{choice}</option>)}
          </select>
        </label>
      )}
      {unavailable ? <p>Each character must be online and alive.</p>
        : busy ? <p>A recent Reverse request is still settling.</p>
        : noScrolls && <p>Each character needs a Reverse Return Scroll.</p>}
      {confirming && (
        <p role="status">
          Use one Reverse Return Scroll per character to send {members.map((m) => m.name).join(", ")} to {reverseDestination(mode, selected)}?
        </p>
      )}
      <Button type="submit" variant="outline" disabled={!ready}>
        {confirming ? "Confirm Reverse" : "Review Reverse"}
      </Button>
      {confirming && <Button type="button" variant="outline" onClick={() => setConfirmation("")}>Cancel</Button>}
    </form>
  );
}
