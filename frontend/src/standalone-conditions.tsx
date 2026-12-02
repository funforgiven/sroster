import { Dialog } from "@base-ui/react/dialog";
import { useEffect, useRef, useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { weekdayName } from "./lib/schedule-copy";
import { standaloneConditionCopy } from "./lib/standalone-condition-copy";
import { useCharacterTab } from "./lib/use-character-tab";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, SavedProfileSettings, useProfileSave, useSavedProfileSettings,
  type StandalonePredicate, type StandaloneRule } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";

type Context = { id: string; character: Character; csrf: string; canWrite: boolean };
type Change = { operation: "disable" | "remove"; index: number };
type Review = { profile: string; revision: string; rule: StandaloneRule; change: Change };
type Request = { action: "set_training"; request_id: string;
  parameters: { profile: string; expected_revision: string; standalone_change: Change } };

function RuleSteps({ rule }: { rule: StandaloneRule }) {
  const t = useCopy(standaloneConditionCopy);
  const locale = useLocale();
  function describe(predicate: StandalonePredicate) {
    switch (predicate.kind) {
      case "weekday": return weekdayName(predicate.day, locale, "long");
      case "time": return t(predicate.comparison, { time: predicate.clock });
      case "item_count": return t("item_count", { item: predicate.item, count: predicate.count.toLocaleString(locale) });
      default: return t(predicate.kind);
    }
  }
  return <div className="columns">
    <div>
      <p className="card-label">{t("conditions")}</p>
      {rule.predicates.length ? <ul>{rule.predicates.map((step, index) => <li key={index}>{describe(step)}</li>)}</ul> : <p>—</p>}
    </div>
    <div>
      <p className="card-label">{t("actions")}</p>
      {rule.actions.length ? <ol>{rule.actions.map((step, index) => <li key={index}>{t(step)}</li>)}</ol> : <p>—</p>}
    </div>
  </div>;
}

function RuleList({ id, character, csrf, canWrite }: Context) {
  const t = useCopy(standaloneConditionCopy);
  const locale = useLocale();
  const query = useSavedProfileSettings(id, character, "training");
  const save = useProfileSave<Request>(id, csrf, canWrite);
  const [review, setReview] = useState<Review | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const opener = useRef<HTMLButtonElement>(null);
  const profile = query.data?.profile;
  const frame = query.data?.standalone;
  const revision = frame?.revision;
  const editable = !query.isError && canWrite && Boolean(csrf) && character.online &&
    profile != null && profile === character.profile && revision != null && revision === character.standalone_conditions_revision;
  const current = editable && review !== null && review.profile === profile && review.revision === revision;
  const number = (index: number) => (index + 1).toLocaleString(locale);

  useEffect(() => {
    if (save.status === "done") setReview(null);
  }, [save.status]);

  function open(operation: Change["operation"], index: number, rule: StandaloneRule, button: HTMLButtonElement) {
    if (!editable || profile == null || revision == null || save.blocked) return;
    opener.current = button;
    setReview({ profile, revision, rule, change: { operation, index } });
  }

  function confirm() {
    if (!current || review === null || save.blocked) return;
    save.submit({ action: "set_training", request_id: crypto.randomUUID(), parameters: {
      profile: review.profile, expected_revision: review.revision, standalone_change: review.change,
    } });
  }

  return <section className="panel stack" aria-labelledby="standalone-conditions-heading">
    <h2 id="standalone-conditions-heading" ref={heading} tabIndex={-1}>{t("rules")}</h2>
    {profile != null && <p className="muted">{profileLabel(profile, locale)}</p>}
    {query.isError ? <p role="alert"><RequestErrorText error={query.error} /></p>
      : query.isPending ? <p role="status">{t("loading")}</p>
      : !frame ? <p>{t("unavailable")}</p>
      : frame.rules.length === 0 ? <p>{t("empty")}</p>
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
            <Button type="button" variant="outline" aria-haspopup="dialog" disabled={save.blocked}
              onClick={(event) => open("remove", index, rule, event.currentTarget)}>{t("remove")}</Button>
          </div>}
        </div>
        <RuleSteps rule={rule} />
      </article>)}</div>}
    <ProfileSaveFeedback save={save} label={t("rules")} />
    <Dialog.Root open={review !== null} onOpenChange={(open) => { if (!open && !save.pending) setReview(null); }}>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog stack"
          finalFocus={() => opener.current?.isConnected && !opener.current.disabled ? opener.current : heading.current}>
          {review && <>
            <Dialog.Title>{t(review.change.operation === "disable" ? "disableReview" : "removeReview", { number: number(review.change.index) })}</Dialog.Title>
            {current ? <RuleSteps rule={review.rule} /> : <p role="status">{t("changed")}</p>}
            <div className="actions">
              <Button type="button" disabled={!current || save.blocked} onClick={confirm}>{t("confirm")}</Button>
              <Dialog.Close render={<Button type="button" variant="outline" disabled={save.pending} />}>{t("cancel")}</Dialog.Close>
            </div>
          </>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  </section>;
}

export function StandaloneConditions(props: Context) {
  const t = useCopy(standaloneConditionCopy);
  const [view, setView] = useCharacterTab(props.id, "conditions");
  return <div className="stack">
    <div className="segmented" role="group" aria-label={t("rules")}>
      {(["rules", "options"] as const).map((tab) => <Button key={tab} type="button"
        variant={tab === view ? "default" : "outline"} aria-pressed={tab === view} onClick={() => setView(tab)}>{t(tab)}</Button>)}
    </div>
    {view === "options" ? <SavedProfileSettings {...props} panel="training" section="Conditions" /> : <RuleList {...props} />}
  </div>;
}
