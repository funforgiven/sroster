import { Dialog } from "@base-ui/react/dialog";
import { useEffect, useRef, useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { reverseCopy, reverseDestination, reverseDestinationCopy } from "./lib/gameplay-copy";
import { useCopy, useLocale } from "./lib/locale";
import { matchReversePlaces, sharedReverseChoices } from "./lib/reverse-destinations";

type Mode = keyof typeof reverseDestinationCopy;
export type ReverseParameters = { mode: Mode; expected_scrolls: number; target?: string };
export type ReverseTarget = { character: number; parameters: ReverseParameters };

function ReversePlacePicker({ places, selected, disabled, onSelect }: {
  places: string[] | undefined;
  selected: string;
  disabled: boolean;
  onSelect: (name: string) => void;
}) {
  const t = useCopy(reverseCopy);
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const searchField = useRef<HTMLInputElement>(null);
  const matches = matchReversePlaces(places ?? [], search);

  return <Dialog.Root open={open} onOpenChange={(next) => {
    if (next) setSearch("");
    setOpen(next);
  }}>
    <Dialog.Trigger render={<Button type="button" variant="outline" disabled={disabled} />}>
      {selected || t("pickPlace")}
    </Dialog.Trigger>
    <Dialog.Portal>
      <Dialog.Backdrop className="pin-backdrop" />
      <Dialog.Popup className="panel pin-dialog stack" initialFocus={searchField}>
        <Dialog.Title>{t("pickPlace")}</Dialog.Title>
        <Dialog.Description>{t("pickHelp")}</Dialog.Description>
        <label>{t("search")}{" "}<input ref={searchField} type="search" value={search}
          onChange={(event) => setSearch(event.target.value)} /></label>
        {matches.length ? <ul className="reverse-place-results" role="list" aria-label={t("places")}>
          {matches.map((name) => <li key={name}>
            <Button type="button" variant="outline" disabled={disabled} onClick={() => {
              onSelect(name);
              setOpen(false);
            }}>{name}</Button>
          </li>)}
        </ul> : <p role="status">{t(places === undefined ? "unavailable" : places.length === 0 ? "noShared" : "noMatch")}</p>}
        <div className="actions">
          <Dialog.Close render={<Button type="button" variant="outline" />}>{t("cancel")}</Dialog.Close>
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
  const t = useCopy(reverseCopy);
  const locale = useLocale();
  const destination = useCopy(reverseDestinationCopy);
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
    <form className="actions" aria-label={t("return")} onSubmit={(event) => {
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
        {t("destination")}
        <select value={mode} disabled={disabled} onChange={(event) => {
          setMode(event.target.value as Mode);
          chooseTarget("");
        }}>
          <option value="last_return">{destination("last_return")}</option>
          <option value="last_death">{destination("last_death")}</option>
          <option value="party_member" disabled={!players.length}>{destination("party_member")}</option>
          <option value="place">{destination("place")}</option>
        </select>
      </label>
      {mode === "place" && (
        <ReversePlacePicker places={places} selected={selected} disabled={disabled} onSelect={chooseTarget} />
      )}
      {mode === "party_member" && (
        <label>
          {t("partyMember")}
          <select value={selected} disabled={disabled || !players.length}
            onChange={(event) => chooseTarget(event.target.value)}>
            <option value="">{t(players.length ? "choose" : "noParty")}</option>
            {players.map((choice) => <option key={choice} value={choice}>{choice}</option>)}
          </select>
        </label>
      )}
      {unavailable ? <p>{t("online")}</p>
        : busy ? <p>{t("busy")}</p>
        : noScrolls && <p>{t("noScroll")}</p>}
      {confirming && (
        <p role="status">
          {t("prompt", {
            names: new Intl.ListFormat(locale).format(members.map((m) => m.name)),
            destination: reverseDestination(mode, selected, locale),
          })}
        </p>
      )}
      <Button type="submit" variant="outline" disabled={!ready}>
        {t(confirming ? "confirm" : "review")}
      </Button>
      {confirming && <Button type="button" variant="outline" onClick={() => setConfirmation("")}>{t("cancel")}</Button>}
    </form>
  );
}
