import { Combobox } from "@base-ui/react/combobox";
import { Dialog } from "@base-ui/react/dialog";
import { Check, ChevronDown } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { Button } from "./components/ui/button";
import { readableQueryData, type Character } from "./lib/api";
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
type ItemCountOptions = StandaloneBuilder["item_count"];
type BuilderPredicate = Exclude<ConditionDraftPredicate, { kind: "item_count" }>
  | { kind: "item_count"; item: string; count: number | null };
type PredicateIssue = "missingTime" | "missingPredicate" | "invalidItemCount" | "invalidItemName";
const maxItemCount = 0xffff_ffff;

function validItemName(name: string) {
  return name.trim().length > 0 && [...name].length <= 120 && !/[\p{Cc}\p{Cs}]/u.test(name);
}

function validItemCount(count: number | null): count is number {
  return count !== null && Number.isInteger(count) && count >= 0 && count <= maxItemCount;
}

export function ConditionSteps({ predicates, actions, catalog }: {
  predicates: (StandalonePredicate | BuilderPredicate)[];
  actions: (ConditionStepName | ConditionDraftAction)[]; catalog?: LocalChoices;
}) {
  const t = useCopy(standaloneConditionCopy);
  const locale = useLocale();
  function describe(predicate: StandalonePredicate | BuilderPredicate) {
    switch (predicate.kind) {
      case "weekday": return weekdayName(predicate.day, locale, "long");
      case "time": return t(predicate.comparison, { time: predicate.clock || "—" });
      case "item_count": return t("item_count", {
        item: predicate.item || "—",
        count: predicate.count?.toLocaleString(locale) ?? "—",
      });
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

const predicateKinds = ["time", "weekday", "not_botting", "not_tracing", "job_suit_not_equipped", "item_count"] as const;
const weekdays = [1, 2, 3, 4, 5, 6, 0];
const stepLimit = 32;
const blankTime: ConditionDraftPredicate = { kind: "time", clock: "", comparison: "at_or_after" };
type Row<T> = { id: string; step: T };
const newRow = <T,>(step: T): Row<T> => ({ id: crypto.randomUUID(), step });

type Choice<Key extends string> = { id: Key; label: string; disabled?: boolean };

function BuilderPicker<Key extends string>({ label, placeholder, choices, value, disabled, invalidBy, change }: {
  label: string; placeholder: string; choices: Choice<Key>[]; value: Key; disabled: boolean;
  invalidBy?: string; change: (value: Key) => void;
}) {
  const t = useCopy(standaloneConditionCopy);
  const locale = useLocale();
  const triggerId = useId();
  const labelId = useId();
  const valueId = useId();
  const [open, setOpen] = useState(false);
  const selected = choices.find((choice) => choice.id === value) ?? null;
  const search = t("searchOptions", { field: label });
  useEffect(() => { if (disabled) setOpen(false); }, [disabled]);

  return <div className="condition-picker">
    <Combobox.Root<Choice<Key>> items={choices} value={selected} disabled={disabled} open={open && !disabled} onOpenChange={setOpen}
      locale={locale} autoHighlight isItemEqualToValue={(item, current) => item.id === current.id} itemToStringLabel={(item) => item.label}
      onValueChange={(choice) => { if (!disabled && choice && !choice.disabled) change(choice.id); }}>
      <label id={labelId} htmlFor={triggerId}>{label}</label>
      <Combobox.Trigger id={triggerId} aria-labelledby={`${labelId} ${valueId}`} aria-describedby={invalidBy} aria-invalid={!!invalidBy}
        render={<Button type="button" variant="outline" />}>
        <span id={valueId}>{selected?.label ?? placeholder}</span><ChevronDown aria-hidden="true" />
      </Combobox.Trigger>
      <Combobox.Portal>
        <Combobox.Positioner className="theme-positioner" align="start" sideOffset={4} collisionPadding={8}>
          <Combobox.Popup className="theme-menu condition-picker-popup" aria-label={label}>
            <Combobox.Input type="search" aria-label={search} placeholder={search} />
            <Combobox.Empty className="muted">{t("noMatchingOptions")}</Combobox.Empty>
            <Combobox.List className="condition-picker-results">{(choice: Choice<Key>) =>
              <Combobox.Item key={choice.id} value={choice} disabled={choice.disabled} className="theme-menu-item">
                <span>{choice.label}</span>
                <Combobox.ItemIndicator><Check size={16} aria-hidden="true" /></Combobox.ItemIndicator>
              </Combobox.Item>}
            </Combobox.List>
          </Combobox.Popup>
        </Combobox.Positioner>
      </Combobox.Portal>
    </Combobox.Root>
  </div>;
}

function ConditionInput({ step, number, jobSuit, itemCount, disabled, issue, invalidBy, change }: {
  step: BuilderPredicate; number: string; jobSuit: boolean; itemCount: ItemCountOptions; disabled: boolean;
  issue: PredicateIssue | null; invalidBy?: string; change: (step: BuilderPredicate) => void;
}) {
  const t = useCopy(standaloneConditionCopy);
  const locale = useLocale();
  const suggestionsId = useId();
  const itemFieldId = useId();
  const countFieldId = useId();
  const available = (kind: BuilderPredicate["kind"]) =>
    kind === "item_count" ? itemCount !== undefined : kind !== "job_suit_not_equipped" || jobSuit;
  const kinds = predicateKinds.filter((kind) => available(kind) || kind === step.kind)
    .map((kind) => ({ id: kind, label: t(kind === "item_count" ? "itemCountLabel" : kind), disabled: !available(kind) }));
  return <>
    <BuilderPicker label={t("conditionNumber", { number })} placeholder={t("selectPredicate")} choices={kinds}
      value={step.kind} disabled={disabled} invalidBy={issue === "missingPredicate" ? invalidBy : undefined}
      change={(kind) => {
        if (kind === step.kind) return;
        if (kind === "time") change(blankTime);
        else if (kind === "weekday") change({ kind, day: 1 });
        else if (kind === "item_count") change({ kind, item: "", count: null });
        else if (kind !== "job_suit_not_equipped" || jobSuit) change({ kind });
      }} />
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
      <label>{t("time")}{" "}<input type="time" value={step.clock} aria-invalid={!!invalidBy} aria-describedby={invalidBy}
        onChange={(event) => change({ ...step, clock: event.target.value })} /></label>
    </>}
    {step.kind === "item_count" && <div className="actions condition-count-fields">
      <div>
        <label htmlFor={countFieldId}>{t("countField")}</label>
        <input id={countFieldId} type="number" inputMode="numeric" min={0} max={maxItemCount} step={1}
          value={step.count ?? ""} disabled={disabled || !itemCount}
          aria-invalid={issue === "invalidItemCount"} aria-describedby={issue === "invalidItemCount" ? invalidBy : undefined}
          onChange={(event) => {
            const value = event.currentTarget.valueAsNumber;
            change({ ...step, count: Number.isNaN(value) ? null : value });
          }} />
      </div>
      <div>
        <span className="card-label">{t("comparison")}</span>
        <span>{t("greaterThan")}</span>
      </div>
      <div>
        <label htmlFor={itemFieldId}>{t("itemField")}</label>
        <input id={itemFieldId} type="text" list={suggestionsId} value={step.item} disabled={disabled || !itemCount}
          aria-invalid={issue === "invalidItemName"} aria-describedby={issue === "invalidItemName" ? invalidBy : undefined}
          onChange={(event) => change({ ...step, item: event.currentTarget.value })} />
        <datalist id={suggestionsId}>
          {itemCount?.suggestions?.map((name) => <option key={name} value={name} />)}
        </datalist>
      </div>
    </div>}
  </>;
}

function ActionInput({ step, number, catalog, disabled, invalidBy, change }: {
  step: ConditionDraftAction | null; number: string; catalog?: LocalChoices; disabled: boolean;
  invalidBy?: string; change: (step: ConditionDraftAction | null) => void;
}) {
  const t = useCopy(standaloneConditionCopy);
  const selected = step && localActionId(step);
  const python = step?.kind === "local_python";
  const field = t(python ? "functionField" : "scriptField");
  const placeholder = t(python ? "chooseFunction" : "chooseScript");
  const kinds = [
    { id: "", label: t("chooseAction") },
    { id: "script", label: t("script"), disabled: !catalog?.scripts.length },
    { id: "local_python", label: t("local_python"), disabled: !catalog?.functions?.length },
    { id: "disable_all", label: t("disable_all") },
  ];
  const choices: Choice<string>[] = [{ id: "", label: placeholder }, ...((python ? catalog?.functions : catalog?.scripts) ?? [])];
  if (selected && !choices.some((choice) => choice.id === selected)) {
    choices.push({ id: selected, label: t(python ? "functionUnavailable" : "scriptUnavailable"), disabled: true });
  }
  return <>
    <BuilderPicker label={t("actionNumber", { number })} placeholder={t("chooseAction")} choices={kinds}
      value={step?.kind ?? ""} disabled={disabled} invalidBy={step ? undefined : invalidBy} change={(kind) => {
        if (kind === step?.kind) return;
        if (kind === "script") change({ kind, script_id: "" });
        else if (kind === "local_python") change({ kind, function_id: "" });
        else if (kind === "disable_all") change({ kind });
        else change(null);
      }} />
    {selected !== null && <BuilderPicker label={field} placeholder={placeholder} choices={choices}
      value={selected} disabled={disabled} invalidBy={invalidBy} change={(choice) =>
        change(python ? { kind: "local_python", function_id: choice } : { kind: "script", script_id: choice })} />}
  </>;
}

export function ConditionBuilder({ id, character, csrf, canWrite, canRun, target }: ConditionContext & { target: ConditionTarget | null }) {
  const t = useCopy(standaloneConditionCopy);
  const locale = useLocale();
  const query = useSavedProfileSettings(id, character, "training");
  const save = useProfileSave<ConditionRequest>(id, csrf, canWrite);
  const settings = readableQueryData(query);
  const frame = settings?.standalone;
  const profile = settings?.profile;
  const revision = frame?.revision;
  const builder = frame?.builder;
  const jobSuit = builder?.job_suit_predicate === true;
  const catalog = canRun ? builder : undefined;
  const [scope, setScope] = useState<ConditionScope | null>(target);
  const [predicates, setPredicates] = useState<Row<BuilderPredicate>[]>(() =>
    (target?.rule.predicates ?? [blankTime]).map(newRow<BuilderPredicate>));
  const [actions, setActions] = useState<Row<ConditionDraftAction | null>[]>(() => (target?.rule.actions ?? []).map(newRow));
  const [review, setReview] = useState<ConditionDraft | null>(null);
  const reviewButton = useRef<HTMLButtonElement>(null);
  const published = canWrite && character.online && Boolean(csrf) && builder !== undefined &&
    profile != null && profile === character.profile && revision != null && revision === character.standalone_conditions_revision;
  const previous = target === null ? null : builder?.editable_rules[target.index];
  const atLimit = target === null && (frame?.rules.length ?? 0) >= 128;
  const sameTarget = target === null || (!!previous && frame?.rules[target.index]?.enabled === false &&
    JSON.stringify(previous) === JSON.stringify(target.rule) && (canRun || conditionLocalIds(target.rule).length === 0));
  const completed = save.status === "done";
  const ready = !!scope && published && scope.profile === profile && scope.revision === revision && sameTarget && !atLimit && !completed;
  const previewPredicates = predicates.map(({ step }) => step);
  const draft: ConditionDraft = {
    predicates: previewPredicates.filter((step): step is ConditionDraftPredicate => step.kind !== "item_count" || step.count !== null),
    actions: actions.flatMap(({ step }) => step ? [step] : []),
  };
  const predicateIssue = (step: BuilderPredicate): PredicateIssue | null => {
    if (step.kind === "time" && !/^(?:[01]\d|2[0-3]):[0-5]\d$/.test(step.clock)) return "missingTime";
    if (step.kind === "job_suit_not_equipped" && !jobSuit) return "missingPredicate";
    if (step.kind === "item_count") {
      if (!builder?.item_count) return "missingPredicate";
      if (!validItemName(step.item)) return "invalidItemName";
      if (!validItemCount(step.count)) return "invalidItemCount";
    }
    return null;
  };
  const actionIssue = (step: ConditionDraftAction | null): "missingAction" | "missingScript" | "missingFunction" | null => {
    if (!step) return "missingAction";
    if (step.kind === "disable_all") return null;
    const choices = step.kind === "script" ? catalog?.scripts : catalog?.functions;
    if (choices?.some((choice) => choice.id === localActionId(step))) return null;
    return step.kind === "script" ? "missingScript" : "missingFunction";
  };
  const validDraft = (rule: ConditionDraft) => rule.predicates.length > 0 && rule.actions.length > 0 &&
    rule.predicates.every((step) => predicateIssue(step) === null) && rule.actions.every((step) => actionIssue(step) === null);
  const complete = predicates.length === draft.predicates.length && actions.length === draft.actions.length && validDraft(draft);
  const valid = complete && (!target || JSON.stringify(target.rule) !== JSON.stringify(draft));
  const blocked = !ready || save.blocked;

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
    if (query.isError || !ready || !scope || !review || !validDraft(review) || save.blocked) return;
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
    {!settings && query.isError ? <p role="alert"><RequestErrorText error={query.error} /></p>
      : query.isPending && scope === null ? <p role="status">{t("loading")}</p>
      : scope === null ? <p>{t("buildUnavailable")}</p> : <>
        {!ready && !completed && <p role="status">{t(atLimit ? "limit" : "changed")}</p>}
        <div className="columns">
          <fieldset className="stack" disabled={blocked}>
            <legend>{t("conditions")}</legend>
            {predicates.map(({ id, step }, index) => {
              const issue = ready ? predicateIssue(step) : null;
              const issueId = issue ? `condition-issue-${id}` : undefined;
              const number = (index + 1).toLocaleString(locale);
              return <div key={id} className="condition-builder-row">
                <div className="actions">
                  <ConditionInput step={step} number={number} jobSuit={jobSuit} itemCount={builder?.item_count}
                    disabled={blocked} issue={issue} invalidBy={issueId}
                    change={(next) => setPredicates((rows) => rows.map((row) => row.id === id ? { id, step: next } : row))} />
                  <Button type="button" variant="outline" disabled={predicates.length === 1}
                    onClick={() => setPredicates((rows) => rows.filter((row) => row.id !== id))}>{t("remove")}</Button>
                </div>
                {issue && <p className="muted" id={issueId}>{t(issue, { number, max: maxItemCount.toLocaleString(locale) })}</p>}
              </div>;
            })}
            <Button type="button" variant="outline" disabled={predicates.length >= stepLimit}
              onClick={() => setPredicates((rows) => [...rows, newRow(blankTime)])}>{t("addPredicate")}</Button>
          </fieldset>
          <fieldset className="stack" disabled={blocked}>
            <legend>{t("actions")}</legend>
            {actions.map(({ id, step }, index) => {
              const issue = ready ? actionIssue(step) : null;
              const issueId = issue ? `action-issue-${id}` : undefined;
              const number = (index + 1).toLocaleString(locale);
              return <div key={id} className="condition-builder-row">
                <div className="actions">
                  <ActionInput step={step} number={number} catalog={catalog} disabled={blocked} invalidBy={issueId}
                    change={(next) => setActions((rows) => rows.map((row) => row.id === id ? { id, step: next } : row))} />
                  <Button type="button" variant="outline" disabled={index === 0} onClick={() => move(index, -1)}>{t("moveUp")}</Button>
                  <Button type="button" variant="outline" disabled={index === actions.length - 1} onClick={() => move(index, 1)}>{t("moveDown")}</Button>
                  <Button type="button" variant="outline" onClick={() => setActions((rows) => rows.filter((row) => row.id !== id))}>{t("remove")}</Button>
                </div>
                {issue && <p className="muted" id={issueId}>{t(issue, { number })}</p>}
              </div>;
            })}
            {ready && actions.length === 0 && <p className="muted">{t("addFirstAction")}</p>}
            <Button type="button" variant="outline" disabled={actions.length >= stepLimit}
              onClick={() => setActions((rows) => [...rows, newRow(null)])}>{t("addAction")}</Button>
          </fieldset>
        </div>
        <ConditionSteps predicates={previewPredicates} actions={draft.actions} catalog={catalog} />
        <div className="actions"><Button ref={reviewButton} type="button" aria-haspopup="dialog" disabled={!ready || !valid || save.blocked}
          onClick={() => setReview(draft)}>{t("review")}</Button></div>
      </>}
    <ProfileSaveFeedback save={save} label={t("rules")} />
    <Dialog.Root open={review !== null && !!settings} onOpenChange={(open) => { if (!open && !save.pending) setReview(null); }}>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog stack" finalFocus={() => reviewButton.current}>
          <Dialog.Title>{t("saveDisabled")}</Dialog.Title>
          {review && <>
            <ConditionSteps {...review} catalog={catalog} />
            {!ready ? <p role="status">{t("changed")}</p>
              : !validDraft(review) && <p role="status">{t("ruleChoicesChanged")}</p>}
            <div className="actions">
              <Button type="button" disabled={query.isError || !ready || !validDraft(review) || save.blocked} onClick={confirm}>{t("confirm")}</Button>
              <Dialog.Close render={<Button type="button" variant="outline" disabled={save.pending} />}>{t("cancel")}</Dialog.Close>
            </div>
          </>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  </section>;
}
