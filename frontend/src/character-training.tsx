import { useEffect, useState, type ReactNode } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { profileLabel, trainingAreaChoices, type TrainingAreaSelection } from "./native-selection";
import { ProfileSaveFeedback, SavedProfileSettings, useProfileSave, useSavedProfileSettings } from "./profile-settings";
import { reportedPosition, TrainingAreaEditor, type TrainingAreaRequest, type TrainingAreaTarget } from "./training-area-edit";
import { ReviewAreaManagement, TrainingAreaActions, type AreaManagementTarget } from "./training-area-management";
import { TrainingAreaMap } from "./training-area-map";
import { TrainingConditions } from "./training-conditions";
import { TrainingFlowers } from "./training-flowers";
import { TrainingMonsterPicker, type MonsterAreaTarget } from "./training-monster-picker";
import { TrainingScript, type TrainingScriptTarget } from "./training-script";

const views = ["Training", "Conditions", "Collision", "Options", "Script", "Flowers"] as const;
type EnableAreaRequest = { action: "set_training_area"; request_id: string; parameters: TrainingAreaSelection };

function coordinate(value: number | null) {
  return value?.toLocaleString(undefined, { maximumFractionDigits: 6 }) ?? "—";
}

function SavedTrainingAreas({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const [edit, setEdit] = useState<TrainingAreaTarget | null>(null);
  const [manage, setManage] = useState<AreaManagementTarget | null>(null);
  const [scriptTarget, setScriptTarget] = useState<TrainingScriptTarget | null>(null);
  const [mapSelection, setMapSelection] = useState<TrainingScriptTarget | null>(null);
  const [enableArea, setEnableArea] = useState<TrainingAreaSelection | null>(null);
  const [monsterTarget, setMonsterTarget] = useState<MonsterAreaTarget | null>(null);
  const save = useProfileSave<TrainingAreaRequest | EnableAreaRequest>(id, csrf, canWrite);
  const client = useQueryClient();
  const query = useSavedProfileSettings(id, character, "training");
  const sample = query.data;
  const areas = sample?.areas;
  const profile = sample?.profile;
  const revision = sample?.area_revision;
  const editable = !query.error && canWrite && character.online && profile != null
    && profile === character.profile && revision != null && revision === character.training_area_edit_revision;
  const scriptWritable = !query.error && canWrite && character.online && profile != null
    && profile === character.profile && revision != null && revision === character.saved_training_script_revision;
  const busy = !!edit || !!manage || !!scriptTarget || !!enableArea || !!monsterTarget || save.blocked;
  const activation = canWrite && !query.error && character.online && profile != null && profile === character.profile
    ? trainingAreaChoices(character) : undefined;
  const liveChoice = enableArea && activation?.get(enableArea.area);
  const enableReady = !!liveChoice && !!enableArea && liveChoice.expected_profile === enableArea.expected_profile
    && liveChoice.expected_camp === enableArea.expected_camp && liveChoice.revision === enableArea.revision && !save.blocked;
  const activeArea = areas?.find((area) => area.name === character.camp);
  const selectedArea = (mapSelection && mapSelection.profile === profile
    ? areas?.find((area) => area.name === mapSelection.camp) : undefined) ?? activeArea ?? areas?.[0];
  const livePosition = reportedPosition(character);
  const canUseCurrent = !!livePosition && (activeArea?.radius_based === true
    || (!character.camp && areas != null && areas.length < 128 && areas.every((area) => !area.enabled)));
  const managedArea = areas?.find((area) => area.name === manage?.area.name);
  const canDelete = (area: NonNullable<typeof areas>[number]) => Boolean(areas && areas.length > 1 && !area.enabled
    && character.camp !== area.name && area.management && !area.management.unresolved_reference);

  useEffect(() => {
    if (save.status === "done") {
      void client.invalidateQueries({ queryKey: ["training", id] });
      void client.invalidateQueries({ queryKey: ["character", id] });
    }
  }, [client, id, save.status]);

  return <section className="panel" aria-labelledby="saved-training-heading">
    <h2 id="saved-training-heading">Saved training areas</h2>
    {query.error ? <p role="alert">{query.error.message}</p> : !sample ? (
      <p role="status">Loading saved training areas…</p>
    ) : <>
      {sample.profile !== null && <p>{profileLabel(sample.profile)}
        {sample.at !== null && ` · Sampled ${new Date(sample.at * 1000).toLocaleString()}`}</p>}
      {editable && areas && <div className="actions">
        {areas.length < 128 && <Button type="button" disabled={busy}
          onClick={() => setEdit({ area: null, profile, revision, position: livePosition })}>Add area</Button>}
        <Button type="button" variant="outline" disabled={busy || !canUseCurrent} onClick={() => {
          if (canUseCurrent) setEdit({ area: activeArea ?? null, profile, revision, position: livePosition });
        }}>Get current</Button>
      </div>}
      {areas == null ? <p>Saved training areas are unavailable from this profile.</p> : !areas.length ? (
        <p>This profile has no saved training areas.</p>
      ) : <div className="table-scroll">
        <table aria-label="Saved training areas">
          <thead><tr>
            <th>Area</th><th>Saved state</th><th>Region</th><th>X / Y / Z</th>
            <th>Radius</th><th>Pickup radius</th><th>Script</th><th>Actions</th>
          </tr></thead>
          <tbody>{areas.map((area) => {
            const choice = activation?.get(area.name);
            return <tr key={area.name}>
              <th scope="row"><Button type="button" size="sm" variant={area.name === selectedArea?.name ? "secondary" : "ghost"}
                aria-label={`Show ${area.name} on the map`}
                aria-pressed={area.name === selectedArea?.name}
                onClick={() => { if (profile != null) setMapSelection({ profile, camp: area.name }); }}>
                {area.name}{area.name === character.camp ? " · Active" : ""}</Button></th>
              <td>{area.enabled ? "Enabled" : "Disabled"}</td>
              <td>{area.region ?? "—"}</td>
              <td>{[area.x, area.y, area.z].map(coordinate).join(" / ")}</td>
              <td>{coordinate(area.radius)}</td>
              <td>{coordinate(area.pick_radius)}</td>
              <td>{area.has_script == null ? "—" : area.has_script ? "Assigned" : "None"}</td>
              <td><TrainingAreaActions area={area} editable={editable} canDelete={canDelete(area)} busy={busy}
                enable={choice ? () => setEnableArea(choice) : choice}
                onEdit={() => { if (editable) setEdit({ area, profile, revision }); }}
                onCurrent={editable && area.radius_based && livePosition
                  ? () => setEdit({ area, profile, revision, position: livePosition }) : undefined}
                onChooseMonster={editable && area.radius_based
                  ? () => setMonsterTarget({ area, profile, revision }) : undefined}
                onManage={(operation) => { if (editable) setManage({ area, profile, revision, operation }); }}
                onScript={scriptWritable && area.has_script != null
                  ? () => setScriptTarget({ profile, camp: area.name }) : undefined} />
              </td>
            </tr>;
          })}</tbody>
        </table>
      </div>}
      {profile != null && selectedArea && <TrainingAreaMap id={id} character={character} profile={profile}
        area={selectedArea.name} sampledAt={sample.at} />}
    </>}
    {monsterTarget && canWrite && <TrainingMonsterPicker id={id} character={character} target={monsterTarget}
      current={editable && monsterTarget.profile === profile && monsterTarget.revision === revision && !save.blocked}
      onPick={(target) => { setEdit(target); setMonsterTarget(null); }} onClose={() => setMonsterTarget(null)} />}
    {edit && <TrainingAreaEditor id={id} character={character} csrf={csrf} target={edit}
      current={editable && edit.profile === profile && edit.revision === revision}
      onClose={() => setEdit(null)} />}
    {enableArea && canWrite && <section className="stack" aria-label="Review training area activation">
      <h3>Enable {enableArea.area}</h3>
      <p>{character.name} on {character.server} · {profileLabel(enableArea.expected_profile)}</p>
      {!enableReady && <p role="status">The saved profile or active area changed. Choose the area again.</p>}
      <div className="actions">
        <Button type="button" disabled={!enableReady} onClick={() => {
          if (!enableReady) return;
          save.submit({ action: "set_training_area", request_id: crypto.randomUUID(), parameters: enableArea });
          setEnableArea(null);
        }}>Confirm enable</Button>
        <Button type="button" variant="outline" autoFocus onClick={() => setEnableArea(null)}>Cancel</Button>
      </div>
    </section>}
    {canWrite && !query.error && manage && <ReviewAreaManagement target={manage} areas={areas ?? []} character={character}
      current={editable && manage.profile === profile && manage.revision === revision && !save.blocked
        && !!managedArea?.management && !managedArea.management.unresolved_reference
        && (manage.operation !== "delete" || canDelete(managedArea))}
      submit={(changes) => {
        save.submit({ action: "edit_training_area", request_id: crypto.randomUUID(), parameters: {
          profile: manage.profile, expected_revision: manage.revision, changes,
        } });
        setManage(null);
      }} cancel={() => setManage(null)} />}
    {canWrite && <ProfileSaveFeedback save={save} label="Training area change" />}
    {canWrite && scriptTarget && <TrainingScript id={id} character={character} csrf={csrf} canWrite={canWrite}
      target={scriptTarget} onClose={() => setScriptTarget(null)} />}
  </section>;
}

export default function CharacterTraining({ children, ...settings }: {
  id: string; character: Character; csrf: string; canWrite: boolean; children: ReactNode;
}) {
  const [view, setView] = useState<(typeof views)[number]>("Training");
  const showAreas = view === "Training";
  return <>
    <div className="segmented" role="group" aria-label="Training area views">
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
