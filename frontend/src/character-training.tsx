import { useEffect, useRef, useState, type ReactNode } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { readableQueryData, type Character } from "./lib/api";
import { characterTabs } from "./lib/character-tabs";
import { useCopy, useLocale } from "./lib/locale";
import { trainingScriptCopy } from "./lib/profile-workflow-copy";
import { trainingAreaCopy, trainingCoordinate } from "./lib/training-area-copy";
import { useCharacterTab } from "./lib/use-character-tab";
import { profileLabel, trainingAreaChoices, type TrainingAreaSelection } from "./native-selection";
import { ProfileSaveFeedback, SavedProfileSettings, useProfileSave, useSavedProfileSettings } from "./profile-settings";
import { previewTrainingCoordinates, TrainingAreaEditor, useTrainingPosition,
  type TrainingAreaRequest, type TrainingAreaTarget } from "./training-area-edit";
import { ReviewAreaManagement, TrainingAreaActions, type AreaManagementTarget } from "./training-area-management";
import { TrainingAreaMap } from "./training-area-map";
import { TrainingConditions } from "./training-conditions";
import { TrainingFlowers } from "./training-flowers";
import { TrainingMonsterPicker, type MonsterAreaTarget } from "./training-monster-picker";
import { TrainingScript, type TrainingScriptTarget } from "./training-script";
import { RequestErrorText } from "./request-error-text";

const views = Object.values(characterTabs.training);
type EnableAreaRequest = { action: "set_training_area"; request_id: string; parameters: TrainingAreaSelection };

function SavedTrainingAreas({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const t = useCopy(trainingAreaCopy);
  const scriptText = useCopy(trainingScriptCopy);
  const locale = useLocale();
  const coordinate = (value: number | null) => trainingCoordinate(value, locale);
  const [edit, setEdit] = useState<TrainingAreaTarget | null>(null);
  const [manage, setManage] = useState<AreaManagementTarget | null>(null);
  const [scriptTarget, setScriptTarget] = useState<TrainingScriptTarget | null>(null);
  const scriptOpener = useRef<HTMLButtonElement>(null);
  const scriptPicker = useRef<HTMLSelectElement>(null);
  const scriptTitle = useRef<HTMLHeadingElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const [mapSelection, setMapSelection] = useState<TrainingScriptTarget | null>(null);
  const [enableArea, setEnableArea] = useState<TrainingAreaSelection | null>(null);
  const [monsterTarget, setMonsterTarget] = useState<MonsterAreaTarget | null>(null);
  const save = useProfileSave<TrainingAreaRequest | EnableAreaRequest>(id, csrf, canWrite);
  const client = useQueryClient();
  const query = useSavedProfileSettings(id, character, "training");
  const sample = readableQueryData(query);
  const areas = sample?.areas;
  const profile = sample?.profile;
  const revision = sample?.area_revision;
  const editable = !query.error && canWrite && character.online && profile != null
    && profile === character.profile && revision != null && revision === character.training_area_edit_revision;
  const scriptWritable = !query.error && canWrite && character.online && profile != null
    && profile === character.profile && revision != null && revision === character.saved_training_script_revision;
  const capturePosition = useMutation({
    mutationFn: (target: TrainingAreaTarget) => previewTrainingCoordinates(id, csrf, target, { current: true }),
    onSuccess: (position, target) => setEdit({ ...target, position }),
  });
  const busy = !!edit || !!manage || !!scriptTarget || !!enableArea || !!monsterTarget || save.blocked
    || capturePosition.isPending;
  const activation = canWrite && !query.error && character.online && profile != null && profile === character.profile
    ? trainingAreaChoices(character) : undefined;
  const liveChoice = enableArea && activation?.get(enableArea.area);
  const enableReady = !!liveChoice && !!enableArea && liveChoice.expected_profile === enableArea.expected_profile
    && liveChoice.expected_camp === enableArea.expected_camp && liveChoice.revision === enableArea.revision && !save.blocked;
  const activeArea = areas?.find((area) => area.name === character.camp);
  const selectedArea = (mapSelection && mapSelection.profile === profile
    ? areas?.find((area) => area.name === mapSelection.camp) : undefined) ?? activeArea ?? areas?.[0];
  const livePosition = useTrainingPosition(character);
  const canUseCurrent = !!livePosition && (activeArea?.radius_based === true
    || (!character.camp && areas != null && areas.length < 128 && areas.every((area) => !area.enabled)));
  const managedArea = areas?.find((area) => area.name === manage?.area.name);
  const canDelete = (area: NonNullable<typeof areas>[number]) => Boolean(areas && areas.length > 1 && !area.enabled
    && character.camp !== area.name && area.management && !area.management.unresolved_reference);
  if (scriptTarget && !canWrite) setScriptTarget(null);

  useEffect(() => {
    if (save.status === "done") {
      void client.invalidateQueries({ queryKey: ["training", id] });
      void client.invalidateQueries({ queryKey: ["character", id] });
    }
  }, [client, id, save.status]);

  return <div className="stack" aria-labelledby="saved-training-heading">
    <h2 id="saved-training-heading" ref={heading} tabIndex={-1} className="sr-only">{t("title")}</h2>
    {!sample && query.error ? <p role="alert"><RequestErrorText error={query.error} /></p> : !sample ? (
      <p role="status">{t("loading")}</p>
    ) : <div className="workspace-main-side">
      <div className="stack">
        <div className="row">
          <div className="actions">
            {editable && areas && <>
              {areas.length < 128 && <Button type="button" size="sm" disabled={busy}
                onClick={() => {
                  capturePosition.reset();
                  setEdit({ area: null, profile, revision, position: livePosition });
                }}>{t("add")}</Button>}
              <Button type="button" size="sm" variant="outline" disabled={busy || !canUseCurrent} onClick={() => {
                if (canUseCurrent) capturePosition.mutate({ area: activeArea ?? null, profile, revision });
              }}>{t("current")}</Button>
            </>}
          </div>
          {sample.profile !== null && <small className="muted">{profileLabel(sample.profile, locale)}
            {sample.at !== null && ` · ${t("sampled", { time: new Date(sample.at * 1000).toLocaleString(locale) })}`}</small>}
        </div>
        {capturePosition.error && <p role="alert"><RequestErrorText error={capturePosition.error} /></p>}
        {edit && edit.area === null && (
          <TrainingAreaEditor id={id} character={character} csrf={csrf} target={edit}
            current={editable && edit.profile === profile && edit.revision === revision}
            onClose={() => setEdit(null)} />
        )}
        {areas == null ? <section className="panel empty"><p>{t("unavailable")}</p></section>
          : !areas.length ? <section className="panel empty"><p>{t("empty")}</p></section>
          : <div className="stack" role="list" aria-label={t("title")}>
            {areas.map((area) => {
              const choice = activation?.get(area.name);
              const isSelected = area.name === selectedArea?.name;
              const isActive = area.name === character.camp;
              const editingHere = edit?.area?.name === area.name;
              const pickingMonsterHere = monsterTarget?.area.name === area.name;
              const enablingHere = enableArea?.area === area.name;
              const managingHere = manage?.area.name === area.name;
              return (
                <section className="panel training-area-card stack" data-selected={isSelected || undefined} key={area.name} role="listitem">
                  <div className="row">
                    <div className="actions">
                      <Button type="button" size="sm" variant={isSelected ? "secondary" : "ghost"}
                        aria-label={t("showOnMap", { name: area.name })}
                        aria-pressed={isSelected}
                        onClick={() => { if (profile != null) setMapSelection({ profile, camp: area.name }); }}>
                        <strong>{area.name}</strong>
                      </Button>
                      {isActive && <span className="badge" data-tone="ok" data-dot>{t("active")}</span>}
                      {!isActive && <span className="badge">{t(area.enabled ? "enabled" : "disabled")}</span>}
                      {area.has_script === true && <span className="badge" data-tone="primary">{t("Script")}</span>}
                    </div>
                  </div>
                  <div className="training-area-meta">
                    <span>{t("compactRadius")} <strong>{coordinate(area.radius)}</strong></span>
                    <span>{t("pick_radius")} <strong>{coordinate(area.pick_radius)}</strong></span>
                    <span>{t("region")} <strong>{area.region ?? "—"}</strong></span>
                    <span>{t("position")} <strong>{[area.x, area.y].map(coordinate).join(", ")}</strong></span>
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
                      ? (origin) => {
                        scriptOpener.current = origin;
                        setScriptTarget({ profile, camp: area.name });
                      } : undefined} />
                  {pickingMonsterHere && monsterTarget && canWrite && (
                    <TrainingMonsterPicker id={id} character={character} target={monsterTarget}
                      current={editable && monsterTarget.profile === profile && monsterTarget.revision === revision && !save.blocked}
                      onPick={(target) => { setEdit(target); setMonsterTarget(null); }} onClose={() => setMonsterTarget(null)} />
                  )}
                  {editingHere && edit && (
                    <TrainingAreaEditor id={id} character={character} csrf={csrf} target={edit}
                      current={editable && edit.profile === profile && edit.revision === revision}
                      onClose={() => setEdit(null)} />
                  )}
                  {enablingHere && enableArea && canWrite && (
                    <div className="stack" role="region" aria-label={t("reviewEnable")}>
                      <h3>{t("enableName", { name: enableArea.area })}</h3>
                      <p>{t("target", { name: character.name, server: character.server, profile: profileLabel(enableArea.expected_profile, locale) })}</p>
                      {!enableReady && <p role="status">{t("staleArea")}</p>}
                      <div className="actions">
                        <Button type="button" disabled={!enableReady} onClick={() => {
                          if (!enableReady) return;
                          save.submit({ action: "set_training_area", request_id: crypto.randomUUID(), parameters: enableArea });
                          setEnableArea(null);
                        }}>{t("confirmEnable")}</Button>
                        <Button type="button" variant="outline" autoFocus onClick={() => setEnableArea(null)}>{t("cancel")}</Button>
                      </div>
                    </div>
                  )}
                  {managingHere && canWrite && !query.error && manage && (
                    <ReviewAreaManagement target={manage} areas={areas ?? []} character={character}
                      current={editable && manage.profile === profile && manage.revision === revision && !save.blocked
                        && !!managedArea?.management && !managedArea.management.unresolved_reference
                        && (manage.operation !== "delete" || canDelete(managedArea))}
                      submit={(changes) => {
                        save.submit({ action: "edit_training_area", request_id: crypto.randomUUID(), parameters: {
                          profile: manage.profile, expected_revision: manage.revision, changes,
                        } });
                        setManage(null);
                      }} cancel={() => setManage(null)} />
                  )}
                </section>
              );
            })}
          </div>}
        {livePosition && (
          <small className="muted">
            {t("positionXY", { x: coordinate(livePosition.x), y: coordinate(livePosition.y) })}
          </small>
        )}
      </div>
      <div className="stack">
        {profile != null && selectedArea && <TrainingAreaMap id={id} character={character} profile={profile}
          area={selectedArea.name} />}
      </div>
    </div>}
    {canWrite && <ProfileSaveFeedback save={save} label={t("change")} />}
    <Dialog.Root open={canWrite && scriptTarget !== null} onOpenChange={(open) => { if (!open) setScriptTarget(null); }}>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog stack"
          initialFocus={() => scriptPicker.current?.disabled === false ? scriptPicker.current : scriptTitle.current}
          finalFocus={() => scriptOpener.current?.isConnected && !scriptOpener.current.disabled ? scriptOpener.current : heading.current}>
          {canWrite && scriptTarget && <>
            <Dialog.Title ref={scriptTitle} tabIndex={-1}>{scriptText("changeNamed", { area: scriptTarget.camp })}</Dialog.Title>
            <Dialog.Description>{scriptText("localHelp")}</Dialog.Description>
            <TrainingScript id={id} character={character} csrf={csrf} canWrite={canWrite}
              target={scriptTarget} picker={scriptPicker} />
          </>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  </div>;
}

export default function CharacterTraining({ children, ...settings }: {
  id: string; character: Character; csrf: string; canWrite: boolean; children: ReactNode;
}) {
  const t = useCopy(trainingAreaCopy);
  const [view, setView] = useCharacterTab(settings.id, "training");
  const showAreas = view === "Training";
  return <div className="stack">
    <div className="segmented" role="group" aria-label={t("views")}>
      {views.map((name) => (
        <Button key={name} type="button" variant="ghost"
          aria-pressed={name === view} onClick={() => setView(name)}>{t(name)}</Button>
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
