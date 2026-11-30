import { useState, type ReactNode } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { profileLabel } from "./native-selection";
import { SavedProfileSettings, useSavedProfileSettings } from "./profile-settings";

const views = ["Training", "Collision", "Options", "Script"] as const;

function coordinate(value: number | null) {
  return value?.toLocaleString(undefined, { maximumFractionDigits: 6 }) ?? "—";
}

function SavedTrainingAreas({ id, character }: { id: string; character: Character }) {
  const query = useSavedProfileSettings(id, character, "training");
  const sample = query.data;
  const areas = sample?.areas;
  return <section className="panel" aria-labelledby="saved-training-heading">
    <h2 id="saved-training-heading">Saved training areas</h2>
    {query.error ? <p role="alert">{query.error.message}</p> : !sample ? (
      <p role="status">Loading saved training areas…</p>
    ) : <>
      {sample.profile !== null && <p>{profileLabel(sample.profile)}
        {sample.at !== null && ` · Sampled ${new Date(sample.at * 1000).toLocaleString()}`}</p>}
      {areas == null ? <p>Saved training areas are unavailable from this profile.</p> : !areas.length ? (
        <p>This profile has no saved training areas.</p>
      ) : <div className="table-scroll">
        <table aria-label="Saved training areas">
          <thead><tr>
            <th>Area</th><th>Saved state</th><th>Region</th><th>X / Y / Z</th>
            <th>Radius</th><th>Pickup radius</th><th>Script</th>
          </tr></thead>
          <tbody>{areas.map((area) => <tr key={area.name}>
            <th scope="row">{area.name}{area.name === character.camp ? " · Active" : ""}</th>
            <td>{area.enabled ? "Enabled" : "Disabled"}</td>
            <td>{area.region ?? "—"}</td>
            <td>{[area.x, area.y, area.z].map(coordinate).join(" / ")}</td>
            <td>{coordinate(area.radius)}</td>
            <td>{coordinate(area.pick_radius)}</td>
            <td>{area.has_script == null ? "—" : area.has_script ? "Assigned" : "None"}</td>
          </tr>)}</tbody>
        </table>
      </div>}
    </>}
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
    {showAreas && <><SavedTrainingAreas id={settings.id} character={settings.character} />{children}</>}
    <SavedProfileSettings {...settings} panel="training"
      section={view === "Training" ? "Collision" : view} visible={!showAreas} />
  </>;
}
