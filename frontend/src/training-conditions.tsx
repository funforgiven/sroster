import { useEffect, useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { trainingConditionCopy } from "./lib/profile-workflow-copy";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, useProfileSave, useSavedProfileSettings, type SavedTrainingCondition } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";

type LevelRule = Extract<SavedTrainingCondition, { kind: "level" }>;
type Intent =
  | { operation: "add" | "clear" }
  | { operation: "replace" | "remove"; index: number; previous: LevelRule };
type Change =
  | { operation: "add"; area: string; level: number }
  | { operation: "replace"; index: number; area: string; level: number }
  | { operation: "remove"; index: number }
  | { operation: "clear" };
type Request = {
  action: "edit_training_condition";
  request_id: string;
  parameters: { profile: string; expected_revision: string; changes: Change };
};

export function TrainingConditions({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const locale = useLocale();
  const t = useCopy(trainingConditionCopy);
  const query = useSavedProfileSettings(id, character, "training");
  const save = useProfileSave<Request>(id, csrf, canWrite);
  const [edit, setEdit] = useState<{ intent: Intent; profile: string; revision: string } | null>(null);
  const [area, setArea] = useState("");
  const [level, setLevel] = useState("");
  const [review, setReview] = useState(false);
  const sample = query.data;
  const rules = sample?.conditions;
  const areas = sample?.areas ?? [];
  const profile = sample?.profile;
  const revision = sample?.condition_revision;
  const editable = !query.error && canWrite && character.online && rules != null
    && profile != null && profile === character.profile
    && revision != null && revision === character.training_conditions_edit_revision;
  const current = editable && edit !== null && edit.revision === revision && edit.profile === profile;
  const ruleLevel = Number(level);
  const targetValid = /^[0-9]{1,3}$/.test(level) && ruleLevel >= 1 && ruleLevel <= 255
    && areas.some((target) => target.name === area)
    && !rules?.some((rule) => rule.kind === "level" && rule.area === area && rule.level === ruleLevel);
  const intent = edit?.intent;
  const changingTarget = intent?.operation === "add" || intent?.operation === "replace";

  useEffect(() => {
    if (save.status === "done") setEdit(null);
  }, [save.status]);

  function begin(intent: Intent) {
    if (!editable || profile == null || revision == null || save.blocked || edit !== null) return;
    setEdit({ intent, profile, revision });
    setArea("previous" in intent ? intent.previous.area : areas[0]?.name ?? "");
    setLevel("previous" in intent ? String(intent.previous.level) : "");
    setReview(intent.operation === "remove" || intent.operation === "clear");
  }

  function confirm() {
    if (!edit || !current || !review || save.blocked) return;
    const { intent, profile, revision } = edit;
    let changes: Change;
    if (intent.operation === "add") changes = { operation: "add", area, level: ruleLevel };
    else if (intent.operation === "replace") changes = { operation: "replace", index: intent.index, area, level: ruleLevel };
    else if (intent.operation === "remove") changes = { operation: "remove", index: intent.index };
    else changes = { operation: "clear" };
    if (changingTarget && !targetValid) return;
    save.submit({ action: "edit_training_condition", request_id: crypto.randomUUID(),
      parameters: { profile, expected_revision: revision, changes } });
  }

  return <section className="panel stack" aria-labelledby="saved-training-conditions-heading">
    <h2 id="saved-training-conditions-heading">{t("title")}</h2>
    {query.error ? <p role="alert"><RequestErrorText error={query.error} /></p> : !sample ? <p role="status">{t("loading")}</p>
      : rules == null ? <p>{t("unavailable")}</p> : <>
        {profile != null && <p>{profileLabel(profile, locale)}</p>}
        {editable && <div className="actions">
          <Button type="button" disabled={!areas.length || rules.length >= 128 || !!edit || save.blocked}
            onClick={() => begin({ operation: "add" })}>{t("add")}</Button>
          <Button type="button" variant="outline" disabled={!rules.length || rules.some((rule) => rule.kind !== "level")
            || !!edit || save.blocked} onClick={() => begin({ operation: "clear" })}>{t("clear")}</Button>
        </div>}
        {rules.length ? <div className="table-scroll"><table aria-label={t("saved")}>
          <thead><tr><th scope="col">{t("condition")}</th><th scope="col">{t("changeTo")}</th>
            {editable && <th scope="col">{t("actions")}</th>}</tr></thead>
          <tbody>{rules.map((rule, index) => <tr key={index}>
            <th scope="row">{rule.kind === "level" ? t("levelSummary", { level: rule.level.toLocaleString(locale) }) : t("unsupported")}</th>
            <td>{rule.kind === "level" ? rule.area : "—"}</td>
            {editable && <td>{rule.kind === "level" && <div className="actions">
              <Button type="button" size="sm" variant="outline" disabled={!!edit || save.blocked}
                aria-label={t("editRow", { index: (index + 1).toLocaleString(locale) })}
                onClick={() => begin({ operation: "replace", index, previous: rule })}>{t("edit")}</Button>
              <Button type="button" size="sm" variant="outline" disabled={!!edit || save.blocked}
                aria-label={t("removeRow", { index: (index + 1).toLocaleString(locale) })}
                onClick={() => begin({ operation: "remove", index, previous: rule })}>{t("remove")}</Button>
            </div>}</td>}
          </tr>)}</tbody>
        </table></div> : <p>{t("empty")}</p>}
      </>}
    {edit && <section className="stack" aria-label={t("editor")}>
      {!current && <p role="status">{t("changed")}</p>}
      {changingTarget && !review && <form className="actions" onSubmit={(event) => {
        event.preventDefault();
        if (current && targetValid) setReview(true);
      }}>
        <label>{t("level")}{" "}<input type="number" min={1} max={255} step={1} value={level} disabled={!current}
          onChange={(event) => setLevel(event.target.value)} /></label>
        <label>{t("changeTo")}{" "}<select value={area} disabled={!current} onChange={(event) => setArea(event.target.value)}>
          {areas.map((target) => <option key={target.name} value={target.name}>{target.name}</option>)}
        </select></label>
        <Button type="submit" disabled={!current || !targetValid || save.blocked}>{t("review")}</Button>
      </form>}
      {review && <>
        <h3>{t("reviewTitle")}</h3>
        <p>{character.name} · {profileLabel(edit.profile, locale)}</p>
        <p>{intent?.operation === "clear" ? t("clearPrompt")
          : intent?.operation === "remove" ? t("removePrompt", {
            level: intent.previous.level.toLocaleString(locale), area: intent.previous.area,
          })
          : intent?.operation === "replace" ? t("replacePrompt", {
            oldLevel: intent.previous.level.toLocaleString(locale), oldArea: intent.previous.area,
            level: ruleLevel.toLocaleString(locale), area,
          }) : t("addPrompt", { level: ruleLevel.toLocaleString(locale), area })}</p>
      </>}
      <div className="actions">
        {review && <Button type="button" onClick={confirm}
          disabled={!current || save.blocked || (changingTarget && !targetValid)}>{t("confirm")}</Button>}
        {review && changingTarget && <Button type="button" variant="outline" disabled={save.blocked}
          onClick={() => setReview(false)}>{t("back")}</Button>}
        <Button type="button" variant="outline" disabled={save.pending} onClick={() => setEdit(null)}>{t("close")}</Button>
      </div>
    </section>}
    {canWrite && <ProfileSaveFeedback save={save} label={t("feedback")} />}
  </section>;
}
