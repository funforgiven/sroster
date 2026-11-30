import { useState, type ReactNode } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { profileLabel } from "./native-selection";
import { SavedProfileSettings, useSavedProfileSettings } from "./profile-settings";
import { TrainingAreaEditor, type TrainingAreaTarget } from "./training-area-edit";
import { TrainingConditions } from "./training-conditions";
import { TrainingFlowers } from "./training-flowers";
import { TrainingScript } from "./training-script";

const views = ["Training", "Conditions", "Collision", "Options", "Script", "Flowers"] as const;

function coordinate(value: number | null) {
  return value?.toLocaleString(undefined, { maximumFractionDigits: 6 }) ?? "—";
}

function SavedTrainingAreas({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const [edit, setEdit] = useState<TrainingAreaTarget | null>(null);
  const query = useSavedProfileSettings(id, character, "training");
  const sample = query.data;
  const areas = sample?.areas;
  const profile = sample?.profile;
  const revision = sample?.area_revision;
  const editable = !query.error && canWrite && character.online && profile != null
    && profile === character.profile && revision != null && revision === character.training_area_edit_revision;
  return <section className="panel" aria-labelledby="saved-training-heading">
    <h2 id="saved-training-heading">Saved training areas</h2>
    {query.error ? <p role="alert">{query.error.message}</p> : !sample ? (
      <p role="status">Loading saved training areas…</p>
    ) : <>
      {sample.profile !== null && <p>{profileLabel(sample.profile)}
        {sample.at !== null && ` · Sampled ${new Date(sample.at * 1000).toLocaleString()}`}</p>}
      {editable && areas && areas.length < 128 && <Button type="button" disabled={edit !== null}
        onClick={() => setEdit({ area: null, profile, revision })}>Add area</Button>}
      {areas == null ? <p>Saved training areas are unavailable from this profile.</p> : !areas.length ? (
        <p>This profile has no saved training areas.</p>
      ) : <div className="table-scroll">
        <table aria-label="Saved training areas">
          <thead><tr>
            <th>Area</th><th>Saved state</th><th>Region</th><th>X / Y / Z</th>
            <th>Radius</th><th>Pickup radius</th><th>Script</th>{editable && <th>Actions</th>}
          </tr></thead>
          <tbody>{areas.map((area) => <tr key={area.name}>
            <th scope="row">{area.name}{area.name === character.camp ? " · Active" : ""}</th>
            <td>{area.enabled ? "Enabled" : "Disabled"}</td>
            <td>{area.region ?? "—"}</td>
            <td>{[area.x, area.y, area.z].map(coordinate).join(" / ")}</td>
            <td>{coordinate(area.radius)}</td>
            <td>{coordinate(area.pick_radius)}</td>
            <td>{area.has_script == null ? "—" : area.has_script ? "Assigned" : "None"}</td>
            {editable && <td>{area.radius_based && <Button type="button" size="sm" variant="outline"
              aria-label={`Edit ${area.name}`} disabled={edit !== null}
              onClick={() => setEdit({ area, profile, revision })}>Edit</Button>}</td>}
          </tr>)}</tbody>
        </table>
      </div>}
    </>}
    {edit && <TrainingAreaEditor id={id} character={character} csrf={csrf} target={edit}
      current={editable && edit.profile === profile && edit.revision === revision}
      onClose={() => setEdit(null)} />}
  </section>;
}

export default function CharacterTraining({ children, ...settings }: {
  id: string; character: Character; csrf: string; canWrite: boolean; children: ReactNode;
}) {
  const [view, setView] = useState<(typeof views)[number]>("Training");
  const showAreas = view === "Training";
  return <>
    <div className="actions" role="group" aria-label="Training area views">
      {views.map((name) => (
        <Button key={name} type="button" variant={name === view ? "default" : "outline"}
          aria-pressed={name === view} onClick={() => setView(name)}>{name}</Button>
      ))}
    </div>
    {showAreas && <><SavedTrainingAreas {...settings} />{children}</>}
    {view === "Conditions" && <TrainingConditions {...settings} />}
    {view === "Flowers" && <TrainingFlowers {...settings} />}
    <SavedProfileSettings {...settings} panel="training"
      section={view === "Training" ? "Collision" : view} visible={!showAreas && view !== "Conditions" && view !== "Flowers"} />
    {view === "Script" && <TrainingScript {...settings} />}
  </>;
}
