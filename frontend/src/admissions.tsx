import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

type Candidate = {
  id: string;
  name: string;
  server: string;
  installation: string;
  installation_active: boolean;
  state: "approved" | "pending" | "ignored";
  first_seen: number;
};
type Edit =
  | { ask_first: boolean }
  | {
      character: Candidate;
      action: "approve" | "ignore" | "reconsider";
    };
const key = ["admissions"];
const path = "/api/admissions";
const stateLabels = {
  pending: "Waiting for approval",
  approved: "Waiting for next report",
  ignored: "Ignored",
};

export default function Admissions({ csrf }: { csrf: string }) {
  const client = useQueryClient();
  const session = useSession();
  const list = useQuery({
    queryKey: key,
    queryFn: () => api<{ ask_first: boolean; characters: Candidate[] }>(path),
    refetchInterval: 5000,
  });
  const change = useMutation({
    mutationFn: (edit: Edit) => {
      const candidate = "character" in edit;
      return api<void>(candidate ? `${path}/${edit.character.id}` : path, {
        method: "PUT",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        body: JSON.stringify(
          candidate
            ? { action: edit.action, expected: edit.character.state }
            : edit,
        ),
      });
    },
    onSettled: () => client.invalidateQueries({ queryKey: key }),
  });
  const busy = change.isPending || !csrf || !!session.data?.user?.locked;
  return (
    <section className="panel" id="new-characters" aria-labelledby="new-characters-heading">
      <h2 id="new-characters-heading">New characters</h2>
      {list.data && (
        <>
          <fieldset disabled={busy}>
            <legend>When a new character reports</legend>
            {[false, true].map((ask) => (
              <label key={String(ask)}>
                <input
                  type="radio"
                  name="character-admission"
                  checked={list.data.ask_first === ask}
                  onChange={() => change.mutate({ ask_first: ask })}
                />{" "}
                {ask ? "Ask me first" : "Join at once"}
              </label>
            ))}
          </fieldset>
          <p>
            Join at once admits waiting characters on their next report. Sroster
            discards reports from ignored characters until you reconsider them.
          </p>
          {list.data.characters.length === 0 ? (
            <p>No characters awaiting review or ignored.</p>
          ) : (
            <ul>
              {list.data.characters.map((c) => (
                <li key={c.id}>
                  <strong>
                    {c.server} · {c.name}
                  </strong>{" "}
                  · {c.installation}
                  {!c.installation_active && " (revoked)"} ·{" "}
                  {stateLabels[c.state]}
                  <div className="actions">
                    {c.state === "pending" && c.installation_active && (
                      <Button
                        disabled={busy}
                        onClick={() =>
                          change.mutate({ character: c, action: "approve" })
                        }
                      >
                        Approve
                      </Button>
                    )}
                    {c.state !== "ignored" ? (
                      <Button
                        variant="outline"
                        disabled={busy}
                        onClick={() =>
                          change.mutate({ character: c, action: "ignore" })
                        }
                      >
                        Ignore
                      </Button>
                    ) : (
                      <Button
                        variant="outline"
                        disabled={busy}
                        onClick={() =>
                          change.mutate({ character: c, action: "reconsider" })
                        }
                      >
                        Reconsider
                      </Button>
                    )}
                  </div>
                </li>
              ))}
            </ul>
          )}
        </>
      )}
      {list.isPending && <p role="status">Loading admission policy…</p>}
      {list.error && <p role="alert"><RequestErrorText error={list.error} /></p>}
      {change.error && <p role="alert"><RequestErrorText error={change.error} /></p>}
    </section>
  );
}
