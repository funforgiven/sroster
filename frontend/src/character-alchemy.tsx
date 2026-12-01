import { useState } from "react";
import { Tabs } from "@base-ui/react/tabs";
import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, buttonVariants } from "./components/ui/button";
import { alchemyChoices, type AlchemyChoice } from "./lib/alchemy-choices";
import { api, post, type Character } from "./lib/api";
import { useLiveView } from "./lib/live-views";
import { useAppearance, useSaveAppearance } from "./lib/appearance";
import { alchemyActions, type AlchemyAction } from "./lib/commands";
import type { HistoryEvent } from "./lib/history-events";
import { useSession } from "./lib/session";

const gearModes = ["Plus", "Attribute", "Alchemic", "Dismantle", "Disjoint", "Upgrade", "Job Blues"] as const;
type GearMode = (typeof gearModes)[number];
const modeGuidance: Record<Exclude<GearMode, "Plus">, string> = {
  Attribute: "Use phBot to apply attribute stones and change an item’s stat percentages.",
  Alchemic: "Use phBot to apply magic stones and change an item’s magic options.",
  Dismantle: "Dismantling destroys the selected item in exchange for materials. Review and dismantle items directly in phBot.",
  Disjoint: "Use phBot for disjoint operations on carried items.",
  Upgrade: "Use phBot to upgrade eligible items.",
  "Job Blues": "Use phBot to apply magic options to job equipment.",
};

const thresholds = {
  powder_from: "Lucky powder / Proof",
  astral_from: "Astral",
  steady_from: "Steady",
  immortal_from: "Immortal",
  lucky_from: "Lucky stone",
};
type Threshold = keyof typeof thresholds;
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
type Receipt = { id: string; action: AlchemyAction; status: string };

function grade(plus: number | null) { return plus == null ? "—" : `+${plus}`; }

function attemptMaterial(attempt: HistoryEvent["alchemy_attempt"]) {
  if (!attempt) return "—";
  const stone = attempt.stone;
  if (!stone) return "Elixir";
  return stone.name ?? `${stone.kind === "magic" ? "Magic or bless stone" : "Attribute stone"} · Model ${stone.model}`;
}

function gearName(name: string | null, model: number | null | undefined) {
  if (model == null) return name ?? "Unknown item";
  return name ? `${name} · model ${model}` : `Model ${model}`;
}

function PlusForm({ choice, disabled, send }: {
  choice?: AlchemyChoice;
  disabled: boolean;
  send: (parameters: Request["parameters"]) => void;
}) {
  const [enables, setEnables] = useState<Partial<Record<Threshold, boolean>>>({});
  const nextPlus = choice?.revision && choice.item.plus !== undefined ? choice.item.plus + 1 : null;
  const blocked = disabled || !choice?.revision;

  return <form className="stack" onSubmit={(event) => {
    event.preventDefault();
    if (!choice?.revision || disabled) return;
    const values = new FormData(event.currentTarget);
    send({
      slot: choice.item.slot, expected_revision: choice.revision,
      target: Number(values.get("target")), success_ms: Number(values.get("success_ms")),
      failure_ms: Number(values.get("failure_ms")), attempts: Number(values.get("attempts")),
      skip_failure: values.has("skip_failure"), stop_destroyed: values.has("stop_destroyed"),
      ...Object.fromEntries(Object.keys(thresholds).map((field) => [field,
        enables[field as Threshold] ? Number(values.get(field)) : null])),
    });
  }}>
    <fieldset className="alchemy-grid-3" disabled={blocked}>
      <legend>Plus settings</legend>
      <label key={choice?.key}>Stop at <input name="target" type="number" required min={nextPlus ?? 1} max={255}
        defaultValue={nextPlus ?? 0} /></label>
      <label>Success delay (ms) <input name="success_ms" type="number" required min={0} max={600000} defaultValue={2000} /></label>
      <label>Failure delay (ms) <input name="failure_ms" type="number" required min={0} max={600000} defaultValue={5000} /></label>
    </fieldset>
    <fieldset className="alchemy-grid-3" disabled={blocked}>
      <legend>Use from a plus level</legend>
      {Object.entries(thresholds).map(([name, label]) => {
        const key = name as Threshold;
        return <div className="alchemy-threshold" key={key}>
          <label className="checkbox-option"><input type="checkbox" checked={enables[key] ?? false}
            onChange={(event) => setEnables({ ...enables, [key]: event.target.checked })} /> {label}</label>
          <input aria-label={`${label} from plus`} type="number" name={key} required disabled={!enables[key]}
            min={0} max={255} defaultValue={0} />
        </div>;
      })}
      <div className="alchemy-threshold">
        <label>Attempt limit <input name="attempts" type="number" required min={1} max={10000} defaultValue={100} /></label>
      </div>
    </fieldset>
    <div className="actions">
      <label className="checkbox-option"><input type="checkbox" name="skip_failure" disabled={blocked} /> Move on after plus failure</label>
      <label className="checkbox-option"><input type="checkbox" name="stop_destroyed" disabled={blocked} defaultChecked /> Stop if an item is destroyed</label>
    </div>
    <div className="actions">
      <Button type="submit" disabled={blocked}>Add to queue</Button>
    </div>
  </form>;
}

function AttemptHistory({ id }: { id: string }) {
  const [range, setRange] = useState("7d");
  const history = useInfiniteQuery({
    queryKey: ["alchemy-history", id, range], meta: { characterAccess: true },
    initialPageParam: null as string | null,
    queryFn: ({ pageParam }) => {
      const search = new URLSearchParams({ character: id, range, kind: "alchemy_attempt" });
      if (pageParam) search.set("before", pageParam);
      return api<{ events: HistoryEvent[]; next: string | null }>(`/api/history?${search}`);
    },
    getNextPageParam: (page) => page.next ?? undefined,
    refetchInterval: 15000,
  });
  const attempts = history.data?.pages.flatMap((page) => page.events) ?? [];
  return <section className="panel">
    <h2>Attempt history</h2>
    <label>Period <select value={range} onChange={(event) => setRange(event.target.value)}>
      <option value="24h">24 hours</option><option value="7d">7 days</option><option value="30d">30 days</option>
    </select></label>
    {history.error ? <p role="alert">{history.error.message}</p>
      : history.isPending ? <p role="status">Loading alchemy attempts…</p>
      : attempts.length === 0 ? <p>No alchemy attempts reported in this period.</p>
      : <div className="table-scroll"><table>
        <thead><tr><th scope="col">When</th><th scope="col">Gear</th><th scope="col">Slot</th><th scope="col">Material</th><th scope="col">Result</th><th scope="col">Plus</th></tr></thead>
        <tbody>{attempts.map((event) => <tr key={event.id}>
          <td>{new Date(event.at * 1000).toLocaleString()}</td>
          <th scope="row">{gearName(event.label, event.alchemy_attempt?.model)}</th>
          <td>{event.alchemy_attempt?.slot ?? "—"}</td>
          <td>{attemptMaterial(event.alchemy_attempt)}</td>
          <td>{event.alchemy_attempt ? event.alchemy_attempt.success ? "Succeeded" : "Failed" : "—"}</td><td>{grade(event.amount)}</td>
        </tr>)}</tbody>
      </table></div>}
    {history.hasNextPage && <Button variant="outline" disabled={history.isFetchingNextPage}
      onClick={() => void history.fetchNextPage()}>Older attempts</Button>}
  </section>;
}

function GearSummary({ id }: { id: string }) {
  const summary = useQuery({
    queryKey: ["alchemy-summary", id], meta: { characterAccess: true },
    queryFn: () => api<{ items: Summary[] }>(`/api/characters/${encodeURIComponent(id)}/alchemy`),
    refetchInterval: 15000,
  });
  return <section className="panel">
    <h2>Last 24 hours</h2>
    {summary.error ? <p role="alert">{summary.error.message}</p>
      : summary.isPending ? <p role="status">Loading alchemy summary…</p>
      : !summary.data?.items.length ? <p>No elixir attempts reported.</p>
      : <div className="table-scroll"><table>
        <thead><tr><th scope="col">Gear</th><th scope="col">Elixirs</th><th scope="col">Best</th><th scope="col">Now</th></tr></thead>
        <tbody>{summary.data.items.map((row) => <tr key={row.latest_event_id ?? `${row.slot}:${row.name ?? ""}`}>
          <th scope="row">{gearName(row.name, row.model)} · slot {row.slot}</th>
          <td>{row.attempts}</td><td>{grade(row.best)}</td><td>{grade(row.current_plus)}</td>
        </tr>)}</tbody>
      </table></div>}
  </section>;
}

export default function CharacterAlchemy({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const [tab, setTab] = useState<"gear" | "history">("gear");
  const [mode, setMode] = useState<GearMode>("Plus");
  const [selected, setSelected] = useState("");
  const [attempt, setAttempt] = useState<Request | null>(null);
  const [last, setLast] = useState<string | null>(null);
  const [confirmation, setConfirmation] = useState<{ action: "start_alchemy" | "clear_alchemy_queue"; revision: string } | null>(null);
  const session = useSession().data;
  const appearance = useAppearance(tab === "gear");
  const saveAppearance = useSaveAppearance();
  const showAll = appearance.data?.alchemy_show_all_items === true;
  const choices = alchemyChoices(character.inventory ?? [], character.alchemy_plus_items, showAll);
  const choice = choices.find(({ key }) => key === selected);
  const client = useQueryClient();
  const path = `/api/characters/${encodeURIComponent(id)}/commands`;
  const queryKey = ["commands", id];
  const observeReceipts = last !== null && canWrite;
  const streaming = useLiveView({ topic: "commands", character: Number(id), receipt: null }, queryKey, observeReceipts);
  const receipts = useQuery({
    queryKey, enabled: observeReceipts, meta: { characterAccess: true },
    queryFn: ({ signal }) => api<{ commands: Receipt[] }>(path, { signal }),
    refetchInterval: (query) => streaming ? false
      : query.state.data?.commands.some((cmd) => cmd.id === last && ["queued", "dispatched"].includes(cmd.status)) ? 1500 : 10000,
    refetchOnWindowFocus: !streaming,
  });
  const submit = useMutation({
    mutationFn: (request: Request) => post<{ id: string }>(path, csrf, request),
    onSuccess: (accepted) => {
      setLast(accepted.id);
      setAttempt(null);
      void client.invalidateQueries({ queryKey: ["commands", id] });
    },
  });
  function send(action: AlchemyAction, parameters: Request["parameters"] = {}) {
    if (disabled) return;
    const request = { action, parameters, request_id: crypto.randomUUID() };
    setAttempt(request);
    submit.mutate(request);
  }
  const receipt = receipts.data?.commands.find((cmd) => cmd.id === last);
  const disabled = !canWrite || !csrf || !character.online || submit.isPending;
  const start = character.alchemy_start_revision;
  const clear = character.alchemy_clear_revision;
  const confirming = confirmation && (confirmation.action === "start_alchemy" ? start : clear) === confirmation.revision;
  const confirmNative = canWrite && confirmation && confirming && <div className="stack">
    <p role="status">{confirmation.action === "start_alchemy"
      ? `Start ${character.name}’s native queue, including jobs added in phBot? This spends materials and can destroy gear.`
      : `Clear every alchemy job for ${character.name}, including jobs added in phBot?`}</p>
    <div className="actions">
      <Button variant="destructive" disabled={disabled} onClick={() => {
        send(confirmation.action, { expected_revision: confirmation.revision });
        setConfirmation(null);
      }}>{confirmation.action === "start_alchemy" ? "Confirm start" : "Confirm clear"}</Button>
      <Button variant="outline" onClick={() => setConfirmation(null)}>Cancel</Button>
    </div>
  </div>;

  function updateItemScope(showAll: boolean) {
    if (!appearance.data || !session?.csrf_token || session.user?.locked || saveAppearance.isPending) return;
    saveAppearance.mutate({ update: { revision: appearance.data.revision, alchemy_show_all_items: showAll },
      csrf: session.csrf_token, scope: session.cache_scope ?? null });
  }

  const pickerPlaceholder = character.inventory == null ? "Waiting for carried inventory"
    : choices.length ? "Choose a carried item"
    : showAll ? "Carried bag is empty"
    : character.alchemy_plus_items == null ? "Plus eligibility unavailable" : "No eligible carried gear";

  return <div className="stack">
    <nav className="segmented" aria-label="Alchemy panels">
      <Button type="button" variant={tab === "gear" ? "default" : "outline"} aria-pressed={tab === "gear"} onClick={() => setTab("gear")}>Gear</Button>
      <Button type="button" variant={tab === "history" ? "default" : "outline"} aria-pressed={tab === "history"} onClick={() => setTab("history")}>History</Button>
    </nav>
    {tab === "history" ? <AttemptHistory id={id} /> : <div className="alchemy-workspace">
      <div className="alchemy-gear">
        <section className="panel stack" aria-label="Alchemy gear">
          <Tabs.Root value={mode} onValueChange={setMode} className="stack">
            <Tabs.List className="segmented inventory-tabs" aria-label="Gear mode">
              {gearModes.map((value) => <Tabs.Tab key={value} value={value}
                className={buttonVariants({ variant: "outline" })}>{value}</Tabs.Tab>)}
            </Tabs.List>
            <div className="stack alchemy-item-picker">
              <label>Item <select value={choice?.key ?? ""} disabled={choices.length === 0} onChange={(event) => setSelected(event.target.value)}>
                <option value="">{pickerPlaceholder}</option>
                {choices.map(({ item, key }) => <option key={item.slot} value={key}>
                  {item.name}{item.plus ? ` ${grade(item.plus)}` : ""} · slot {item.slot}
                </option>)}
              </select></label>
              <label><input type="checkbox" checked={showAll}
                disabled={!appearance.data || !session?.csrf_token || session.user?.locked || saveAppearance.isPending}
                onChange={(event) => updateItemScope(event.target.checked)} /> Show every item</label>
              {(saveAppearance.error || appearance.error) && <p role="alert">{(saveAppearance.error ?? appearance.error)?.message}</p>}
            </div>
            <Tabs.Panel value="Plus" keepMounted>
              {choice && !choice.revision && <p className="muted">Plus is unavailable for this item in the current report.</p>}
              {canWrite && <div className="stack">
                <PlusForm choice={choice} disabled={disabled} send={(values) => send("add_alchemy_plus", values)} />
                {(typeof start === "string" || character.stop_alchemy_controls === true) && <div className="actions">
                  {typeof start === "string" && <Button variant="outline" disabled={disabled}
                    onClick={() => setConfirmation({ action: "start_alchemy", revision: start })}>Start alchemy</Button>}
                  {character.stop_alchemy_controls === true && <Button variant="outline" disabled={disabled}
                    onClick={() => { setConfirmation(null); send("stop_alchemy"); }}>Stop alchemy</Button>}
                </div>}
                {confirmation?.action === "start_alchemy" && confirmNative}
              </div>}
            </Tabs.Panel>
            {Object.entries(modeGuidance).map(([value, guidance]) => <Tabs.Panel key={value} value={value}>
              <p>{guidance}</p>
            </Tabs.Panel>)}
          </Tabs.Root>
          {canWrite && submit.error && <><p role="alert">{submit.error.message}</p>
            {attempt && <Button variant="outline" disabled={disabled} onClick={() => submit.mutate(attempt)}>Retry same request</Button>}</>}
          {canWrite && receipts.error && <p role="alert">{receipts.error.message}</p>}
          {canWrite && receipt && <p role="status">{alchemyActions[receipt.action]} · {receipt.status}</p>}
        </section>
        <aside className="stack" aria-label="Alchemy summary and queue">
          <GearSummary id={id} />
          <section className="panel stack">
            <h2>Sroster queue</h2>
            {character.alchemy_running === true && <p>phBot accepted Start.</p>}
            {character.alchemy_queue == null ? <p>Queue observations are unavailable.</p>
              : !character.alchemy_queue.length ? <p>No jobs tracked from Sroster.</p>
              : <div className="table-scroll"><table>
                <thead><tr><th scope="col">Type</th><th scope="col">Item</th></tr></thead>
                <tbody>{character.alchemy_queue.map((job) => <tr key={job.slot}>
                  <td>Plus</td><th scope="row">{job.name} · slot {job.slot} · target {grade(job.target)}{!job.ready && " · item changed"}</th>
                </tr>)}</tbody>
              </table></div>}
            {canWrite && typeof clear === "string" && <div className="actions">
              <Button variant="outline" disabled={disabled}
                onClick={() => setConfirmation({ action: "clear_alchemy_queue", revision: clear })}>Clear queue</Button>
            </div>}
            {confirmation?.action === "clear_alchemy_queue" && confirmNative}
          </section>
        </aside>
      </div>
    </div>}
  </div>;
}
