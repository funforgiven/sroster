import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { ApiError, api, post, type Character } from "./lib/api";
import { profileLabel } from "./native-selection";
import { useRouteLibrary } from "./route-library";

type Assignment = {
  profile: string;
  camp: string;
  expected_revision: string;
  script_id: number;
};
type Request = { action: "assign_training_script"; request_id: string; parameters: Assignment };

export function TrainingScript({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const [selected, setSelected] = useState(0);
  const [review, setReview] = useState<Assignment | null>(null);
  const [attempt, setAttempt] = useState<Request | null>(null);
  const [receipt, setReceipt] = useState<string | null>(null);
  const client = useQueryClient();
  const profile = typeof character.profile === "string" ? character.profile : null;
  const camp = character.camp;
  const revision = typeof character.training_script_revision === "string" ? character.training_script_revision : null;
  const eligible = canWrite && character.online && profile !== null && !!camp && revision !== null;
  const library = useRouteLibrary(character.id, eligible);
  const entry = library.data?.scripts.find((script) => script.id === selected);
  const route = useQuery({
    queryKey: ["training-script-source", character.id, entry?.id],
    meta: { characterAccess: true },
    enabled: eligible && !!entry,
    queryFn: () => api<{ training_compatible: boolean }>(
      `/api/characters/${encodeURIComponent(id)}/routes/${entry!.id}`,
    ),
  });
  const submit = useMutation({
    mutationFn: (request: Request) => post<{ id: string }>(
      `/api/characters/${encodeURIComponent(id)}/commands`, csrf, request,
    ),
    onSuccess: ({ id: command }) => {
      setReceipt(command);
      setAttempt(null);
      setReview(null);
    },
    onError: (error) => {
      if (error instanceof ApiError && error.status < 500) setAttempt(null);
    },
  });
  const receipts = useQuery({
    queryKey: ["training-script-save", receipt], meta: { characterAccess: true }, enabled: receipt !== null,
    queryFn: () => api<{ commands: { status: string }[] }>(
      `/api/commands/receipts?ids=${encodeURIComponent(receipt!)}`,
    ),
    refetchInterval: (query) => {
      const status = query.state.data?.commands[0]?.status;
      return status == null || status === "queued" || status === "dispatched" ? 1500 : false;
    },
  });
  const status = receipts.data?.commands[0]?.status;
  useEffect(() => {
    if (status === "done") {
      void client.invalidateQueries({ queryKey: ["training", id] });
      void client.invalidateQueries({ queryKey: ["character", id] });
    }
  }, [client, id, status]);
  const working = submit.isPending || (receipt !== null && (status == null || status === "queued" || status === "dispatched"));
  const locked = working || attempt !== null;
  const current = !!review && profile === review.profile && camp === review.camp && revision === review.expected_revision
    && entry?.id === review.script_id;
  const ready = eligible && !!entry && route.data?.training_compatible === true && !locked;
  return <section className="panel stack" aria-labelledby="training-script-heading">
    <h2 id="training-script-heading">Assign a walk script</h2>
    {!eligible ? <p>{camp ? `Assignment is unavailable for ${camp} from this session or publisher.` : "Select an active training area to assign a script."}</p>
      : <p>{character.server} · {profileLabel(profile)} · {camp}</p>}
    {eligible && (library.error ? <p role="alert">{library.error.message}</p>
      : !library.data ? <p role="status">Loading saved scripts…</p>
        : library.data.scripts.length === 0 ? <p>
          Save a walk script from the <Link to="/characters/$id" params={{ id }} search={{ panel: "map" }}>character map</Link>.
        </p> : <label>Saved script{" "}
          <select value={entry?.id ?? ""} disabled={locked} onChange={(event) => {
            setSelected(Number(event.target.value));
            setReview(null);
          }}>
            <option value="">Choose a script</option>
            {library.data.scripts.map((script) => <option key={script.id} value={script.id}>{script.name}</option>)}
          </select>
        </label>)}
    {eligible && route.error && <p role="alert">{route.error.message}</p>}
    {eligible && entry && route.data?.training_compatible === false &&
      <p role="status">This script contains commands outside the supported walk, wait and teleport format.</p>}
    {review && <p>
      Assign {entry?.name ?? "the selected script"} to {review.camp} on {character.name} in {profileLabel(review.profile)}.
      {!current && " The target changed. Review the current area again."}
    </p>}
    <div className="actions">
      {review && current ? <>
        <Button type="button" disabled={!ready} onClick={() => {
          const request: Request = {
            action: "assign_training_script", request_id: crypto.randomUUID(), parameters: review,
          };
          setAttempt(request);
          submit.mutate(request);
        }}>Confirm assignment</Button>
        <Button type="button" variant="outline" disabled={locked} onClick={() => setReview(null)}>Cancel review</Button>
      </> : eligible && <Button type="button" disabled={!ready} onClick={() => {
        if (profile !== null && camp && revision !== null && entry) {
          setReview({ profile, camp, expected_revision: revision, script_id: entry.id });
        }
      }}>Review assignment</Button>}
      {attempt && submit.isError && <Button type="button" variant="outline" disabled={working}
        onClick={() => submit.mutate(attempt)}>Retry same request</Button>}
    </div>
    {submit.error && <p role="alert">{submit.error.message}</p>}
    {receipts.error && <p role="alert">Unable to load the assignment receipt.</p>}
    {receipt && <p role="status">Script assignment · {status ?? "Waiting for receipt"}</p>}
  </section>;
}
