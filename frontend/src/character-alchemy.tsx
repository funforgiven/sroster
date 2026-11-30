import { useState } from "react";
import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post, type Character, type Item } from "./lib/api";
import { alchemyActions, type AlchemyAction } from "./lib/commands";
import type { HistoryEvent } from "./lib/history-events";

const thresholds = {
  powder_from: "Lucky powder / Proof",
  astral_from: "Astral",
  steady_from: "Steady",
  immortal_from: "Immortal",
  lucky_from: "Lucky stone",
};
type Threshold = keyof typeof thresholds;
type Summary = { name: string | null; slot: number; attempts: number; best: number | null; latest_plus: number | null };
type Request = { action: AlchemyAction; parameters: Record<string, number | boolean | string | null>; request_id: string };
type Receipt = { id: string; action: AlchemyAction; status: string };

function grade(plus: number | null) { return plus == null ? "—" : `+${plus}`; }

function PlusForm({ items, revisions, disabled, send }: {
  items: Item[];
  revisions: Record<string, string>;
  disabled: boolean;
  send: (parameters: Request["parameters"]) => void;
}) {
  const [selected, setSelected] = useState("");
  const eligible = items.filter((item) => revisions[item.slot] && typeof item.plus === "number" && item.plus < 255);
  const choice = eligible.find((item) => `${item.slot}:${revisions[item.slot]}` === selected);
  const [enables, setEnables] = useState<Partial<Record<Threshold, boolean>>>({});
  if (!eligible.length) return <p>No eligible carried gear in this report.</p>;

  return <form className="stack" onSubmit={(event) => {
    event.preventDefault();
    if (!choice || disabled) return;
    const values = new FormData(event.currentTarget);
    send({
      slot: choice.slot, expected_revision: revisions[choice.slot],
      target: Number(values.get("target")), success_ms: Number(values.get("success_ms")),
      failure_ms: Number(values.get("failure_ms")), attempts: Number(values.get("attempts")),
      skip_failure: values.has("skip_failure"), stop_destroyed: values.has("stop_destroyed"),
      ...Object.fromEntries(Object.keys(thresholds).map((field) => [field,
        enables[field as Threshold] ? Number(values.get(field)) : null])),
    });
  }}>
    <div className="actions">
      <label>Gear <select value={choice ? selected : ""} onChange={(event) => setSelected(event.target.value)}>
        <option value="">Choose carried gear</option>
        {eligible.map((item) => <option key={item.slot} value={`${item.slot}:${revisions[item.slot]}`}>
          {item.name} · {grade(item.plus ?? null)} · slot {item.slot}
        </option>)}
      </select></label>
      <label key={selected}>Stop at <input name="target" type="number" required min={(choice?.plus ?? 0) + 1} max={255}
        defaultValue={Math.min(255, (choice?.plus ?? 0) + 1)} /></label>
      <label>Success delay (ms) <input name="success_ms" type="number" required min={0} max={600000} defaultValue={2000} /></label>
      <label>Failure delay (ms) <input name="failure_ms" type="number" required min={0} max={600000} defaultValue={5000} /></label>
      <label>Attempt limit <input name="attempts" type="number" required min={1} max={10000} defaultValue={100} /></label>
    </div>
    <fieldset disabled={disabled}>
      <legend>Use from a plus level</legend>
      <div className="actions">{Object.entries(thresholds).map(([name, label]) => {
        const key = name as Threshold;
        return <div key={key}>
          <label><input type="checkbox" checked={enables[key] ?? false}
            onChange={(event) => setEnables({ ...enables, [key]: event.target.checked })} /> {label}</label>{" "}
          <input aria-label={`${label} from plus`} type="number" name={key} required disabled={!enables[key]}
            min={0} max={255} defaultValue={0} />
        </div>;
      })}</div>
    </fieldset>
    <div className="actions">
      <label><input type="checkbox" name="skip_failure" /> Move on after plus failure</label>
      <label><input type="checkbox" name="stop_destroyed" defaultChecked /> Stop if an item is destroyed</label>
      <Button type="submit" disabled={!choice || disabled}>Add Plus job</Button>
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
      : attempts.length === 0 ? <p>No elixir attempts reported in this period.</p>
      : <div className="table-scroll"><table>
        <thead><tr><th scope="col">When</th><th scope="col">Gear</th><th scope="col">Slot</th><th scope="col">Result</th><th scope="col">Plus</th></tr></thead>
        <tbody>{attempts.map((event) => <tr key={event.id}>
          <td>{new Date(event.at * 1000).toLocaleString()}</td><th scope="row">{event.label ?? "Unknown item"}</th>
          <td>{event.alchemy_attempt?.slot ?? "—"}</td>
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
        <thead><tr><th scope="col">Gear</th><th scope="col">Elixirs</th><th scope="col">Best</th><th scope="col">Last result</th></tr></thead>
        <tbody>{summary.data.items.map((row) => <tr key={`${row.slot}:${row.name ?? ""}`}>
          <th scope="row">{row.name ?? "Unknown item"} · slot {row.slot}</th>
          <td>{row.attempts}</td><td>{grade(row.best)}</td><td>{grade(row.latest_plus)}</td>
        </tr>)}</tbody>
      </table></div>}
  </section>;
}

export default function CharacterAlchemy({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const [tab, setTab] = useState<"gear" | "history">("gear");
  const [attempt, setAttempt] = useState<Request | null>(null);
  const [last, setLast] = useState<string | null>(null);
  const [confirmation, setConfirmation] = useState<{ action: "start_alchemy" | "clear_alchemy_queue"; revision: string } | null>(null);
  const client = useQueryClient();
  const path = `/api/characters/${encodeURIComponent(id)}/commands`;
  const receipts = useQuery({
    queryKey: ["commands", id], enabled: last !== null && canWrite, meta: { characterAccess: true },
    queryFn: () => api<{ commands: Receipt[] }>(path),
    refetchInterval: (query) => query.state.data?.commands.some((cmd) => cmd.id === last && ["queued", "dispatched"].includes(cmd.status)) ? 1500 : 10000,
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
    const request = { action, parameters, request_id: crypto.randomUUID() };
    setAttempt(request);
    submit.mutate(request);
  }
  const receipt = receipts.data?.commands.find((cmd) => cmd.id === last);
  const disabled = !canWrite || !character.online || submit.isPending;
  const start = character.alchemy_start_revision;
  const clear = character.alchemy_clear_revision;
  const confirming = confirmation && (confirmation.action === "start_alchemy" ? start : clear) === confirmation.revision;

  return <div className="stack">
    <nav className="actions" aria-label="Alchemy panels">
      <Button type="button" variant={tab === "gear" ? "default" : "outline"} aria-pressed={tab === "gear"} onClick={() => setTab("gear")}>Gear</Button>
      <Button type="button" variant={tab === "history" ? "default" : "outline"} aria-pressed={tab === "history"} onClick={() => setTab("history")}>History</Button>
    </nav>
    {tab === "history" ? <AttemptHistory id={id} /> : <>
      <section className="panel">
        <h2>Plus</h2>
        {canWrite && character.alchemy_plus_items && <PlusForm items={character.inventory ?? []}
          revisions={character.alchemy_plus_items} disabled={disabled} send={(values) => send("add_alchemy_plus", values)} />}
        {canWrite && <div className="actions">
          {typeof start === "string" && <Button variant="outline" disabled={disabled}
            onClick={() => setConfirmation({ action: "start_alchemy", revision: start })}>Start alchemy</Button>}
          {character.stop_alchemy_controls === true && <Button variant="outline" disabled={disabled}
            onClick={() => { setConfirmation(null); send("stop_alchemy"); }}>Stop alchemy</Button>}
          {typeof clear === "string" && <Button variant="outline" disabled={disabled}
            onClick={() => setConfirmation({ action: "clear_alchemy_queue", revision: clear })}>Clear phBot queue</Button>}
        </div>}
        {canWrite && confirmation && confirming && <div className="actions">
          <p role="status">{confirmation.action === "start_alchemy"
            ? `Start ${character.name}’s native queue, including any jobs added in phBot? This spends materials and can destroy gear.`
            : `Clear every alchemy job for ${character.name}, including jobs added in phBot?`}</p>
          <Button variant="destructive" disabled={disabled} onClick={() => {
            send(confirmation.action, { expected_revision: confirmation.revision });
            setConfirmation(null);
          }}>Confirm</Button>
          <Button variant="outline" onClick={() => setConfirmation(null)}>Cancel</Button>
        </div>}
        {canWrite && submit.error && <><p role="alert">{submit.error.message}</p>
          {attempt && <Button variant="outline" disabled={disabled} onClick={() => submit.mutate(attempt)}>Retry same request</Button>}</>}
        {canWrite && receipts.error && <p role="alert">{receipts.error.message}</p>}
        {canWrite && receipt && <p role="status">{alchemyActions[receipt.action]} · {receipt.status}</p>}
      </section>
      <section className="panel">
        <h2>Sroster queue</h2>
        {character.alchemy_running === true && <p>phBot accepted Start.</p>}
        {character.alchemy_queue == null ? <p>Queue observations are unavailable.</p>
          : !character.alchemy_queue.length ? <p>No jobs tracked from Sroster.</p>
          : <ol>{character.alchemy_queue.map((job) => <li key={job.slot}>
            {job.name} · slot {job.slot} · target {grade(job.target)}{!job.ready && " · item changed"}
          </li>)}</ol>}
      </section>
      <GearSummary id={id} />
    </>}
  </div>;
}
