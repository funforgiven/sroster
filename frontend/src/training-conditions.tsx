import { useEffect, useRef, useState } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { Button } from "./components/ui/button";
import { readableQueryData, type Character } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { trainingConditionCopy } from "./lib/profile-workflow-copy";
import { trainingConditionChange, trainingConditionLimit, type ConditionChange, type ConditionIntent } from "./lib/training-condition-edit";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, useProfileSave, useSavedProfileSettings, type TrainingConditionType } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";

const legacyConditionType: TrainingConditionType = { kind: "level", min: 1, max: 255, default: 1 };
type Draft = { character: string; intent: ConditionIntent; profile: string; revision: string; kind: TrainingConditionType["kind"];
  area: string; level: string; review: boolean };
type Request = {
  action: "edit_training_condition";
  request_id: string;
  parameters: { profile: string; expected_revision: string; changes: ConditionChange };
};

export function TrainingConditions({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const locale = useLocale();
  const t = useCopy(trainingConditionCopy);
  const query = useSavedProfileSettings(id, character, "training");
  const save = useProfileSave<Request>(id, csrf, canWrite);
  const [edit, setEdit] = useState<Draft | null>(null);
  const opener = useRef<HTMLButtonElement>(null);
  const sectionTitle = useRef<HTMLHeadingElement>(null);
  const dialogTitle = useRef<HTMLHeadingElement>(null);
  const conditionField = useRef<HTMLSelectElement>(null);
  const sample = readableQueryData(query);
  const rules = sample?.conditions;
  const areas = sample?.areas ?? [];
  const profile = sample?.profile;
  const revision = sample?.condition_revision;
  const levelType = (sample?.condition_types ?? [legacyConditionType]).find(({ kind }) => kind === "level");
  const editable = canWrite && Boolean(csrf) && character.online && rules != null && levelType != null
    && profile != null && profile === character.profile
    && revision != null && revision === character.training_conditions_edit_revision;
  const current = editable && edit !== null && edit.character === id && edit.revision === revision && edit.profile === profile;
  const intent = edit?.intent;
  const changingTarget = intent?.operation === "add" || intent?.operation === "replace";
  const review = edit?.review === true;
  const changes = current && edit && rules && levelType ? trainingConditionChange(edit.intent, edit, rules, areas, levelType) : null;

  useEffect(() => {
    if (save.status === "done") setEdit(null);
  }, [save.status]);
  useEffect(() => {
    if (review) dialogTitle.current?.focus();
    else conditionField.current?.focus();
  }, [review]);

  function begin(intent: ConditionIntent, button: HTMLButtonElement) {
    if (!editable || profile == null || revision == null || !levelType || save.blocked || edit !== null) return;
    opener.current = button;
    setEdit({ character: id, intent, profile, revision, kind: levelType.kind,
      area: "previous" in intent ? intent.previous.area : areas[0]?.name ?? "",
      level: String("previous" in intent ? intent.previous.level : levelType.default),
      review: intent.operation === "remove" || intent.operation === "clear",
    });
  }

  function confirm() {
    if (query.isError || !edit || !changes || !review || save.blocked) return;
    save.submit({ action: "edit_training_condition", request_id: crypto.randomUUID(),
      parameters: { profile: edit.profile, expected_revision: edit.revision, changes } });
  }

  return <section className="panel stack" aria-labelledby="saved-training-conditions-heading">
    <h2 ref={sectionTitle} tabIndex={-1} id="saved-training-conditions-heading">{t("title")}</h2>
    {!sample && query.error ? <p role="alert"><RequestErrorText error={query.error} /></p> : !sample ? <p role="status">{t("loading")}</p>
      : rules == null ? <p>{t("unavailable")}</p> : <>
        {profile != null && <p>{profileLabel(profile, locale)}</p>}
        {editable && <div className="actions">
          <Button type="button" aria-haspopup="dialog" disabled={!areas.length || rules.length >= trainingConditionLimit || save.blocked}
            onClick={(event) => begin({ operation: "add" }, event.currentTarget)}>{t("add")}</Button>
          <Button type="button" variant="outline" aria-haspopup="dialog" disabled={!rules.length || rules.some((rule) => rule.kind !== "level")
            || save.blocked} onClick={(event) => begin({ operation: "clear" }, event.currentTarget)}>{t("clear")}</Button>
        </div>}
        {rules.length ? <div className="table-scroll"><table aria-label={t("saved")}>
          <thead><tr><th scope="col">{t("condition")}</th><th scope="col">{t("changeTo")}</th>
            {editable && <th scope="col">{t("actions")}</th>}</tr></thead>
          <tbody>{rules.map((rule, index) => <tr key={index}>
            <th scope="row">{rule.kind === "level" ? t("levelSummary", { level: rule.level.toLocaleString(locale) }) : t("unsupported")}</th>
            <td>{rule.kind === "level" ? rule.area : "—"}</td>
            {editable && <td>{rule.kind === "level" && <div className="actions">
              <Button type="button" size="sm" variant="outline" aria-haspopup="dialog" disabled={save.blocked}
                aria-label={t("editRow", { index: (index + 1).toLocaleString(locale) })}
                onClick={(event) => begin({ operation: "replace", index, previous: rule }, event.currentTarget)}>{t("edit")}</Button>
              <Button type="button" size="sm" variant="outline" aria-haspopup="dialog" disabled={save.blocked}
                aria-label={t("removeRow", { index: (index + 1).toLocaleString(locale) })}
                onClick={(event) => begin({ operation: "remove", index, previous: rule }, event.currentTarget)}>{t("remove")}</Button>
            </div>}</td>}
          </tr>)}</tbody>
        </table></div> : <p>{t("empty")}</p>}
      </>}
    <Dialog.Root open={edit !== null} onOpenChange={(open) => { if (!open && !save.pending) setEdit(null); }}>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog stack"
          initialFocus={() => review ? dialogTitle.current : conditionField.current}
          finalFocus={() => opener.current?.isConnected && !opener.current.disabled ? opener.current : sectionTitle.current}>
          {edit && <>
            <Dialog.Title ref={dialogTitle} tabIndex={-1}>{t(review ? "reviewTitle" : intent?.operation === "add" ? "add" : "editor")}</Dialog.Title>
            <Dialog.Description>{t("behavior")}</Dialog.Description>
            <p>{character.name} · {profileLabel(edit.profile, locale)}</p>
            {!current && <p role="status">{t("changed")}</p>}
            {changingTarget && !review && <form className="stack" onSubmit={(event) => {
              event.preventDefault();
              if (changes && !save.blocked) setEdit({ ...edit, review: true });
            }}>
              <label>{t("condition")}{" "}<select ref={conditionField} defaultValue={edit.kind} disabled={!current}>
                <option value={edit.kind}>{t(edit.kind)}</option>
              </select></label>
              <label>{t("level")}{" "}<input type="number" min={levelType?.min} max={levelType?.max} step={1}
                value={edit.level} disabled={!current} onChange={(event) => setEdit({ ...edit, level: event.target.value })} /></label>
              <label>{t("changeTo")}{" "}<select value={edit.area} disabled={!current}
                onChange={(event) => setEdit({ ...edit, area: event.target.value })}>
                {areas.map((target) => <option key={target.name} value={target.name}>{target.name}</option>)}
              </select></label>
              <div className="actions">
                <Button type="submit" disabled={!changes || save.blocked}>{t("review")}</Button>
                <Dialog.Close render={<Button type="button" variant="outline" />}>{t("cancel")}</Dialog.Close>
              </div>
            </form>}
            {review && <>
              <p>{intent?.operation === "clear" ? t("clearPrompt")
                : intent?.operation === "remove" ? t("removePrompt", {
                  level: intent.previous.level.toLocaleString(locale), area: intent.previous.area,
                })
                : intent?.operation === "replace" ? t("replacePrompt", {
                  oldLevel: intent.previous.level.toLocaleString(locale), oldArea: intent.previous.area,
                  level: Number(edit.level).toLocaleString(locale), area: edit.area,
                }) : t("addPrompt", { level: Number(edit.level).toLocaleString(locale), area: edit.area })}</p>
              <div className="actions">
                <Button type="button" onClick={confirm} disabled={query.isError || !changes || save.blocked}>{t("confirm")}</Button>
                {changingTarget && <Button type="button" variant="outline" disabled={save.blocked}
                  onClick={() => setEdit({ ...edit, review: false })}>{t("back")}</Button>}
                <Dialog.Close render={<Button variant="outline" disabled={save.pending} />}>{t("close")}</Dialog.Close>
              </div>
            </>}
            {canWrite && <ProfileSaveFeedback save={save} label={t("feedback")} />}
          </>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
    {!edit && canWrite && <ProfileSaveFeedback save={save} label={t("feedback")} />}
  </section>;
}
