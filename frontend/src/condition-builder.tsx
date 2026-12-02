import { Dialog } from "@base-ui/react/dialog";
import { useEffect, useRef, useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { weekdayName } from "./lib/schedule-copy";
import { standaloneConditionCopy } from "./lib/standalone-condition-copy";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, useProfileSave, useSavedProfileSettings, type ConditionDraft, type ConditionDraftAction,
  type ConditionDraftPredicate, type StandaloneBuilder, type StandalonePredicate } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";

export type ConditionScope = { profile: string; revision: string };
export type ConditionTarget = ConditionScope & { index: number; rule: ConditionDraft };
export type ConditionChange =
  | { operation: "disable" | "remove"; index: number }
  | { operation: "enable"; index: number; script_ids: string[] }
  | { operation: "add"; rule: ConditionDraft }
  | { operation: "replace"; index: number; previous_script_ids: string[]; rule: ConditionDraft };
export type ConditionRequest = { action: "set_training"; request_id: string;
  parameters: { profile: string; expected_revision: string; standalone_change: ConditionChange } };
export type ConditionContext = { id: string; character: Character; csrf: string; canWrite: boolean; canRun: boolean };

export function conditionRequest(scope: ConditionScope, change: ConditionChange): ConditionRequest {
  return { action: "set_training", request_id: crypto.randomUUID(), parameters: {
    profile: scope.profile, expected_revision: scope.revision, standalone_change: change,
  } };
}

function localActionId(action: ConditionDraftAction) {
  if (action.kind === "script") return action.script_id;
  if (action.kind === "local_python") return action.function_id;
  return null;
}

export function conditionLocalIds(rule: ConditionDraft) {
  return rule.actions.map(localActionId).filter((id) => id !== null);
}

type ConditionStepName = "disable_all" | "script" | "local_python" | "unsupported";
type LocalChoices = Pick<StandaloneBuilder, "scripts" | "functions">;

export function ConditionSteps({ predicates, actions, catalog }: {
  predicates: StandalonePredicate[]; actions: (ConditionStepName | ConditionDraftAction)[]; catalog?: LocalChoices;
}) {
  const t = useCopy(standaloneConditionCopy);
  const locale = useLocale();
  function describe(predicate: StandalonePredicate) {
    switch (predicate.kind) {
      case "weekday": return weekdayName(predicate.day, locale, "long");
      case "time": return t(predicate.comparison, { time: predicate.clock || "—" });
      case "item_count": return t("item_count", { item: predicate.item, count: predicate.count.toLocaleString(locale) });
      default: return t(predicate.kind);
    }
  }
  function describeAction(action: ConditionStepName | ConditionDraftAction) {
    if (typeof action === "string") return t(action);
    if (action.kind === "disable_all") return t(action.kind);
    if (action.kind === "script") {
      const label = catalog?.scripts.find((script) => script.id === action.script_id)?.label;
      return label ? t("scriptNamed", { script: label }) : t("scriptUnavailable");
    }
    const label = catalog?.functions?.find((choice) => choice.id === action.function_id)?.label;
    return label ? t("functionNamed", { name: label }) : t("functionUnavailable");
  }
  return <div className="columns">
    <div>
      <p className="card-label">{t("conditions")}</p>
      {predicates.length ? <ul>{predicates.map((step, index) => <li key={index}>{describe(step)}</li>)}</ul> : <p>—</p>}
    </div>
    <div>
      <p className="card-label">{t("actions")}</p>
      {actions.length ? <ol>{actions.map((step, index) => <li key={index}>{describeAction(step)}</li>)}</ol> : <p>—</p>}
    </div>
  </div>;
}

const predicateKinds = ["time", "weekday", "not_botting", "not_tracing", "job_suit_not_equipped"] as const;
const weekdays = [1, 2, 3, 4, 5, 6, 0];
const stepLimit = 32;
const blankTime: ConditionDraftPredicate = { kind: "time", clock: "", comparison: "at_or_after" };
type Row<T> = { id: string; step: T };
const newRow = <T,>(step: T): Row<T> => ({ id: crypto.randomUUID(), step });

function ConditionInput({ step, jobSuit, change }: {
  step: ConditionDraftPredicate; jobSuit: boolean; change: (step: ConditionDraftPredicate) => void;
}) {
  const t = useCopy(standaloneConditionCopy);
  const locale = useLocale();
  const kinds = predicateKinds.filter((kind) => kind !== "job_suit_not_equipped" || jobSuit || kind === step.kind);
  return <>
    <label>{t("selectPredicate")}{" "}<select value={step.kind} onChange={(event) => {
      const kind = kinds.find((choice) => choice === event.target.value);
      if (kind === "time") change(blankTime);
      else if (kind === "weekday") change({ kind, day: 1 });
      else if (kind && (kind !== "job_suit_not_equipped" || jobSuit)) change({ kind });
    }}>{kinds.map((kind) => <option key={kind} value={kind} disabled={kind === "job_suit_not_equipped" && !jobSuit}>
      {t(kind)}</option>)}</select></label>
    {step.kind === "weekday" && <label>{t("weekday")}{" "}<select value={step.day}
      onChange={(event) => change({ ...step, day: Number(event.target.value) })}>
      {weekdays.map((day) => <option key={day} value={day}>{weekdayName(day, locale, "long")}</option>)}
    </select></label>}
    {step.kind === "time" && <>
      <label>{t("comparison")}{" "}<select value={step.comparison} onChange={(event) =>
        change({ ...step, comparison: event.target.value === "at_or_before" ? "at_or_before" : "at_or_after" })}>
        <option value="at_or_after">{t("lowerBound")}</option>
        <option value="at_or_before">{t("upperBound")}</option>
      </select></label>
      <label>{t("time")}{" "}<input type="time" value={step.clock} onChange={(event) => change({ ...step, clock: event.target.value })} /></label>
    </>}
  </>;
}

function ActionInput({ step, catalog, change }: {
  step: ConditionDraftAction | null; catalog?: LocalChoices; change: (step: ConditionDraftAction | null) => void;
}) {
  const t = useCopy(standaloneConditionCopy);
  const selected = step && localActionId(step);
  const python = step?.kind === "local_python";
  const choices = (python ? catalog?.functions : catalog?.scripts) ?? [];
  const placeholder = t(python ? "chooseFunction" : "chooseScript");
  return <>
    <label>{t("selectAction")}{" "}<select value={step?.kind ?? ""} onChange={(event) => {
      if (event.target.value === "script") change({ kind: "script", script_id: "" });
      else if (event.target.value === "local_python") change({ kind: "local_python", function_id: "" });
      else if (event.target.value === "disable_all") change({ kind: "disable_all" });
      else change(null);
    }}>
      <option value="">—</option>
      <option value="script" disabled={!catalog?.scripts.length}>{t("script")}</option>
      <option value="local_python" disabled={!catalog?.functions?.length}>{t("local_python")}</option>
      <option value="disable_all">{t("disable_all")}</option>
    </select></label>
    {selected !== null && <label>{placeholder}{" "}<select value={selected} onChange={(event) =>
      change(python ? { kind: "local_python", function_id: event.target.value } : { kind: "script", script_id: event.target.value })}>
      <option value="">{placeholder}</option>
      {selected && !choices.some((choice) => choice.id === selected) &&
        <option value={selected} disabled>{t(python ? "functionUnavailable" : "scriptUnavailable")}</option>}
      {choices.map((choice) => <option key={choice.id} value={choice.id}>{choice.label}</option>)}
    </select></label>}
  </>;
}

export function ConditionBuilder({ id, character, csrf, canWrite, canRun, target }: ConditionContext & { target: ConditionTarget | null }) {
  const t = useCopy(standaloneConditionCopy);
  const locale = useLocale();
  const query = useSavedProfileSettings(id, character, "training");
  const save = useProfileSave<ConditionRequest>(id, csrf, canWrite);
  const frame = query.data?.standalone;
  const profile = query.data?.profile;
  const revision = frame?.revision;
  const builder = frame?.builder;
  const jobSuit = builder?.job_suit_predicate === true;
  const catalog = canRun ? builder : undefined;
  const [scope, setScope] = useState<ConditionScope | null>(target);
  const [predicates, setPredicates] = useState(() => (target?.rule.predicates ?? [blankTime]).map(newRow));
  const [actions, setActions] = useState<Row<ConditionDraftAction | null>[]>(() => (target?.rule.actions ?? []).map(newRow));
  const [review, setReview] = useState<ConditionDraft | null>(null);
  const reviewButton = useRef<HTMLButtonElement>(null);
  const published = !query.isError && canWrite && character.online && Boolean(csrf) && builder !== undefined &&
    profile != null && profile === character.profile && revision != null && revision === character.standalone_conditions_revision;
  const previous = target === null ? null : builder?.editable_rules[target.index];
  const atLimit = target === null && (frame?.rules.length ?? 0) >= 128;
  const sameTarget = target === null || (!!previous && frame?.rules[target.index]?.enabled === false &&
    JSON.stringify(previous) === JSON.stringify(target.rule) && (canRun || conditionLocalIds(target.rule).length === 0));
  const completed = save.status === "done";
  const ready = !!scope && published && scope.profile === profile && scope.revision === revision && sameTarget && !atLimit && !completed;
  const draft = { predicates: predicates.map(({ step }) => step), actions: actions.flatMap(({ step }) => step ? [step] : []) };
  const validDraft = (rule: ConditionDraft) => rule.predicates.length > 0 && rule.actions.length > 0 &&
    rule.predicates.every((step) => {
      if (step.kind === "time") return /^(?:[01]\d|2[0-3]):[0-5]\d$/.test(step.clock);
      return step.kind !== "job_suit_not_equipped" || jobSuit;
    }) &&
    rule.actions.every((step) => {
      if (step.kind === "disable_all") return true;
      const choices = step.kind === "script" ? catalog?.scripts : catalog?.functions;
      return choices?.some((choice) => choice.id === localActionId(step)) === true;
    });
  const complete = actions.length === draft.actions.length && validDraft(draft);
  const valid = complete && (!target || JSON.stringify(target.rule) !== JSON.stringify(draft));

  useEffect(() => {
    if (scope === null && published && profile != null && revision != null) setScope({ profile, revision });
  }, [scope, published, profile, revision]);
  useEffect(() => {
    if (save.status === "done") setReview(null);
  }, [save.status]);

  function move(index: number, offset: number) {
    const next = index + offset;
    setActions((rows) => {
      if (next < 0 || next >= rows.length) return rows;
      const changed = [...rows];
      [changed[index], changed[next]] = [changed[next], changed[index]];
      return changed;
    });
  }

  function confirm() {
    if (!ready || !scope || !review || !validDraft(review) || save.blocked) return;
    const change: ConditionChange = target
      ? { operation: "replace", index: target.index, previous_script_ids: conditionLocalIds(target.rule), rule: review }
      : { operation: "add", rule: review };
    save.submit(conditionRequest(scope, change));
  }

  return <section className="panel stack" aria-labelledby="standalone-builder-heading">
    <div>
      <h2 id="standalone-builder-heading">{t("builder")}</h2>
      {scope && <p className="muted">{profileLabel(scope.profile, locale)}{target &&
        <> · {t("rule", { number: (target.index + 1).toLocaleString(locale) })}</>}</p>}
    </div>
    {query.isError ? <p role="alert"><RequestErrorText error={query.error} /></p>
      : query.isPending && scope === null ? <p role="status">{t("loading")}</p>
      : scope === null ? <p>{t("buildUnavailable")}</p> : <>
        {!ready && !completed && <p role="status">{t(atLimit ? "limit" : "changed")}</p>}
        <div className="columns">
          <fieldset className="stack" disabled={!ready || save.blocked}>
            <legend>{t("conditions")}</legend>
            {predicates.map(({ id, step }) => <div key={id} className="actions">
              <ConditionInput step={step} jobSuit={jobSuit}
                change={(next) => setPredicates((rows) => rows.map((row) => row.id === id ? { id, step: next } : row))} />
              <Button type="button" variant="outline" disabled={predicates.length === 1}
                onClick={() => setPredicates((rows) => rows.filter((row) => row.id !== id))}>{t("remove")}</Button>
            </div>)}
            <Button type="button" variant="outline" disabled={predicates.length >= stepLimit}
              onClick={() => setPredicates((rows) => [...rows, newRow(blankTime)])}>{t("addPredicate")}</Button>
          </fieldset>
          <fieldset className="stack" disabled={!ready || save.blocked}>
            <legend>{t("actions")}</legend>
            {actions.map(({ id, step }, index) => <div key={id} className="actions">
              <ActionInput step={step} catalog={catalog}
                change={(next) => setActions((rows) => rows.map((row) => row.id === id ? { id, step: next } : row))} />
              <Button type="button" variant="outline" disabled={index === 0} onClick={() => move(index, -1)}>{t("moveUp")}</Button>
              <Button type="button" variant="outline" disabled={index === actions.length - 1} onClick={() => move(index, 1)}>{t("moveDown")}</Button>
              <Button type="button" variant="outline" onClick={() => setActions((rows) => rows.filter((row) => row.id !== id))}>{t("remove")}</Button>
            </div>)}
            <Button type="button" variant="outline" disabled={actions.length >= stepLimit}
              onClick={() => setActions((rows) => [...rows, newRow(null)])}>{t("addAction")}</Button>
          </fieldset>
        </div>
        <ConditionSteps {...draft} catalog={catalog} />
        {ready && !complete && <p className="muted">{t("buildNeedsSteps")}</p>}
        <div className="actions"><Button ref={reviewButton} type="button" aria-haspopup="dialog" disabled={!ready || !valid || save.blocked}
          onClick={() => setReview(draft)}>{t("review")}</Button></div>
      </>}
    <ProfileSaveFeedback save={save} label={t("rules")} />
    <Dialog.Root open={review !== null} onOpenChange={(open) => { if (!open && !save.pending) setReview(null); }}>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog stack" finalFocus={() => reviewButton.current}>
          <Dialog.Title>{t("saveDisabled")}</Dialog.Title>
          {review && <>
            <ConditionSteps {...review} catalog={catalog} />
            {!ready && <p role="status">{t("changed")}</p>}
            <div className="actions">
              <Button type="button" disabled={!ready || !validDraft(review) || save.blocked} onClick={confirm}>{t("confirm")}</Button>
              <Dialog.Close render={<Button type="button" variant="outline" disabled={save.pending} />}>{t("cancel")}</Dialog.Close>
            </div>
          </>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  </section>;
}
