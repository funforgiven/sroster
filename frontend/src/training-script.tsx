import { useEffect, useId, useState, type Ref } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { skipToken, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { readableQueryData, api, type Character } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { trainingScriptCopy } from "./lib/profile-workflow-copy";
import { useSession } from "./lib/session";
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
type Source = { kind: "remove" } | { kind: "copy" | "assign"; name: string };
type Review = { assignment: Assignment; source: Source; character: Pick<Character, "id" | "name"> };

export function TrainingScript({ id, character, csrf, canWrite, target, picker }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
  target?: TrainingScriptTarget; picker?: Ref<HTMLSelectElement>;
}) {
  const heading = useId();
  const locale = useLocale();
  const t = useCopy(trainingScriptCopy);
  const [areaName, setAreaName] = useState<string>();
  const [selected, setSelected] = useState("");
  const [review, setReview] = useState<Review>();
  const client = useQueryClient();
  const cacheScope = useSession(false).data?.cache_scope;
  const save = useProfileSave<Request>(id, csrf, canWrite);
  const profile = typeof character.profile === "string" ? character.profile : null;
  const advertised = typeof character.saved_training_script_revision === "string" ? character.saved_training_script_revision : null;
  const saved = !!target || advertised !== null;
  const query = useSavedProfileSettings(id, character, "training", saved && canWrite);
  const sample = readableQueryData(query);
  const areas = sample?.areas?.filter((area) => area.has_script != null) ?? [];
  const area = areas.find((row) => row.name === (target?.camp ?? areaName ?? character.camp))
    ?? (target || areaName !== undefined ? undefined : areas[0]);
  const camp = saved ? area?.name : character.camp;
  const revision = saved
    ? advertised !== null && sample?.area_revision === advertised && sample?.profile === profile
      && (!target || target.profile === profile) ? advertised : null
    : typeof character.training_script_revision === "string" ? character.training_script_revision : null;
  const eligible = canWrite && character.online && profile !== null && !!camp && revision !== null;
  const library = useRouteLibrary(character.id, eligible);
  const libraryData = readableQueryData(library);
  const libraryScripts = libraryData?.scripts ?? [];
  const entry = libraryScripts.find((script) => String(script.id) === selected);
  const localChoices = saved ? sample?.local_scripts ?? [] : [];
  const savedScripts = saved ? sample?.saved_area_scripts ?? [] : [];
  const savedAreaChoices = savedScripts.filter((choice) => choice.label !== camp);
  const assignment = savedScripts.find((choice) => choice.label === camp)?.assignment;
  const assignedLocal = assignment?.kind === "local" ? localChoices.find((choice) => choice.id === assignment.id) : undefined;
  const assignedName = assignment?.kind === "inline" ? t("inlineScript") : assignedLocal?.label;
  const local = localChoices.find((choice) => choice.id !== assignedLocal?.id && `local:${choice.id}` === selected);
  const savedArea = savedAreaChoices.find((choice) => `area:${choice.id}` === selected);
  const nativeChoice = local ?? savedArea;
  const route = useQuery({
    queryKey: ["training-script-source", cacheScope, character.id, entry?.id, character.training_named_gates === true],
    meta: { characterAccess: true },
    enabled: eligible && !!entry && !!cacheScope,
    queryFn: entry && cacheScope ? ({ signal }) => api<{ training_compatible: boolean; training_requires_publisher_update?: boolean }>(
      `/api/characters/${encodeURIComponent(id)}/routes/${entry.id}`, { signal, cacheScope },
    ) : skipToken,
  });

  useEffect(() => {
    if (save.status === "done") {
      setSelected("");
      void client.invalidateQueries({ queryKey: ["training", id] });
      void client.invalidateQueries({ queryKey: ["character", id] });
    }
  }, [client, id, save.status]);

  const clear = saved && area?.has_script === true && selected === "clear";
  const currentSelection = clear || nativeChoice || entry ? selected : "";
  const libraryScript = entry && !route.error && route.data?.training_compatible === true ? entry : undefined;
  const scriptId = clear || nativeChoice ? null : libraryScript?.id;
  const source: Source | undefined = clear ? { kind: "remove" }
    : savedArea ? { kind: "copy", name: savedArea.label }
    : local ? { kind: "assign", name: local.label }
    : libraryScript ? { kind: "assign", name: libraryScript.name } : undefined;
  const proposed: Assignment | undefined = eligible && scriptId !== undefined ? {
    profile, camp, expected_revision: revision, script_id: scriptId, scope: saved ? "saved" : undefined,
    local_script_id: nativeChoice?.id,
  } : undefined;
  const prior = review?.assignment;
  const current = review?.character.id === character.id && prior && proposed
    && proposed.profile === prior.profile && proposed.camp === prior.camp
    && proposed.expected_revision === prior.expected_revision && proposed.script_id === prior.script_id
    && proposed.scope === prior.scope && proposed.local_script_id === prior.local_script_id;
  const confirmed = current && !query.isError ? prior : undefined;
  const [beforeMap, afterMap] = t("noScripts").split("{map}");

  return <section className={target ? "stack" : "panel stack"} aria-labelledby={target ? undefined : heading}>
    {!target && <h2 id={heading}>{t("title")}</h2>}
    {eligible ? <p>{t("target", { server: character.server, profile: profileLabel(profile, locale), area: camp })}</p>
      : saved && query.error ? <p role="alert"><RequestErrorText error={query.error} /></p>
      : <p>{t(saved && canWrite && query.isFetching ? "loadingAreas" : "unavailable")}</p>}
    {canWrite && saved && !target && revision !== null && areas.length > 0 && <label>{t("area")}{" "}
      <select value={area?.name ?? ""} disabled={save.blocked} onChange={(event) => {
        setAreaName(event.target.value);
        setSelected("");
        setReview(undefined);
      }}>
        {!area && <option value="">{t("chooseArea")}</option>}
        {areas.map((option) => <option key={option.name} value={option.name}>{option.name}</option>)}
      </select>
    </label>}
    {eligible && <>
      {saved && !assignedName && <p>{t(area?.has_script ? "assigned" : "unassigned")}</p>}
      <label>{t("walkScript")}{" "}
        <select ref={picker} value={currentSelection} disabled={save.blocked} onChange={(event) => {
          setSelected(event.target.value);
          setReview(undefined);
        }}>
          <option value="">{assignedName ? t("currentScript", { script: assignedName })
            : saved && area?.has_script === false ? t("noScript") : t("chooseScript")}</option>
          {area?.has_script === true && <option value="clear">{t("noScript")}</option>}
          {localChoices.length > 0 && <optgroup label={t("localGroup")}>
            {localChoices.map((option) => <option key={option.id} value={`local:${option.id}`} disabled={option.id === assignedLocal?.id}>
              {option.label}</option>)}
          </optgroup>}
          {savedAreaChoices.length > 0 && <optgroup label={t("areaGroup")}>
            {savedAreaChoices.map((option) => <option key={option.id} value={`area:${option.id}`}>{option.label}</option>)}
          </optgroup>}
          {libraryScripts.length > 0 && <optgroup label={t("libraryGroup")}>
            {libraryScripts.map((option) => <option key={option.id} value={option.id}>{option.name}</option>)}
          </optgroup>}
        </select>
      </label>
      {!libraryData && library.error ? <p role="alert"><RequestErrorText error={library.error} /></p>
        : !libraryData ? <p role="status">{t("loadingScripts")}</p>
          : libraryData.scripts.length === 0 && localChoices.length === 0 && savedAreaChoices.length === 0 && <p>
            {beforeMap}<Link to="/characters/$id" params={{ id }} search={{ panel: "map" }}>{t("characterMap")}</Link>{afterMap}
          </p>}
      {route.error && <p role="alert"><RequestErrorText error={route.error} /></p>}
      {entry && route.data?.training_compatible === false && <p role="status">
        {route.data.training_requires_publisher_update
          ? <RequestErrorText error="Named teleports require a saved training area and an updated Sroster plugin." />
          : t("incompatible")}
      </p>}
    </>}
    {canWrite && review && <>
      <p>{t(review.source.kind === "remove" ? "removePrompt" : review.source.kind === "copy" ? "copyPrompt" : "assignPrompt", {
        area: review.assignment.camp, character: review.character.name, profile: profileLabel(review.assignment.profile, locale),
        ...(review.source.kind === "remove" ? {} : { script: review.source.name }),
      })}</p>
      {!current && <p role="status">{t("changed")}</p>}
    </>}
    <div className="actions">
      {canWrite && review ? <>
        <Button type="button" disabled={!confirmed || save.blocked} onClick={() => {
          if (!confirmed) return;
          save.submit({ action: "assign_training_script", request_id: crypto.randomUUID(), parameters: confirmed });
          setReview(undefined);
        }}>{t(review.source.kind === "remove" ? "confirmRemoval" : "confirmAssignment")}</Button>
        <Button type="button" variant="outline" disabled={save.blocked} onClick={() => setReview(undefined)}>{t("cancelReview")}</Button>
      </> : eligible && <Button type="button" disabled={!proposed || !source || save.blocked} onClick={() => {
        if (proposed && source) setReview({
          assignment: proposed, source, character: { id: character.id, name: character.name },
        });
      }}>
        {t(clear ? "reviewRemoval" : "reviewAssignment")}
      </Button>}
      {target && <Dialog.Close render={<Button type="button" variant="outline" />}>{t("close")}</Dialog.Close>}
    </div>
    {canWrite && <ProfileSaveFeedback save={save} label={t("feedback")} />}
  </section>;
}
