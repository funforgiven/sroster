import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, useProfileSave, useSavedProfileSettings } from "./profile-settings";
import { useRouteLibrary } from "./route-library";
import { RequestErrorText } from "./request-error-text";

export type TrainingScriptTarget = { profile: string; camp: string };
type Assignment = TrainingScriptTarget & {
  expected_revision: string;
  script_id: number | null;
  local_script_id?: string;
  scope?: "saved";
};
type Request = { action: "assign_training_script"; request_id: string; parameters: Assignment };

export function TrainingScript({ id, character, csrf, canWrite, target, onClose }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
  target?: TrainingScriptTarget; onClose?: () => void;
}) {
  const [areaName, setAreaName] = useState<string>();
  const [selected, setSelected] = useState("");
  const [review, setReview] = useState<Assignment>();
  const client = useQueryClient();
  const save = useProfileSave<Request>(id, csrf, canWrite);
  const profile = typeof character.profile === "string" ? character.profile : null;
  const advertised = typeof character.saved_training_script_revision === "string" ? character.saved_training_script_revision : null;
  const saved = !!target || advertised !== null;
  const query = useSavedProfileSettings(id, character, "training", saved && canWrite);
  const sample = query.data;
  const areas = sample?.areas?.filter((area) => area.has_script != null) ?? [];
  const area = areas.find((row) => row.name === (target?.camp ?? areaName ?? character.camp))
    ?? (target || areaName !== undefined ? undefined : areas[0]);
  const camp = saved ? area?.name : character.camp;
  const revision = saved
    ? advertised !== null && sample?.area_revision === advertised && sample?.profile === profile
      && (!target || target.profile === profile) && !query.error ? advertised : null
    : typeof character.training_script_revision === "string" ? character.training_script_revision : null;
  const eligible = canWrite && character.online && profile !== null && !!camp && revision !== null;
  const library = useRouteLibrary(character.id, eligible);
  const entry = library.error ? undefined : library.data?.scripts.find((script) => String(script.id) === selected);
  const localChoices = saved ? sample?.local_scripts ?? [] : [];
  const savedAreaChoices = saved ? sample?.saved_area_scripts?.filter((choice) => choice.label !== camp) ?? [] : [];
  const local = localChoices.find((choice) => `local:${choice.id}` === selected);
  const savedArea = savedAreaChoices.find((choice) => `area:${choice.id}` === selected);
  const nativeChoice = local ?? savedArea;
  const route = useQuery({
    queryKey: ["training-script-source", character.id, entry?.id],
    meta: { characterAccess: true },
    enabled: eligible && !!entry,
    queryFn: () => api<{ training_compatible: boolean }>(
      `/api/characters/${encodeURIComponent(id)}/routes/${entry!.id}`,
    ),
  });

  useEffect(() => {
    if (save.status === "done") {
      void client.invalidateQueries({ queryKey: ["training", id] });
      void client.invalidateQueries({ queryKey: ["character", id] });
    }
  }, [client, id, save.status]);

  const clear = saved && area?.has_script === true && selected === "clear";
  const scriptId = clear || nativeChoice ? null : entry && !route.error && route.data?.training_compatible === true ? entry.id : undefined;
  const proposed: Assignment | undefined = eligible && scriptId !== undefined ? {
    profile, camp, expected_revision: revision, script_id: scriptId, scope: saved ? "saved" : undefined,
    local_script_id: nativeChoice?.id,
  } : undefined;
  const current = review && proposed && proposed.profile === review.profile && proposed.camp === review.camp
    && proposed.expected_revision === review.expected_revision && proposed.script_id === review.script_id
    && proposed.scope === review.scope && proposed.local_script_id === review.local_script_id;
  const confirmed = current ? review : undefined;
  const removing = review?.script_id === null && review.local_script_id === undefined;

  return <section className="panel stack" aria-labelledby="training-script-heading">
    <h2 id="training-script-heading">Training walk script</h2>
    {eligible ? <p>{character.server} · {profileLabel(profile)} · {camp}</p>
      : saved && query.error ? <p role="alert"><RequestErrorText error={query.error} /></p>
      : <p>{saved && canWrite && query.isFetching ? "Loading saved areas…" : "Script changes are unavailable for this area."}</p>}
    {canWrite && saved && !target && revision !== null && areas.length > 0 && <label>Saved area{" "}
      <select value={area?.name ?? ""} disabled={save.blocked} onChange={(event) => {
        setAreaName(event.target.value);
        setSelected("");
        setReview(undefined);
      }}>
        {!area && <option value="">Choose an area</option>}
        {areas.map((option) => <option key={option.name} value={option.name}>{option.name}</option>)}
      </select>
    </label>}
    {eligible && <>
      {saved && <p>{area?.has_script ? "A script is assigned." : "No script is assigned."}</p>}
      {(area?.has_script === true || (library.data?.scripts.length ?? 0) > 0 || localChoices.length > 0
        || savedAreaChoices.length > 0) && <label>Walk script{" "}
        <select autoFocus={!!target} value={selected} disabled={save.blocked} onChange={(event) => {
          setSelected(event.target.value);
          setReview(undefined);
        }}>
          <option value="">Choose a script</option>
          {area?.has_script === true && <option value="clear">No script</option>}
          {localChoices.length > 0 && <optgroup label="On the phBot PC">
            {localChoices.map((option) => <option key={option.id} value={`local:${option.id}`}>{option.label}</option>)}
          </optgroup>}
          {savedAreaChoices.length > 0 && <optgroup label="From other saved areas">
            {savedAreaChoices.map((option) => <option key={option.id} value={`area:${option.id}`}>{option.label}</option>)}
          </optgroup>}
          {!!library.data?.scripts.length && <optgroup label="From your library">
            {library.data.scripts.map((option) => <option key={option.id} value={option.id}>{option.name}</option>)}
          </optgroup>}
        </select>
      </label>}
      {library.error ? <p role="alert"><RequestErrorText error={library.error} /></p>
        : !library.data ? <p role="status">Loading saved scripts…</p>
          : library.data.scripts.length === 0 && localChoices.length === 0 && savedAreaChoices.length === 0 && <p>
            Save a walk script from the <Link to="/characters/$id" params={{ id }} search={{ panel: "map" }}>character map</Link>.
          </p>}
      {route.error && <p role="alert"><RequestErrorText error={route.error} /></p>}
      {entry && route.data?.training_compatible === false &&
        <p role="status">This script contains commands outside the supported walk, wait and teleport format.</p>}
      {review && <p>
        {removing ? "Clear the walk script for" : savedArea ? `Copy the walk script from ${savedArea.label} to`
          : `Assign ${local?.label ?? entry?.name ?? "the selected script"} to`}
        {" "}{review.camp} on {character.name} in {profileLabel(review.profile)}.
        {!current && " The target changed. Review the current area again."}
      </p>}
    </>}
    <div className="actions">
      {confirmed ? <>
        <Button type="button" disabled={save.blocked} onClick={() => {
          save.submit({ action: "assign_training_script", request_id: crypto.randomUUID(), parameters: confirmed });
          setReview(undefined);
        }}>{removing ? "Confirm removal" : "Confirm assignment"}</Button>
        <Button type="button" variant="outline" disabled={save.blocked} onClick={() => setReview(undefined)}>Cancel review</Button>
      </> : eligible && <Button type="button" disabled={!proposed || save.blocked} onClick={() => setReview(proposed)}>
        {clear ? "Review removal" : "Review assignment"}
      </Button>}
      {onClose && <Button type="button" variant="outline" onClick={onClose}>Close script editor</Button>}
    </div>
    {canWrite && <ProfileSaveFeedback save={save} label="Walk script change" />}
  </section>;
}
