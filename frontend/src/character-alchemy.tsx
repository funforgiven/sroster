import { useEffect, useId, useRef, useState } from "react";
import { useCharacterTab } from "./lib/use-character-tab";
import { Dialog } from "@base-ui/react/dialog";
import { Tabs } from "@base-ui/react/tabs";
import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, buttonVariants } from "./components/ui/button";
import {
  alchemyCommandResult, alchemyCopy, alchemyGearName, alchemyGrade, alchemyGuidance, alchemyMaterial, alchemyModes,
  alchemyThresholdCopy, type AlchemyMode,
} from "./lib/alchemy-copy";
import { alchemyChoices, matchesAlchemyPlusReview, type AlchemyChoice } from "./lib/alchemy-choices";
import { readableQueryData, ApiError, api, post, type Character } from "./lib/api";
import { useLiveView, type AlchemyRange } from "./lib/live-views";
import { useAppearance, useSaveAppearance } from "./lib/appearance";
import type { AlchemyAction } from "./lib/commands";
import { useCommandReceipt } from "./lib/command-receipt";
import { commandActionCopy } from "./lib/console-copy";
import { journalRefreshDelay, type JournalPage } from "./lib/history-page";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

const gearModes = Object.keys(alchemyModes) as AlchemyMode[];
const guidanceModes = Object.keys(alchemyGuidance) as (keyof typeof alchemyGuidance)[];
type Threshold = keyof typeof alchemyThresholdCopy;
const thresholds = Object.keys(alchemyThresholdCopy) as Threshold[];
type Summary = {
  name: string | null;
  slot: number;
  model: number | null;
  attempts: number;
  best: number | null;
  current_plus: number | null;
  latest_event_id: number;
};
type Request = { action: AlchemyAction; parameters: Record<string, number | boolean | string | null>; request_id: string };
type PlusParameters = Record<Threshold, number | null> & {
  slot: number; expected_revision: string; target: number; success_ms: number; failure_ms: number;
  attempts: number; skip_failure: boolean; stop_destroyed: boolean;
};

function submitErrorKey(error: Error): "staleCommand" | "invalidCommand" | "submitError" {
  if (error instanceof ApiError) {
    if (error.status === 409) return "staleCommand";
    if (error.status === 400 || error.status === 422) return "invalidCommand";
  }
  return "submitError";
}

function PlusForm({ choice, active, disabled, character, send }: {
  choice?: AlchemyChoice;
  active: boolean;
  disabled: boolean;
  character: Pick<Character, "name" | "server">;
  send: (parameters: PlusParameters) => void;
}) {
  const text = useCopy(alchemyCopy);
  const material = useCopy(alchemyThresholdCopy);
  const locale = useLocale();
  const [enables, setEnables] = useState<Partial<Record<Threshold, boolean>>>({});
  const validationId = useId();
  const [validation, setValidation] = useState<{ selected: string; field: string; min: number; max: number } | null>(null);
  const [review, setReview] = useState<{ choice: AlchemyChoice; parameters: PlusParameters } | null>(null);
  const reviewButton = useRef<HTMLButtonElement>(null);
  const reviewTitle = useRef<HTMLHeadingElement>(null);
  useEffect(() => { if (!active) setReview(null); }, [active]);
  const nextPlus = choice?.revision && choice.item.plus !== undefined ? choice.item.plus + 1 : null;
  const blocked = !active || disabled || !choice?.revision;
  const activeValidation = !blocked && validation?.selected === choice?.key ? validation : null;
  const invalidField = (name: string) => activeValidation?.field === name
    ? { "aria-invalid": true, "aria-describedby": validationId } : {};
  const current = review && matchesAlchemyPlusReview(choice, { key: review.choice.key, ...review.parameters });
  const submitted = review?.parameters;

  return <><form className="stack" noValidate onChange={() => setValidation(null)} onSubmit={(event) => {
    event.preventDefault();
    if (!choice?.revision || blocked) return;
    const invalid = Array.from(event.currentTarget.elements).find((control): control is HTMLInputElement =>
      control instanceof HTMLInputElement && control.type === "number" && control.willValidate && !control.validity.valid,
    );
    if (invalid) {
      setValidation({ selected: choice.key, field: invalid.name, min: Number(invalid.min), max: Number(invalid.max) });
      invalid.focus();
      return;
    }
    const values = new FormData(event.currentTarget);
    const materials = Object.fromEntries(thresholds.map((field) => [field, enables[field] ? Number(values.get(field)) : null])) as Record<Threshold, number | null>;
    const parameters = {
      slot: choice.item.slot, expected_revision: choice.revision,
      target: Number(values.get("target")), success_ms: Number(values.get("success_ms")),
      failure_ms: Number(values.get("failure_ms")), attempts: Number(values.get("attempts")),
      skip_failure: values.has("skip_failure"), stop_destroyed: values.has("stop_destroyed"),
      ...materials,
    };
    setReview({ choice, parameters });
  }}>
    <fieldset className="alchemy-grid-3" disabled={blocked}>
      <legend>{text("plusSettings")}</legend>
      <label key={choice?.key}>{text("stopAt")} <input name="target" type="number" required min={nextPlus ?? 1} max={255}
        defaultValue={nextPlus ?? 0} {...invalidField("target")} /></label>
      <label>{text("successDelay")} <input name="success_ms" type="number" required min={0} max={600000} defaultValue={2000}
        {...invalidField("success_ms")} /></label>
      <label>{text("failureDelay")} <input name="failure_ms" type="number" required min={0} max={600000} defaultValue={5000}
        {...invalidField("failure_ms")} /></label>
    </fieldset>
    <fieldset className="alchemy-grid-3" disabled={blocked}>
      <legend>{text("useFrom")}</legend>
      {thresholds.map((key) => {
        const label = material(key);
        return <div className="alchemy-threshold" key={key}>
          <label className="checkbox-option"><input type="checkbox" checked={enables[key] ?? false}
            onChange={(event) => setEnables({ ...enables, [key]: event.target.checked })} /> {label}</label>
          <input aria-label={text("thresholdInput", { material: label })} type="number" name={key} required disabled={!enables[key]}
            min={0} max={255} defaultValue={0} {...invalidField(key)} />
        </div>;
      })}
      <div className="alchemy-threshold">
        <label>{text("attemptLimit")} <input name="attempts" type="number" required min={1} max={10000} defaultValue={100}
          {...invalidField("attempts")} /></label>
      </div>
    </fieldset>
    <div className="actions">
      <label className="checkbox-option"><input type="checkbox" name="skip_failure" disabled={blocked} /> {text("moveOnFailure")}</label>
      <label className="checkbox-option"><input type="checkbox" name="stop_destroyed" disabled={blocked} defaultChecked /> {text("stopDestroyed")}</label>
    </div>
    {activeValidation && <p id={validationId} role="alert">{text("wholeNumber", {
      min: activeValidation.min.toLocaleString(locale), max: activeValidation.max.toLocaleString(locale),
    })}</p>}
    <div className="actions">
      <Button ref={reviewButton} type="submit" disabled={blocked}>{text("reviewPlus")}</Button>
    </div>
  </form>
    <Dialog.Root open={active && review !== null} onOpenChange={(open) => { if (!open) setReview(null); }}>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog stack" initialFocus={reviewTitle}
          finalFocus={() => active && reviewButton.current?.disabled === false ? reviewButton.current : document.getElementById("dashboard-content")}>
          <Dialog.Title ref={reviewTitle} tabIndex={-1}>{text("reviewPlus")}</Dialog.Title>
          <Dialog.Description>{text("reviewPlusOnlyQueues")}</Dialog.Description>
          {review && submitted && <>
            <p>{text("reviewPlusTarget", {
              item: `${review.choice.item.name} ${alchemyGrade(review.choice.item.plus ?? null, locale)}`,
              slot: text("slotNumber", { number: submitted.slot.toLocaleString(locale) }),
              name: character.name, server: character.server,
            })}</p>
            {!current && <p role="status">{text("staleCommand")}</p>}
            <dl className="divided-list">
              <div className="row"><dt>{text("stopAt")}</dt><dd>{alchemyGrade(submitted.target, locale)}</dd></div>
              <div className="row"><dt>{text("successDelay")}</dt><dd>{submitted.success_ms.toLocaleString(locale)}</dd></div>
              <div className="row"><dt>{text("failureDelay")}</dt><dd>{submitted.failure_ms.toLocaleString(locale)}</dd></div>
              <div className="row"><dt>{text("attemptLimit")}</dt><dd>{submitted.attempts.toLocaleString(locale)}</dd></div>
              {thresholds.map((key) => <div key={key} className="row">
                <dt>{text("thresholdInput", { material: material(key) })}</dt>
                <dd>{submitted[key] == null ? text("reviewDisabled") : alchemyGrade(submitted[key], locale)}</dd>
              </div>)}
              <div className="row"><dt>{text("moveOnFailure")}</dt><dd>{text(submitted.skip_failure ? "reviewEnabled" : "reviewDisabled")}</dd></div>
              <div className="row"><dt>{text("stopDestroyed")}</dt><dd>{text(submitted.stop_destroyed ? "reviewEnabled" : "reviewDisabled")}</dd></div>
            </dl>
            <div className="actions">
              <Button type="button" disabled={!current || blocked} onClick={() => {
                if (!current || blocked) return;
                send(submitted);
                setReview(null);
              }}>{text("addToQueue")}</Button>
              <Dialog.Close render={<Button type="button" variant="outline" />}>{text("cancel")}</Dialog.Close>
            </div>
          </>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  </>;
}

function AttemptHistory({ id }: { id: string }) {
  const text = useCopy(alchemyCopy);
  const mode = useCopy(alchemyModes);
  const locale = useLocale();
  const [range, setRange] = useState<AlchemyRange>("7d");
  const client = useQueryClient();
  const versionKey = ["alchemy-history-version", id, range];
  const streaming = useLiveView({ topic: "alchemy_history", character: Number(id), range }, versionKey, true);
  const version = useQuery<{ count: number; latest_id: number | null }>({
    queryKey: versionKey, enabled: false, meta: { characterAccess: true },
  }).data;
  const appliedVersion = useRef<{ id: string; range: AlchemyRange; version: typeof version } | null>(null);
  const history = useInfiniteQuery({
    queryKey: ["alchemy-history", id, range], meta: { characterAccess: true },
    enabled: !streaming || version !== undefined,
    initialPageParam: null as string | null,
    queryFn: async ({ pageParam, signal }) => {
      const search = new URLSearchParams({ character: id, range, kind: "alchemy_attempt" });
      if (pageParam) search.set("before", pageParam);
      const page = await api<JournalPage>(`/api/history?${search}`, { signal });
      return { ...page, receivedAt: Date.now() };
    },
    getNextPageParam: (page) => page.next ?? undefined,
    refetchInterval: ({ state }) => {
      if (state.error) return 15000;
      if (streaming) return false;
      const due = journalRefreshDelay(state.data?.pages ?? [], range);
      return Math.min(due || 15000, 15000);
    },
    refetchOnWindowFocus: !streaming,
  });
  useEffect(() => {
    if (!streaming || !version) {
      appliedVersion.current = null;
      return;
    }
    const applied = appliedVersion.current;
    // Let an already requested older page finish, then re-read the loaded cursor chain.
    if (history.isFetching || (applied?.id === id && applied.range === range && applied.version === version)) return;
    appliedVersion.current = { id, range, version };
    void client.invalidateQueries({ queryKey: ["alchemy-history", id, range], exact: true });
  }, [client, id, range, streaming, version, history.isFetching]);
  const pages = readableQueryData(history);
  const attempts = pages?.pages.flatMap((page) => page.events) ?? [];
  return <section className="panel">
    <h2>{text("attemptHistory")}</h2>
    <label>{text("period")} <select value={range} onChange={(event) => setRange(event.target.value as AlchemyRange)}>
      <option value="24h">{text("hours24")}</option><option value="7d">{text("days7")}</option><option value="30d">{text("days30")}</option>
    </select></label>
    {!pages && history.error ? <p role="alert">{text("historyError")}</p>
      : !pages ? <p role="status">{text("loadingAttempts")}</p>
      : attempts.length === 0 ? <p>{text("noAttempts")}</p>
      : <div className="table-scroll"><table>
        <thead><tr>
          <th scope="col">{text("when")}</th><th scope="col">{text("gear")}</th><th scope="col">{text("slot")}</th>
          <th scope="col">{text("material")}</th><th scope="col">{text("result")}</th><th scope="col">{mode("Plus")}</th>
        </tr></thead>
        <tbody>{attempts.map((event) => <tr key={event.id}>
          <td>{new Date(event.at * 1000).toLocaleString(locale)}</td>
          <th scope="row">{alchemyGearName(event.label, event.alchemy_attempt?.model, locale)}</th>
          <td>{event.alchemy_attempt?.slot.toLocaleString(locale) ?? "—"}</td>
          <td>{alchemyMaterial(event.alchemy_attempt, locale)}</td>
          <td>{event.alchemy_attempt ? text(event.alchemy_attempt.success ? "succeeded" : "failed") : "—"}</td>
          <td>{alchemyGrade(event.amount, locale)}</td>
        </tr>)}</tbody>
      </table></div>}
    {(!streaming || version !== undefined) && history.hasNextPage && <Button variant="outline" disabled={history.isFetching}
      onClick={() => void history.fetchNextPage()}>{text("olderAttempts")}</Button>}
  </section>;
}

function GearSummary({ id }: { id: string }) {
  const text = useCopy(alchemyCopy);
  const locale = useLocale();
  const queryKey = ["alchemy-summary", id];
  const streaming = useLiveView({ topic: "alchemy_summary", character: Number(id) }, queryKey, true);
  const summary = useQuery({
    queryKey, meta: { characterAccess: true },
    queryFn: ({ signal }) => api<{ items: Summary[] }>(`/api/characters/${encodeURIComponent(id)}/alchemy`, { signal }),
    refetchInterval: streaming ? false : 15000,
    refetchOnWindowFocus: !streaming,
  });
  const items = readableQueryData(summary)?.items;
  return <section className="panel">
    <h2>{text("last24")}</h2>
    {!items && summary.error ? <p role="alert">{text("summaryError")}</p>
      : !items ? <p role="status">{text("loadingSummary")}</p>
      : !items.length ? <p>{text("noElixirs")}</p>
      : <div className="table-scroll"><table>
        <thead><tr><th scope="col">{text("gear")}</th><th scope="col" className="num">{text("elixirs")}</th>
          <th scope="col" className="num">{text("best")}</th><th scope="col" className="num">{text("now")}</th></tr></thead>
        <tbody>{items.map((row) => <tr key={row.latest_event_id ?? `${row.slot}:${row.name ?? ""}`}>
          <th scope="row">{alchemyGearName(row.name, row.model, locale)} · {text("slotNumber", { number: row.slot.toLocaleString(locale) })}</th>
          <td className="num">{row.attempts.toLocaleString(locale)}</td><td className="num">{alchemyGrade(row.best, locale)}</td>
          <td className="num">{alchemyGrade(row.current_plus, locale)}</td>
        </tr>)}</tbody>
      </table></div>}
  </section>;
}

export default function CharacterAlchemy({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const text = useCopy(alchemyCopy);
  const modeLabel = useCopy(alchemyModes);
  const guidance = useCopy(alchemyGuidance);
  const commandLabel = useCopy(commandActionCopy);
  const locale = useLocale();
  const [view, setView] = useCharacterTab(id, "alchemy");
  const [lastGear, setLastGear] = useState<AlchemyMode>("Plus");
  const tab = view === "history" ? "history" : "gear";
  const mode = view === "history" ? lastGear : view;
  const [selected, setSelected] = useState("");
  const [attempt, setAttempt] = useState<Request | null>(null);
  const [last, setLast] = useState<{ id: string; action: AlchemyAction } | null>(null);
  const [confirmation, setConfirmation] = useState<{ action: "start_alchemy" | "clear_alchemy_queue"; revision: string } | null>(null);
  const session = useSession().data;
  const cacheScope = session?.cache_scope;
  const appearance = useAppearance(tab === "gear");
  const saveAppearance = useSaveAppearance();
  const showAll = appearance.data?.alchemy_show_all_items === true;
  const choices = alchemyChoices(character.inventory ?? [], character.alchemy_plus_items, showAll);
  const choice = choices.find(({ key }) => key === selected);
  const client = useQueryClient();
  const path = `/api/characters/${encodeURIComponent(id)}/commands`;
  const receipt = useCommandReceipt(id, canWrite ? last?.id ?? null : null);
  const submit = useMutation({
    mutationFn: (request: Request) => post<{ id: string }>(path, csrf, request, { cacheScope }),
    onSuccess: (accepted, request) => {
      setLast({ id: accepted.id, action: request.action });
      setAttempt(null);
      void client.invalidateQueries({ queryKey: ["commands", id] });
    },
    onError: (error) => {
      if (error instanceof ApiError && error.status < 500) setAttempt(null);
    },
  });
  function send(action: AlchemyAction, parameters: Request["parameters"] = {}) {
    if (disabled) return;
    const request = { action, parameters, request_id: crypto.randomUUID() };
    setAttempt(request);
    submit.mutate(request);
  }
  const disabled = !canWrite || !csrf || !cacheScope || session?.user?.locked === true || !character.online || submit.isPending;
  const start = character.alchemy_start_revision;
  const clear = character.alchemy_clear_revision;
  const confirming = confirmation && (confirmation.action === "start_alchemy"
    ? character.dead !== true && start === confirmation.revision
    : clear === confirmation.revision);
  const confirmNative = canWrite && confirmation && <div className="stack">
    <p role="status">{confirming
      ? text(confirmation.action === "start_alchemy" ? "startWarning" : "clearWarning", { name: character.name })
      : text("staleCommand")}</p>
    <div className="actions">
      <Button variant="destructive" disabled={disabled || !confirming} onClick={() => {
        if (!confirming) return;
        send(confirmation.action, { expected_revision: confirmation.revision });
        setConfirmation(null);
      }}>{text(confirmation.action === "start_alchemy" ? "confirmStart" : "confirmClear")}</Button>
      <Button variant="outline" onClick={() => setConfirmation(null)}>{text("cancel")}</Button>
    </div>
  </div>;

  function updateItemScope(showAll: boolean) {
    if (!appearance.data || !session?.csrf_token || session.user?.locked || saveAppearance.isPending) return;
    saveAppearance.mutate({ update: { revision: appearance.data.revision, alchemy_show_all_items: showAll },
      csrf: session.csrf_token, scope: session.cache_scope ?? null });
  }

  const pickerPlaceholder = character.inventory == null ? "waitingBag" : choices.length ? "chooseItem"
    : showAll ? "emptyBag" : character.alchemy_plus_items == null ? "eligibilityUnknown" : "noEligibleGear";

  return <div className="stack">
    <nav className="segmented" aria-label={text("panels")}>
      <Button type="button" variant="ghost" aria-pressed={tab === "gear"}
        onClick={() => setView(mode)}>{text("gear")}</Button>
      <Button type="button" variant="ghost" aria-pressed={tab === "history"}
        onClick={() => { setLastGear(mode); setView("history"); }}>{text("history")}</Button>
    </nav>
    {tab === "history" ? <AttemptHistory id={id} /> : <div className="alchemy-workspace">
      <div className="alchemy-gear">
        <section className="panel stack" aria-label={text("gear")}>
          <Tabs.Root value={mode} onValueChange={setView} className="stack">
            <Tabs.List className="segmented inventory-tabs" aria-label={text("gearMode")}>
              {gearModes.map((value) => <Tabs.Tab key={value} value={value}
                className={buttonVariants({ variant: "ghost" })}>{modeLabel(value)}</Tabs.Tab>)}
            </Tabs.List>
            <div className="stack alchemy-item-picker">
              <label>{text("item")} <select value={choice?.key ?? ""} disabled={choices.length === 0}
                onChange={(event) => setSelected(event.target.value)}>
                <option value="">{text(pickerPlaceholder)}</option>
                {choices.map(({ item, key }) => <option key={item.slot} value={key}>
                  {item.name}{item.plus ? ` ${alchemyGrade(item.plus, locale)}` : ""} · {text("slotNumber", { number: item.slot.toLocaleString(locale) })}
                </option>)}
              </select></label>
              <label><input type="checkbox" checked={showAll}
                disabled={!appearance.data || !session?.csrf_token || session.user?.locked || saveAppearance.isPending}
                onChange={(event) => updateItemScope(event.target.checked)} /> {text("showAll")}</label>
              {(saveAppearance.error || appearance.error) && <p role="alert">{text("appearanceError")}</p>}
            </div>
            <Tabs.Panel value="Plus" keepMounted>
              {choice && !choice.revision && <p className="muted">{text("itemIneligible")}</p>}
              {canWrite && <div className="stack">
                <PlusForm choice={choice} active={mode === "Plus"} character={character}
                  disabled={disabled || character.dead === true} send={(values) => send("add_alchemy_plus", values)} />
                {(typeof start === "string" || character.stop_alchemy_controls === true) && <div className="actions">
                  {typeof start === "string" && <Button variant="outline" disabled={disabled || character.dead === true}
                    onClick={() => setConfirmation({ action: "start_alchemy", revision: start })}>{commandLabel("start_alchemy")}</Button>}
                  {character.stop_alchemy_controls === true && <Button variant="outline" disabled={disabled}
                    onClick={() => { setConfirmation(null); send("stop_alchemy"); }}>{commandLabel("stop_alchemy")}</Button>}
                </div>}
                {confirmation?.action === "start_alchemy" && confirmNative}
              </div>}
            </Tabs.Panel>
            {guidanceModes.map((value) => <Tabs.Panel key={value} value={value}>
              <p>{guidance(value)}</p>
            </Tabs.Panel>)}
          </Tabs.Root>
          {canWrite && submit.error && <><p role="alert">{submit.error instanceof ApiError && submit.error.status === 409
            && submit.error.message === "The browser session changed. Try again."
              ? <RequestErrorText error={submit.error} /> : text(submitErrorKey(submit.error))}</p>
            {attempt && <Button variant="outline" disabled={disabled} onClick={() => submit.mutate(attempt)}>{text("retry")}</Button>}</>}
          {canWrite && (receipt.error || receipt.status === "unavailable") && <p role="alert">{text("receiptError")}</p>}
          {canWrite && last && receipt.status && receipt.status !== "unavailable"
            && <p role="status">{alchemyCommandResult(last.action, receipt.status, locale)}</p>}
        </section>
        <aside className="stack" aria-label={text("summaryAndQueue")}>
          <GearSummary id={id} />
          <section className="panel stack">
            <h2>{text("queue")}</h2>
            {character.alchemy_running === true && <p>{text("started")}</p>}
            {character.alchemy_queue == null ? <p>{text("queueUnavailable")}</p>
              : !character.alchemy_queue.length ? <p>{text("emptyQueue")}</p>
              : <div className="table-scroll"><table>
                <thead><tr><th scope="col">{text("type")}</th><th scope="col">{text("item")}</th></tr></thead>
                <tbody>{character.alchemy_queue.map((job) => {
                  const item = `${job.name} · ${text("slotNumber", { number: job.slot.toLocaleString(locale) })}`;
                  const target = text("queueTarget", { item, plus: alchemyGrade(job.target, locale) });
                  return <tr key={job.slot}>
                    <td>{modeLabel("Plus")}</td><th scope="row">{job.ready ? target : text("changedQueueItem", { item: target })}</th>
                  </tr>;
                })}</tbody>
              </table></div>}
            {canWrite && typeof clear === "string" && <div className="actions">
              <Button variant="outline" disabled={disabled}
                onClick={() => setConfirmation({ action: "clear_alchemy_queue", revision: clear })}>{commandLabel("clear_alchemy_queue")}</Button>
            </div>}
            {confirmation?.action === "clear_alchemy_queue" && confirmNative}
          </section>
        </aside>
      </div>
    </div>}
  </div>;
}
