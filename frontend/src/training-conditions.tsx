import { useEffect, useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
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
    <h2 id="saved-training-conditions-heading">Training conditions</h2>
    {query.error ? <p role="alert"><RequestErrorText error={query.error} /></p> : !sample ? <p role="status">Loading training conditions…</p>
      : rules == null ? <p>Saved training conditions are unavailable for this profile.</p> : <>
        {profile != null && <p>{profileLabel(profile)}</p>}
        {editable && <div className="actions">
          <Button type="button" disabled={!areas.length || rules.length >= 128 || !!edit || save.blocked}
            onClick={() => begin({ operation: "add" })}>Add level condition</Button>
          <Button type="button" variant="outline" disabled={!rules.length || rules.some((rule) => rule.kind !== "level")
            || !!edit || save.blocked} onClick={() => begin({ operation: "clear" })}>Clear</Button>
        </div>}
        {rules.length ? <div className="table-scroll"><table aria-label="Saved training conditions">
          <thead><tr><th>Condition</th><th>Change to</th>{editable && <th>Actions</th>}</tr></thead>
          <tbody>{rules.map((rule, index) => <tr key={index}>
            <th scope="row">{rule.kind === "level" ? `Level ${rule.level}` : "Unsupported condition"}</th>
            <td>{rule.kind === "level" ? rule.area : "—"}</td>
            {editable && <td>{rule.kind === "level" && <div className="actions">
              <Button type="button" size="sm" variant="outline" disabled={!!edit || save.blocked}
                aria-label={`Edit condition ${index + 1}`} onClick={() => begin({ operation: "replace", index, previous: rule })}>Edit</Button>
              <Button type="button" size="sm" variant="outline" disabled={!!edit || save.blocked}
                aria-label={`Remove condition ${index + 1}`} onClick={() => begin({ operation: "remove", index, previous: rule })}>Remove</Button>
            </div>}</td>}
          </tr>)}</tbody>
        </table></div> : <p>No training conditions saved.</p>}
      </>}
    {edit && <section className="stack" aria-label="Training condition editor">
      {!current && <p role="status">The saved conditions changed. Close this edit and reopen the current rule.</p>}
      {changingTarget && !review && <form className="actions" onSubmit={(event) => {
        event.preventDefault();
        if (current && targetValid) setReview(true);
      }}>
        <label>Level{" "}<input type="number" min={1} max={255} step={1} value={level} disabled={!current}
          onChange={(event) => setLevel(event.target.value)} /></label>
        <label>Change to{" "}<select value={area} disabled={!current} onChange={(event) => setArea(event.target.value)}>
          {areas.map((target) => <option key={target.name} value={target.name}>{target.name}</option>)}
        </select></label>
        <Button type="submit" disabled={!current || !targetValid || save.blocked}>Review change</Button>
      </form>}
      {review && <>
        <h3>Review training conditions</h3>
        <p>{character.name} · {profileLabel(edit.profile)}</p>
        {intent?.operation === "clear" ? <p>Remove all saved training conditions.</p>
          : intent?.operation === "remove" ? <p>Remove level {intent.previous.level} → {intent.previous.area}.</p>
          : <p>{intent?.operation === "replace" && `Replace level ${intent.previous.level} → ${intent.previous.area} with `}
            level {level} → {area}.</p>}
      </>}
      <div className="actions">
        {review && <Button type="button" onClick={confirm} disabled={!current || save.blocked}>Confirm save</Button>}
        {review && changingTarget && <Button type="button" variant="outline" disabled={save.blocked}
          onClick={() => setReview(false)}>Back</Button>}
        <Button type="button" variant="outline" disabled={save.pending} onClick={() => setEdit(null)}>Close</Button>
      </div>
    </section>}
    {canWrite && <ProfileSaveFeedback save={save} label="Training conditions save" />}
  </section>;
}
