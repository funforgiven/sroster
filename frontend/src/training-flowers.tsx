import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { FlowerMap } from "./flower-map";
import type { Character } from "./lib/api";
import { profileLabel } from "./native-selection";
import {
  ProfileSaveFeedback, useProfileSave, useSavedProfileSettings,
  type FlowerPosition, type FlowerSlot, type SavedTrainingFlowers,
} from "./profile-settings";
import { RequestErrorText } from "./request-error-text";

type Choice = { value: string; label: string };
type Spot = ({ kind: "set" } & FlowerPosition) | { kind: "clear" };
type Changes = {
  enabled?: boolean;
  slots?: { slot: number; enabled?: boolean; item?: string; spot?: Spot }[];
};
type Request = {
  action: "edit_training_flowers";
  request_id: string;
  parameters: { profile: string; expected_revision: string; changes: Changes };
};
type PositionDraft = Record<keyof FlowerPosition, string>;
type Draft = Omit<FlowerSlot, "position"> & { position: PositionDraft };

function validPosition(region: number, x: number, y: number) {
  return Number.isInteger(region) && region >= 1 && region <= 65_535
    && Math.abs(x) <= 1_000_000 && Math.abs(y) <= 1_000_000;
}

function currentPosition(character: Character): FlowerPosition | undefined {
  const { region, x, y } = character;
  if (character.online && typeof region === "number" && typeof x === "number" && typeof y === "number"
    && validPosition(region, x, y)) return { region, x, y };
}

function positionText(position: FlowerPosition | null) {
  return position ? `${position.x}, ${position.y} · Region ${position.region}` : "No spot";
}

function positionDraft(position: FlowerPosition | null): PositionDraft {
  return { region: String(position?.region ?? ""), x: String(position?.x ?? ""), y: String(position?.y ?? "") };
}

function parsePosition(draft: PositionDraft): FlowerPosition | null | undefined {
  const parts = [draft.region, draft.x, draft.y];
  if (parts.every((part) => !part.trim())) return null;
  if (parts.some((part) => !part.trim())) return;
  const [region, x, y] = parts.map(Number);
  if (region !== undefined && x !== undefined && y !== undefined && validPosition(region, x, y)) return { region, x, y };
}

function itemName(item: string | null, choices: Choice[]) {
  return choices.find((choice) => choice.value === item)?.label ?? "Unrecognized flower";
}

function mapOrigin(live: FlowerPosition | undefined, slots: (FlowerSlot | null)[]) {
  return live ?? slots.find((slot) => slot?.position)?.position ?? undefined;
}

function FlowerEditor({ sample, choices, character, blocked, save, cancel }: {
  sample: SavedTrainingFlowers; choices: Choice[]; character: Character; blocked: boolean;
  save: (changes: Changes) => void; cancel: () => void;
}) {
  const [enabled, setEnabled] = useState(sample.enabled);
  const [slots, setSlots] = useState<(Draft | null)[]>(() => (sample.slots ?? []).map((slot) =>
    slot && { ...slot, position: positionDraft(slot.position) }));
  const [review, setReview] = useState(false);
  const [picking, setPicking] = useState<number>();
  const positions = slots.map((slot) => slot ? parsePosition(slot.position) : null);
  const plotted = slots.map((slot, index) => slot ? { ...slot, position: positions[index] ?? null } : null);
  const live = currentPosition(character);
  const origin = mapOrigin(live, plotted);
  const changes: Changes = {};
  if (enabled !== null && enabled !== sample.enabled) changes.enabled = enabled;
  const edits = slots.flatMap((slot, index) => {
    const original = sample.slots?.[index];
    const position = positions[index];
    if (!slot || !original || position === undefined) return [];
    const patch: NonNullable<Changes["slots"]>[number] = { slot: index + 1 };
    if (slot.enabled !== original.enabled) patch.enabled = slot.enabled;
    if (slot.item !== null && slot.item !== original.item) patch.item = slot.item;
    if (position?.region !== original.position?.region || position?.x !== original.position?.x
      || position?.y !== original.position?.y) {
      patch.spot = position ? { kind: "set", ...position } : { kind: "clear" };
    }
    return Object.keys(patch).length > 1 ? [patch] : [];
  });
  if (edits.length) changes.slots = edits;
  const invalid = positions.includes(undefined);
  const ready = !blocked && !invalid && Object.keys(changes).length > 0;

  function patchSlot(index: number, patch: Partial<Draft>) {
    setSlots((previous) => previous.map((slot, i) => i === index && slot ? { ...slot, ...patch } : slot));
    setReview(false);
  }

  function place(index: number, position: FlowerPosition | null) {
    patchSlot(index, { position: positionDraft(position) });
    setPicking(undefined);
  }

  return <div className="stack">
    {enabled === null ? <p>The summon switch is unavailable.</p> : <label>
      <input type="checkbox" checked={enabled} disabled={blocked}
        onChange={(event) => { setEnabled(event.target.checked); setReview(false); }} /> Summon flowers in the training area
    </label>}
    {sample.slots === null && <p>This profile has no readable flower slots.</p>}
    {slots.map((slot, index) => (
      <fieldset key={index} disabled={blocked}>
        <legend>Flower {index + 1}</legend>
        {slot ? <div className="actions">
          <label><input type="checkbox" checked={slot.enabled}
            onChange={(event) => patchSlot(index, { enabled: event.target.checked })} /> Enabled</label>
          <label>Item{" "}<select value={slot.item ?? "unknown"}
            onChange={(event) => patchSlot(index, { item: event.target.value })}>
            {slot.item === null && <option value="unknown" disabled>Unrecognized flower</option>}
            {choices.map((choice) => <option value={choice.value} key={choice.value}>{choice.label}</option>)}
          </select></label>
          {(["region", "x", "y"] as const).map((axis) => <label key={axis}>
            {axis === "region" ? "Region" : axis.toUpperCase()}{" "}
            <input type="number" value={slot.position[axis]} step={axis === "region" ? 1 : "any"}
              onChange={(event) => patchSlot(index, { position: { ...slot.position, [axis]: event.target.value } })} />
          </label>)}
          <Button type="button" variant="outline" disabled={!live} onClick={() => live && place(index, live)}>Here</Button>
          <Button type="button" variant="outline" disabled={!origin} aria-pressed={picking === index}
            onClick={() => setPicking((current) => current === index ? undefined : index)}>Map</Button>
          <Button type="button" variant="outline" onClick={() => place(index, null)}>No spot</Button>
        </div> : <p>Saved slot unavailable.</p>}
      </fieldset>
    ))}
    {picking !== undefined && origin && <p role="status">Choose a spot for Flower {picking + 1} in region {origin.region}.</p>}
    {origin && <FlowerMap key={origin.region} origin={origin} live={live} slots={plotted}
      picking={blocked ? undefined : picking} onPlace={blocked ? undefined : place} />}
    {invalid && <p role="alert">Enter a region from 1 to 65,535 and both coordinates within ±1,000,000, or clear the spot.</p>}
    {review ? <section className="stack" aria-label="Review flower settings">
      <h3>Review flower settings</h3>
      <ul>
        {changes.enabled !== undefined && <li>Summon flowers · {changes.enabled ? "On" : "Off"}</li>}
        {edits.map((edit) => <li key={edit.slot}>
          Flower {edit.slot}
          {edit.enabled !== undefined && ` · ${edit.enabled ? "On" : "Off"}`}
          {edit.item !== undefined && ` · ${itemName(edit.item, choices)}`}
          {edit.spot && ` · ${positionText(edit.spot.kind === "set" ? edit.spot : null)}`}
        </li>)}
      </ul>
      <div className="actions">
        <Button type="button" disabled={!ready} onClick={() => { if (ready) save(changes); }}>Confirm save</Button>
        <Button type="button" variant="outline" onClick={() => setReview(false)}>Cancel review</Button>
      </div>
    </section> : <div className="actions">
      <Button type="button" disabled={!ready} onClick={() => { setReview(true); setPicking(undefined); }}>Review changes</Button>
      <Button type="button" variant="outline" onClick={cancel}>Discard changes</Button>
    </div>}
  </div>;
}

export function TrainingFlowers({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const query = useSavedProfileSettings(id, character, "training");
  const client = useQueryClient();
  const save = useProfileSave<Request>(id, csrf, canWrite);
  const [editing, setEditing] = useState<{ profile: string; revision: string } | null>(null);
  const profile = query.data?.profile;
  const revision = query.data?.flower_revision;
  const sample = query.data?.flowers;
  const choices = query.data?.flower_choices ?? [];
  const editable = !query.error && canWrite && character.online && profile != null
    && profile === character.profile && revision != null && revision === character.training_flowers_edit_revision;
  const active = editing?.profile === profile && editing?.revision === revision && editable;
  const live = currentPosition(character);
  const slots = sample?.slots ?? [];
  const origin = mapOrigin(live, slots);

  useEffect(() => {
    if (save.status === "done") void client.invalidateQueries({ queryKey: ["training", id] });
  }, [client, id, save.status]);

  return <section className="panel stack" aria-label="Training flowers">
    <h2>Training flowers</h2>
    {profile != null && <p>{profileLabel(profile)}</p>}
    {query.error ? <p role="alert"><RequestErrorText error={query.error} /></p>
      : !query.data ? <p role="status">Loading saved flower settings…</p>
      : !sample ? <p>Saved flower settings are unavailable from this profile.</p>
      : active && editing ? <FlowerEditor key={editing.revision} sample={sample} choices={choices} character={character}
        blocked={save.blocked} cancel={() => setEditing(null)} save={(changes) => {
          save.submit({ action: "edit_training_flowers", request_id: crypto.randomUUID(), parameters: {
            profile: editing.profile, expected_revision: editing.revision, changes,
          } });
          setEditing(null);
        }} />
      : <>
        <p>Summon flowers · {sample.enabled === null ? "Unavailable" : sample.enabled ? "On" : "Off"}</p>
        {sample.slots === null ? <p>This profile has no readable flower slots.</p> : <ol>
          {slots.map((slot, index) => <li key={index}>{slot
            ? `${itemName(slot.item, choices)} · ${positionText(slot.position)} · ${slot.enabled ? "On" : "Off"}`
            : "Unavailable"}</li>)}
        </ol>}
        {origin && <FlowerMap key={origin.region} origin={origin} live={live} slots={slots} />}
        {editable && <div className="actions"><Button type="button" disabled={save.blocked}
          onClick={() => setEditing({ profile, revision })}>Edit flowers</Button></div>}
      </>}
    {canWrite && <ProfileSaveFeedback save={save} label="Flower settings save" />}
  </section>;
}
