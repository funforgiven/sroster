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
import { RequestErrorText } from "./request-error-text";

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

  return <div className="stack" aria-labelledby="saved-training-heading">
    <h2 id="saved-training-heading" className="sr-only">Saved training areas</h2>
    {query.error ? <p role="alert"><RequestErrorText error={query.error} /></p> : !sample ? (
      <p role="status">Loading saved training areas…</p>
    ) : <div className="workspace-main-side">
      <div className="stack">
        <div className="row">
          <div className="actions">
            {editable && areas && <>
              {areas.length < 128 && <Button type="button" size="sm" disabled={busy}
                onClick={() => setEdit({ area: null, profile, revision, position: livePosition })}>Add area</Button>}
              <Button type="button" size="sm" variant="outline" disabled={busy || !canUseCurrent} onClick={() => {
                if (canUseCurrent) setEdit({ area: activeArea ?? null, profile, revision, position: livePosition });
              }}>Get current</Button>
            </>}
          </div>
          {sample.profile !== null && <small className="muted">{profileLabel(sample.profile)}
            {sample.at !== null && ` · Sampled ${new Date(sample.at * 1000).toLocaleString()}`}</small>}
        </div>
        {areas == null ? <section className="panel empty"><p>Saved training areas are unavailable from this profile.</p></section>
          : !areas.length ? <section className="panel empty"><p>This profile has no saved training areas.</p></section>
          : <div className="stack" role="list" aria-label="Saved training areas">
            {areas.map((area) => {
              const choice = activation?.get(area.name);
              const isSelected = area.name === selectedArea?.name;
              const isActive = area.name === character.camp;
              return (
                <section className="panel training-area-card" data-selected={isSelected || undefined} key={area.name} role="listitem">
                  <div className="row">
                    <div className="actions">
                      <Button type="button" size="sm" variant={isSelected ? "secondary" : "ghost"}
                        aria-label={`Show ${area.name} on the map`}
                        aria-pressed={isSelected}
                        onClick={() => { if (profile != null) setMapSelection({ profile, camp: area.name }); }}>
                        <strong>{area.name}</strong>
                      </Button>
                      {isActive && <span className="badge" data-tone="ok" data-dot>Active</span>}
                      {!isActive && <span className="badge">{area.enabled ? "Enabled" : "Disabled"}</span>}
                      {area.has_script === true && <span className="badge" data-tone="primary">Script</span>}
                    </div>
                    <TrainingAreaActions area={area} editable={editable} canDelete={canDelete(area)} busy={busy}
                      enable={choice ? () => setEnableArea(choice) : choice}
                      onEdit={() => { if (editable) setEdit({ area, profile, revision }); }}
                      onCurrent={editable && area.radius_based && livePosition
                        ? () => setEdit({ area, profile, revision, position: livePosition }) : undefined}
                      onChooseMonster={editable && area.radius_based
                        ? () => setMonsterTarget({ area, profile, revision }) : undefined}
                      onManage={(operation) => { if (editable) setManage({ area, profile, revision, operation }); }}
                      onScript={scriptWritable && area.has_script != null
                        ? () => setScriptTarget({ profile, camp: area.name }) : undefined} />
                  </div>
                  <div className="training-area-meta">
                    <span>Radius <strong>{coordinate(area.radius)}</strong></span>
                    <span>Pick radius <strong>{coordinate(area.pick_radius)}</strong></span>
                    <span>Region <strong>{area.region ?? "—"}</strong></span>
                    <span>Pos <strong>{[area.x, area.y].map(coordinate).join(", ")}</strong></span>
                  </div>
                </section>
              );
            })}
          </div>}
        {livePosition && (
          <small className="muted">
            Character position: X {coordinate(livePosition.x)}, Y {coordinate(livePosition.y)}
          </small>
        )}
      </div>
      <div className="stack">
        {profile != null && selectedArea && <TrainingAreaMap id={id} character={character} profile={profile}
          area={selectedArea.name} sampledAt={sample.at} />}
      </div>
    </div>}
    {monsterTarget && canWrite && <TrainingMonsterPicker id={id} character={character} target={monsterTarget}
      current={editable && monsterTarget.profile === profile && monsterTarget.revision === revision && !save.blocked}
      onPick={(target) => { setEdit(target); setMonsterTarget(null); }} onClose={() => setMonsterTarget(null)} />}
    {edit && <TrainingAreaEditor id={id} character={character} csrf={csrf} target={edit}
      current={editable && edit.profile === profile && edit.revision === revision}
      onClose={() => setEdit(null)} />}
    {enableArea && canWrite && <section className="panel stack" aria-label="Review training area activation">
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
  </div>;
}

export default function CharacterTraining({ children, ...settings }: {
  id: string; character: Character; csrf: string; canWrite: boolean; children: ReactNode;
}) {
  const [view, setView] = useState<(typeof views)[number]>("Training");
  const showAreas = view === "Training";
  return <div className="stack">
    <div className="segmented" role="group" aria-label="Training area views">
      {views.map((name) => (
        <Button key={name} type="button" variant={name === view ? "default" : "outline"}
          aria-pressed={name === view} onClick={() => setView(name)}>{name}</Button>
      ))}
    </div>
    {showAreas && <><SavedTrainingAreas {...settings} /><div className="columns">{children}</div></>}
    {view === "Conditions" && <TrainingConditions {...settings} />}
    {view === "Flowers" && <TrainingFlowers {...settings} />}
    <SavedProfileSettings {...settings} panel="training"
      section={view === "Training" ? "Collision" : view} visible={!showAreas && view !== "Conditions" && view !== "Flowers"} />
    {view === "Script" && <TrainingScript {...settings} />}
  </div>;
}
