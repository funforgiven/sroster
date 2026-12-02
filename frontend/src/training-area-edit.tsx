import { useContext, useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { ApiError, api, post, type Character } from "./lib/api";
import { commandReceiptStatus } from "./lib/console-events";
import { LiveMeasurementsContext, matchingLiveFrame } from "./lib/live-measurements";
import { useCopy, useLocale } from "./lib/locale";
import { trainingAreaCopy, trainingCoordinate } from "./lib/training-area-copy";
import { profileLabel } from "./native-selection";
import type { SavedTrainingArea } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";

type Position = { region: number; x: number; y: number; z: number };
export type TrainingAreaTarget = { area: SavedTrainingArea | null; profile: string; revision: string;
  position?: Omit<Position, "z"> & { z: number | null } };
type GeometryChanges = {
  operation: "create" | "update";
  name: string;
  position?: Position;
  radius?: number;
  pick_radius?: number;
};
export type AreaManagementChanges =
  | { operation: "rename"; name: string; new_name: string }
  | { operation: "delete"; name: string; remove_linked_conditions?: true };
export type TrainingAreaRequest = {
  action: "edit_training_area";
  request_id: string;
  parameters: { profile: string; expected_revision: string; changes: GeometryChanges | AreaManagementChanges };
};

const fields = {
  region: { min: 1, max: 65_535 },
  x: { min: -1_000_000, max: 1_000_000 },
  y: { min: -1_000_000, max: 1_000_000 },
  z: { min: -1_000_000, max: 1_000_000 },
  radius: { min: 0, max: 1e16 },
  pick_radius: { min: 0, max: 1e16 },
};
type NumericField = keyof typeof fields;
type Draft = Record<NumericField | "name", string>;
const coordinates = ["region", "x", "y", "z"] as const;

function validNumber(field: NumericField, raw: string | number | null | undefined) {
  if (raw == null || (typeof raw === "string" && raw.trim() === "")) return undefined;
  const value = Number(raw);
  const { min, max } = fields[field];
  if (Number.isFinite(value) && value >= min && value <= max
    && (field !== "region" || Number.isInteger(value)) && (field !== "radius" || value > 0)) {
    return value;
  }
}

export function useTrainingPosition(character: Character): Position | undefined {
  const frames = useContext(LiveMeasurementsContext);
  if (!character.online) return;
  const readings = matchingLiveFrame(character, frames.get(character.id))?.position ?? character;
  const [region, x, y, z] = coordinates.map((field) => {
    const measurement = readings[field];
    return typeof measurement === "number" ? validNumber(field, measurement) : undefined;
  });
  if (region !== undefined && x !== undefined && y !== undefined && z !== undefined) {
    return { region, x, y, z };
  }
}

type CoordinateSource = { text: string } | { current: true };

export function previewTrainingCoordinates(id: string, csrf: string, target: TrainingAreaTarget, source: CoordinateSource) {
  return post<Position>(`/api/characters/${encodeURIComponent(id)}/training/coordinates`, csrf,
    { profile: target.profile, area: target.area?.name, expected_revision: target.revision, ...source });
}

function changeDraft(draft: Draft, area: SavedTrainingArea | null): GeometryChanges | undefined {
  const name = area?.name ?? draft.name.trim();
  if (!name || Array.from(name).length > 120) return;
  const change: GeometryChanges = { operation: area ? "update" : "create", name };
  if (!area || coordinates.some((field) => draft[field] !== String(area[field] ?? ""))) {
    const [region, x, y, z] = coordinates.map((field) => validNumber(field, draft[field]));
    if (region === undefined || x === undefined || y === undefined || z === undefined) return;
    if (!area || region !== area.region || x !== area.x || y !== area.y || z !== area.z) {
      change.position = { region, x, y, z };
    }
  }
  for (const field of ["radius", "pick_radius"] as const) {
    if (area && draft[field] === String(area[field] ?? "")) continue;
    const value = validNumber(field, draft[field]);
    if (value === undefined) return;
    if (value !== area?.[field]) change[field] = value;
  }
  if (change.position || change.radius !== undefined || change.pick_radius !== undefined) return change;
}

export function TrainingAreaEditor({ id, character, csrf, target, current, onClose }: {
  id: string; character: Character; csrf: string; target: TrainingAreaTarget; current: boolean; onClose: () => void;
}) {
  const t = useCopy(trainingAreaCopy);
  const locale = useLocale();
  const n = (value: number) => trainingCoordinate(value, locale);
  const { area, profile, revision } = target;
  const position = target.position ?? area;
  const [draft, setDraft] = useState<Draft>(() => ({
    name: area?.name ?? "",
    region: String(position?.region ?? ""), x: String(position?.x ?? ""),
    y: String(position?.y ?? ""), z: String(position?.z ?? ""),
    radius: String(area ? area.radius ?? "" : 50), pick_radius: String(area ? area.pick_radius ?? "" : 50),
  }));
  const [review, setReview] = useState(false);
  const [receipt, setReceipt] = useState<string | null>(null);
  const [attempt, setAttempt] = useState<TrainingAreaRequest | null>(null);
  const [coordinateText, setCoordinateText] = useState("");
  const client = useQueryClient();
  function usePosition(position: Position) {
    setDraft((previous) => ({ ...previous, region: String(position.region), x: String(position.x),
      y: String(position.y), z: String(position.z) }));
    setCoordinateText("");
    setReview(false);
  }
  const preview = useMutation({
    mutationFn: (source: CoordinateSource) => previewTrainingCoordinates(id, csrf, target, source),
    onSuccess: usePosition,
  });
  const save = useMutation({
    mutationFn: (request: TrainingAreaRequest) => post<{ id: string }>(
      `/api/characters/${encodeURIComponent(id)}/commands`, csrf, request,
    ),
    onSuccess: ({ id: result }) => {
      setReceipt(result);
      setAttempt(null);
      setReview(false);
    },
    onError: (error) => {
      if (error instanceof ApiError && error.status < 500) setAttempt(null);
    },
  });
  const receipts = useQuery({
    queryKey: ["training-area-save", receipt], meta: { characterAccess: true }, enabled: receipt !== null,
    queryFn: () => api<{ commands: { id: string; status: string }[] }>(
      `/api/commands/receipts?ids=${encodeURIComponent(receipt!)}`,
    ),
    refetchInterval: (query) => {
      const status = query.state.data?.commands[0]?.status;
      return status == null || status === "queued" || status === "dispatched" ? 1500 : false;
    },
  });
  const status = receipts.data?.commands[0]?.status;
  useEffect(() => {
    if (status === "done") {
      void client.invalidateQueries({ queryKey: ["training", id] });
      void client.invalidateQueries({ queryKey: ["character", id] });
    }
  }, [client, id, status]);

  const changes = changeDraft(draft, area);
  const fieldsLocked = save.isPending || attempt !== null || preview.isPending;
  const needsPreview = coordinateText.trim() !== "";
  return <section className="stack" aria-label={t(area ? "editArea" : "addArea")}>
    <h3>{area ? t("editNamed", { name: area.name }) : t("addArea")}</h3>
    {receipt === null ? <form className="stack" noValidate onSubmit={(event) => {
      event.preventDefault();
      if (!current || !changes || fieldsLocked || needsPreview) return;
      if (!review) {
        setReview(true);
        return;
      }
      const request: TrainingAreaRequest = {
        action: "edit_training_area", request_id: crypto.randomUUID(),
        parameters: { profile, expected_revision: revision, changes },
      };
      setAttempt(request);
      save.mutate(request);
    }}>
      {!area && <label>{t("areaName")}{" "}<input type="text" autoFocus required maxLength={120} value={draft.name}
        disabled={fieldsLocked} onChange={(event) => {
          setDraft({ ...draft, name: event.target.value });
          setReview(false);
        }} /></label>}
      {area && <div className="stack">
        <div className="actions">
          <label>{t("pasteCoordinates")}{" "}<input autoFocus value={coordinateText} maxLength={160} disabled={fieldsLocked}
            placeholder={t("coordinateInput")} aria-describedby="training-coordinate-formats"
            onChange={(event) => { setCoordinateText(event.target.value); preview.reset(); setReview(false); }}
            onKeyDown={(event) => {
              if (event.key !== "Enter") return;
              event.preventDefault();
              if (current && !fieldsLocked && coordinateText.trim()) preview.mutate({ text: coordinateText });
            }} /></label>
          <Button size="sm" type="button" variant="outline" disabled={!current || fieldsLocked || !coordinateText.trim()}
            onClick={() => preview.mutate({ text: coordinateText })}>{t("previewCoordinates")}</Button>
        </div>
        <p id="training-coordinate-formats">{t("coordinateHelp")}</p>
      </div>}
      <div className="actions">
        {(Object.keys(fields) as NumericField[]).map((field) => (
          <label key={field}>{t(field)}{" "}<input type="number" min={fields[field].min}
            max={fields[field].max} step={field === "region" ? "1" : "any"}
            required={!area} value={draft[field]} disabled={fieldsLocked}
            aria-invalid={draft[field] !== "" && (!area || draft[field] !== String(area[field] ?? ""))
              && validNumber(field, draft[field]) === undefined}
            onChange={(event) => {
              setDraft({ ...draft, [field]: event.target.value });
              setReview(false);
            }} /></label>
        ))}
      </div>
      <div className="actions">
        <Button size="sm" type="button" variant="outline" disabled={!current || fieldsLocked}
          onClick={() => preview.mutate({ current: true })}>{t("useCurrentPosition")}</Button>
      </div>
      {preview.error && <p role="alert"><RequestErrorText error={preview.error} /></p>}
      {preview.isSuccess && <p role="status">{t("addedCoordinates")}</p>}
      {!current && <p role="status">{t("staleDraft")}</p>}
      {review && changes && <div className="stack">
        <p>{t("saveTarget", { area: changes.name, name: character.name, server: character.server, profile: profileLabel(profile, locale) })}</p>
        <ul>
          {changes.position && <li>{t("regionPosition", {
            id: String(changes.position.region), x: n(changes.position.x), y: n(changes.position.y), z: n(changes.position.z),
          })}</li>}
          {changes.radius !== undefined && <li>{t("radiusValue", { radius: n(changes.radius) })}</li>}
          {changes.pick_radius !== undefined && <li>{t("pickupValue", { radius: n(changes.pick_radius) })}</li>}
        </ul>
        {!area && <p>{t("inactiveNew")}</p>}
      </div>}
      {save.error && <p role="alert"><RequestErrorText error={save.error} /></p>}
      <div className="actions">
        <Button type="submit" disabled={!current || !changes || fieldsLocked || needsPreview}>
          {t(review ? "confirmSave" : "reviewChange")}
        </Button>
        {review && !fieldsLocked && <Button type="button" variant="outline" onClick={() => setReview(false)}>
          {t("backEdit")}
        </Button>}
        {attempt && save.isError && <Button type="button" variant="outline" disabled={save.isPending}
          onClick={() => save.mutate(attempt)}>{t("retry")}</Button>}
        <Button type="button" variant="outline" onClick={onClose}>{t("closeEditor")}</Button>
      </div>
    </form> : <div className="actions">
      <p role="status">{t("receipt", {
        status: status ? commandReceiptStatus("edit_training_area", status, locale) : t("waitingReceipt"),
      })}</p>
      {receipts.error && <p role="alert">{t("receiptUnavailable")}</p>}
      <Button type="button" variant="outline" onClick={onClose}>{t("closeEditor")}</Button>
    </div>}
  </section>;
}
