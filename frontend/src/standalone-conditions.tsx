import { Dialog } from "@base-ui/react/dialog";
import { useEffect, useRef, useState } from "react";
import { Button } from "./components/ui/button";
import { useCopy, useLocale } from "./lib/locale";
import { standaloneConditionCopy } from "./lib/standalone-condition-copy";
import { readableQueryData } from "./lib/api";
import { useCharacterTab } from "./lib/use-character-tab";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, SavedProfileSettings, useProfileSave, useSavedProfileSettings,
  type ConditionDraft, type StandaloneRule } from "./profile-settings";
import { ConditionBuilder, ConditionSteps, conditionRequest, conditionLocalIds, type ConditionContext,
  type ConditionRequest, type ConditionScope, type ConditionTarget } from "./condition-builder";
import { RequestErrorText } from "./request-error-text";

type Change = { operation: "disable" | "remove"; index: number } | { operation: "enable"; index: number; script_ids: string[] };
type Review = ConditionScope & { rule: StandaloneRule; draft?: ConditionDraft; change: Change };
const reviewCopy = { disable: "disableReview", remove: "removeReview", enable: "enableReview" } as const;

function RuleList({ id, character, csrf, canWrite, canRun, build, edit }: ConditionContext & {
  build: () => void; edit: (target: ConditionTarget) => void;
}) {
  const t = useCopy(standaloneConditionCopy);
  const locale = useLocale();
  const query = useSavedProfileSettings(id, character, "training");
  const save = useProfileSave<ConditionRequest>(id, csrf, canWrite);
  const [review, setReview] = useState<Review | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const opener = useRef<HTMLButtonElement>(null);
  const settings = readableQueryData(query);
  const profile = settings?.profile;
  const frame = settings?.standalone;
  const revision = frame?.revision;
  const editable = canWrite && Boolean(csrf) && character.online &&
    profile != null && profile === character.profile && revision != null && revision === character.standalone_conditions_revision;
  function editableRule(index: number) {
    const draft = frame?.builder?.editable_rules[index];
    return draft && (canRun || conditionLocalIds(draft).length === 0) ? draft : undefined;
  }
  const current = editable && review !== null && review.profile === profile && review.revision === revision &&
    (review.change.operation !== "enable" || JSON.stringify(review.draft) === JSON.stringify(editableRule(review.change.index)));
  const number = (index: number) => (index + 1).toLocaleString(locale);

  useEffect(() => {
    if (save.status === "done") setReview(null);
  }, [save.status]);

  function open(operation: Change["operation"], index: number, rule: StandaloneRule, button: HTMLButtonElement) {
    if (!editable || profile == null || revision == null || save.blocked) return;
    const draft = operation === "enable" ? editableRule(index) : undefined;
    if (operation === "enable" && !draft) return;
    const change: Change = operation === "enable"
      ? { operation, index, script_ids: draft ? conditionLocalIds(draft) : [] }
      : { operation, index };
    opener.current = button;
    setReview({ profile, revision, rule, change, draft });
  }

  function confirm() {
    if (query.isError || !current || review === null || save.blocked) return;
    save.submit(conditionRequest(review, review.change));
  }

  return <section className="panel stack" aria-labelledby="standalone-conditions-heading">
    <h2 id="standalone-conditions-heading" ref={heading} tabIndex={-1}>{t("rules")}</h2>
    {profile != null && <p className="muted">{profileLabel(profile, locale)}</p>}
    {!settings && query.isError ? <p role="alert"><RequestErrorText error={query.error} /></p>
      : query.isPending ? <p role="status">{t("loading")}</p>
      : !frame ? <p>{t("unavailable")}</p>
      : frame.rules.length === 0 ? <div className="actions"><p>{t("empty")}</p>
        {editable && frame.builder && <Button type="button" variant="outline" onClick={build}>{t("builder")}</Button>}</div>
      : <div className="divided-list">{frame.rules.map((rule, index) => <article className="stack" key={index}>
        <div className="row">
          <div className="actions">
            <h3>{t("rule", { number: number(index) })}</h3>
            <span className="badge" data-tone={rule.enabled ? "ok" : undefined}>
              {t(rule.enabled === null ? "unknown" : rule.enabled ? "enabled" : "disabled")}
            </span>
          </div>
          {editable && rule.enabled !== null && <div className="actions">
            {rule.enabled && <Button type="button" variant="outline" aria-haspopup="dialog" disabled={save.blocked}
              onClick={(event) => open("disable", index, rule, event.currentTarget)}>{t("disable")}</Button>}
            {rule.enabled === false && editableRule(index) && <>
              <Button type="button" variant="outline" aria-haspopup="dialog" disabled={save.blocked}
                onClick={(event) => open("enable", index, rule, event.currentTarget)}>{t("enable")}</Button>
              <Button type="button" variant="outline" disabled={save.blocked} onClick={() => {
                const draft = editableRule(index);
                if (draft && profile != null && revision != null) edit({ profile, revision, index, rule: draft });
              }}>{t("edit")}</Button>
            </>}
            <Button type="button" variant="outline" aria-haspopup="dialog" disabled={save.blocked}
              onClick={(event) => open("remove", index, rule, event.currentTarget)}>{t("remove")}</Button>
          </div>}
        </div>
        <ConditionSteps {...rule} />
      </article>)}</div>}
    <ProfileSaveFeedback save={save} label={t("rules")} />
    <Dialog.Root open={review !== null} onOpenChange={(open) => { if (!open && !save.pending) setReview(null); }}>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog stack"
          finalFocus={() => opener.current?.isConnected && !opener.current.disabled ? opener.current : heading.current}>
          {review && <>
            <Dialog.Title>{t(reviewCopy[review.change.operation], { number: number(review.change.index) })}</Dialog.Title>
            {current ? <ConditionSteps {...(review.draft ?? review.rule)} catalog={frame?.builder} />
              : <p role="status">{t("changed")}</p>}
            <div className="actions">
              <Button type="button" disabled={query.isError || !current || save.blocked} onClick={confirm}>{t("confirm")}</Button>
              <Dialog.Close render={<Button type="button" variant="outline" disabled={save.pending} />}>{t("cancel")}</Dialog.Close>
            </div>
          </>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  </section>;
}

export function StandaloneConditions({ canRun, ...props }: ConditionContext) {
  const t = useCopy(standaloneConditionCopy);
  const [view, setView] = useCharacterTab(props.id, "conditions");
  const [target, setTarget] = useState<ConditionTarget | null>(null);
  function select(tab: string) {
    if (tab === view) return;
    setTarget(null);
    setView(tab);
  }
  return <div className="stack">
    <div className="segmented" role="group" aria-label={t("rules")}>
      {(["rules", "builder", "options"] as const).map((tab) => <Button key={tab} type="button"
        variant="ghost" aria-pressed={tab === view} onClick={() => select(tab)}>{t(tab)}</Button>)}
    </div>
    {view === "options" ? <SavedProfileSettings {...props} panel="training" section="Conditions" />
      : view === "builder" ? <ConditionBuilder key={target?.index ?? "new"} {...props} canRun={canRun} target={target} />
      : <RuleList {...props} canRun={canRun} build={() => select("builder")} edit={(edit) => {
        setTarget(edit);
        setView("builder");
      }} />}
  </div>;
}
