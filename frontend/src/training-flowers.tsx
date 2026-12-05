import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { FlowerMap } from "./flower-map";
import { readableQueryData, type Character } from "./lib/api";
import { useCharacterPosition } from "./lib/live-measurements";
import { outdoorRegion } from "./lib/map-coordinates";
import { copyFor, useCopy, useLocale, type Locale } from "./lib/locale";
import { trainingCoordinate } from "./lib/training-area-copy";
import { trainingFlowerCopy } from "./lib/training-flower-copy";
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
type MapAnchor = { position: FlowerPosition; sourceSlot?: number };

function validPosition(region: number, x: number, y: number) {
  return Number.isInteger(region) && region >= 1 && region <= 65_535
    && Math.abs(x) <= 1_000_000 && Math.abs(y) <= 1_000_000;
}

function positionText(position: FlowerPosition | null, locale: Locale) {
  const t = copyFor(trainingFlowerCopy, locale);
  return position ? t("position", { region: t("regionId", { id: String(position.region) }),
    x: trainingCoordinate(position.x, locale), y: trainingCoordinate(position.y, locale),
  }) : t("noSpot");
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

function itemName(item: string | null, choices: Choice[], locale: Locale) {
  const t = copyFor(trainingFlowerCopy, locale);
  if (item === null) return t("unknownItem");
  if (item === "") return t("noFlower");
  return choices.find((choice) => choice.value === item)?.label ?? item;
}

function slotAnchor(position: FlowerPosition, index: number, saved: (FlowerSlot | null)[] | null): MapAnchor {
  const previous = saved?.[index]?.position;
  const exact = previous && previous.region === position.region && previous.x === position.x && previous.y === position.y;
  return { position, sourceSlot: exact ? index + 1 : undefined };
}

function mapOrigin(live: FlowerPosition | undefined, slots: (FlowerSlot | null)[], saved = slots): MapAnchor | undefined {
  if (live) return { position: live };
  for (const [index, slot] of slots.entries()) {
    if (slot?.position) return slotAnchor(slot.position, index, saved);
  }
}

function FlowerEditor({ sample, choices, choicesUnavailable, character, profile, live, blocked, verified, save, cancel }: {
  sample: SavedTrainingFlowers; choices: Choice[]; choicesUnavailable: boolean; character: Character; profile: string;
  live?: FlowerPosition; blocked: boolean; verified: boolean;
  save: (changes: Changes) => void; cancel: () => void;
}) {
  const t = useCopy(trainingFlowerCopy);
  const locale = useLocale();
  const [enabled, setEnabled] = useState(sample.enabled);
  const [slots, setSlots] = useState<(Draft | null)[]>(() => (sample.slots ?? []).map((slot) =>
    slot && { ...slot, position: positionDraft(slot.position) }));
  const [review, setReview] = useState(false);
  const [picking, setPicking] = useState<{ slot: number; anchor: MapAnchor }>();
  const positions = slots.map((slot) => slot ? parsePosition(slot.position) : null);
  const plotted = slots.map((slot, index) => slot ? { ...slot, position: positions[index] ?? null } : null);
  const defaultOrigin = mapOrigin(live, plotted, sample.slots ?? []);
  const origin = picking?.anchor ?? defaultOrigin;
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
  const unavailableChoice = edits.some((edit) => edit.item !== undefined && !choices.some((choice) => choice.value === edit.item));
  const ready = !blocked && !invalid && !unavailableChoice && Object.keys(changes).length > 0;

  function patchSlot(index: number, patch: Partial<Draft>) {
    setSlots((previous) => previous.map((slot, i) => i === index && slot ? { ...slot, ...patch } : slot));
    setReview(false);
  }

  function place(index: number, position: FlowerPosition | null) {
    patchSlot(index, { position: positionDraft(position) });
    setPicking(undefined);
  }

  function selectMap(index: number) {
    const position = positions[index];
    const anchor = position ? slotAnchor(position, index, sample.slots) : defaultOrigin;
    if (anchor) setPicking((current) => current?.slot === index ? undefined : { slot: index, anchor });
  }

  return <div className="stack">
    {enabled === null ? <p>{t("noSwitch")}</p> : <label>
      <input type="checkbox" checked={enabled} disabled={blocked}
        onChange={(event) => { setEnabled(event.target.checked); setReview(false); }} /> {t("summonTraining")}
    </label>}
    {sample.slots === null && <p>{t("noSlots")}</p>}
    {choicesUnavailable && <p role="status">{t("flowerChoicesUnavailable")}</p>}
    {slots.map((slot, index) => (
      <fieldset key={index} disabled={blocked}>
        <legend>{t("slot", { number: (index + 1).toLocaleString(locale) })}</legend>
        {slot ? <div className="actions">
          <label><input type="checkbox" checked={slot.enabled}
            onChange={(event) => patchSlot(index, { enabled: event.target.checked })} /> {t("enabled")}</label>
          <label>{t("item")}{" "}<select value={slot.item ?? "unknown"}
            onChange={(event) => patchSlot(index, { item: event.target.value })}>
            {!choices.some((choice) => choice.value === slot.item) && <option value={slot.item ?? "unknown"} disabled>
              {itemName(slot.item, choices, locale)}
            </option>}
            {choices.map((choice) => <option value={choice.value} key={choice.value}>
              {choice.value === "" ? t("noFlower") : choice.label}
            </option>)}
          </select></label>
          {(["region", "x", "y"] as const).map((axis) => <label key={axis}>
            {t(axis)}{" "}
            <input type="number" value={slot.position[axis]} step={axis === "region" ? 1 : "any"}
              onChange={(event) => patchSlot(index, { position: { ...slot.position, [axis]: event.target.value } })} />
          </label>)}
          <Button type="button" variant="outline" disabled={!live} onClick={() => live && place(index, live)}>{t("here")}</Button>
          <Button type="button" variant="outline" disabled={!positions[index] && !defaultOrigin} aria-pressed={picking?.slot === index}
            onClick={() => selectMap(index)}>{t("map")}</Button>
          <Button type="button" variant="outline" onClick={() => place(index, null)}>{t("noSpot")}</Button>
        </div> : <p>{t("noSlot")}</p>}
      </fieldset>
    ))}
    {picking && <p role="status">{outdoorRegion(picking.anchor.position.x, picking.anchor.position.y) === picking.anchor.position.region
      ? t("selectOutdoorSpot", { number: (picking.slot + 1).toLocaleString(locale) })
      : t("selectSpot", { number: (picking.slot + 1).toLocaleString(locale), id: String(picking.anchor.position.region) })}</p>}
    {origin && <FlowerMap key={JSON.stringify([origin.position.region, picking?.slot, origin.sourceSlot])}
      origin={origin.position} sourceSlot={origin.sourceSlot} reporter={character} profile={profile} live={live} slots={plotted}
      picking={blocked ? undefined : picking?.slot} onPlace={blocked ? undefined : place} />}
    {invalid && <p role="alert">{t("invalidSpot", { maxRegion: (65_535).toLocaleString(locale), maxCoordinate: (1_000_000).toLocaleString(locale) })}</p>}
    {unavailableChoice && <p role="alert">{t("flowerChoiceChanged")}</p>}
    {review ? <section className="stack" aria-label={t("reviewTitle")}>
      <h3>{t("reviewTitle")}</h3>
      <ul>
        {changes.enabled !== undefined && <li>{t("summonState", { state: t(changes.enabled ? "on" : "off") })}</li>}
        {edits.map((edit) => <li key={edit.slot}>
          {t("slot", { number: edit.slot.toLocaleString(locale) })}
          {edit.enabled !== undefined && ` · ${t(edit.enabled ? "on" : "off")}`}
          {edit.item !== undefined && ` · ${itemName(edit.item, choices, locale)}`}
          {edit.spot && ` · ${positionText(edit.spot.kind === "set" ? edit.spot : null, locale)}`}
        </li>)}
      </ul>
      <div className="actions">
        <Button type="button" disabled={!verified || !ready} onClick={() => { if (verified && ready) save(changes); }}>{t("confirm")}</Button>
        <Button type="button" variant="outline" onClick={() => setReview(false)}>{t("cancelReview")}</Button>
      </div>
    </section> : <div className="actions">
      <Button type="button" disabled={!ready} onClick={() => { setReview(true); setPicking(undefined); }}>{t("review")}</Button>
      <Button type="button" variant="outline" onClick={cancel}>{t("discard")}</Button>
    </div>}
  </div>;
}

export function TrainingFlowers({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const t = useCopy(trainingFlowerCopy);
  const locale = useLocale();
  const query = useSavedProfileSettings(id, character, "training");
  const client = useQueryClient();
  const save = useProfileSave<Request>(id, csrf, canWrite);
  const [editing, setEditing] = useState<{ profile: string; revision: string } | null>(null);
  const settings = readableQueryData(query);
  const profile = settings?.profile;
  const revision = settings?.flower_revision;
  const sample = settings?.flowers;
  const choices = settings?.flower_choices ?? [];
  const editable = canWrite && character.online && profile != null
    && profile === character.profile && revision != null && revision === character.training_flowers_edit_revision;
  const active = editing?.profile === profile && editing?.revision === revision && editable;
  const live = useCharacterPosition(character);
  const slots = sample?.slots ?? [];
  const origin = mapOrigin(live, slots);

  useEffect(() => {
    if (save.status === "done") void client.invalidateQueries({ queryKey: ["training", id] });
  }, [client, id, save.status]);

  return <section className="panel stack" aria-label={t("title")}>
    <h2>{t("title")}</h2>
    {profile != null && <p>{profileLabel(profile, locale)}</p>}
    {!settings && query.error ? <p role="alert"><RequestErrorText error={query.error} /></p>
      : !settings ? <p role="status">{t("loading")}</p>
      : !sample ? <p>{t("noSettings")}</p>
      : active && editing ? <FlowerEditor key={editing.revision} sample={sample} choices={choices} character={character}
        choicesUnavailable={settings?.flower_choice_source === "unavailable"} profile={editing.profile} live={live}
        blocked={save.blocked} verified={!query.isError} cancel={() => setEditing(null)} save={(changes) => {
          save.submit({ action: "edit_training_flowers", request_id: crypto.randomUUID(), parameters: {
            profile: editing.profile, expected_revision: editing.revision, changes,
          } });
          setEditing(null);
        }} />
      : <>
        <p>{t("summonState", { state: t(sample.enabled === null ? "unavailable" : sample.enabled ? "on" : "off") })}</p>
        {sample.slots === null ? <p>{t("noSlots")}</p> : <ol>
          {slots.map((slot, index) => <li key={index}>{slot
            ? `${itemName(slot.item, choices, locale)} · ${positionText(slot.position, locale)} · ${t(slot.enabled ? "on" : "off")}`
            : t("unavailable")}</li>)}
        </ol>}
        {origin && <FlowerMap key={JSON.stringify([origin.position.region, origin.sourceSlot])}
          origin={origin.position} sourceSlot={origin.sourceSlot} reporter={character} profile={profile} live={live} slots={slots} />}
        {editable && <div className="actions"><Button type="button" disabled={save.blocked}
          onClick={() => setEditing({ profile, revision })}>{t("edit")}</Button></div>}
      </>}
    {canWrite && <ProfileSaveFeedback save={save} label={t("receipt")} />}
  </section>;
}
