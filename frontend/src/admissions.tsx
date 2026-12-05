import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { admissionListKey, invalidateAdmissions } from "./lib/admission-queries";
import { readableQueryData, api } from "./lib/api";
import { admissionCopy } from "./lib/installation-copy";
import { useLiveView } from "./lib/live-views";
import { useCopy } from "./lib/locale";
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
const path = "/api/admissions";

export default function Admissions({ csrf }: { csrf: string }) {
  const t = useCopy(admissionCopy);
  const client = useQueryClient();
  const session = useSession();
  const scope = session.data?.cache_scope ?? null;
  const key = admissionListKey(scope);
  const live = useLiveView({ topic: "admissions" }, key, scope !== null);
  const list = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<{ ask_first: boolean; characters: Candidate[] }>(path, { signal }),
    enabled: (query) => scope !== null && (!live || query.state.data === undefined),
    refetchInterval: scope !== null && !live ? 5000 : false,
    refetchOnWindowFocus: !live,
  });
  const change = useMutation({
    mutationFn: ({ edit, csrf }: { edit: Edit; csrf: string; scope: string }) => {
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
    onSettled: (_data, _error, request) => invalidateAdmissions(client, request.scope),
  });
  const currentChange = change.variables?.scope === scope;
  const busy = list.isError || scope === null || !csrf || !!session.data?.user?.locked || (currentChange && change.isPending);
  const review = readableQueryData(list);
  function apply(edit: Edit) {
    if (scope !== null && !busy) change.mutate({ edit, csrf, scope });
  }
  return (
    <section className="panel" aria-labelledby="new-characters-heading">
      <h2 id="new-characters-heading">{t("title")}</h2>
      {review && (
        <>
          <fieldset disabled={busy}>
            <legend>{t("policy")}</legend>
            {[false, true].map((ask) => (
              <label key={String(ask)}>
                <input
                  type="radio"
                  name="character-admission"
                  checked={review.ask_first === ask}
                  onChange={() => apply({ ask_first: ask })}
                />{" "}
                {t(ask ? "ask" : "direct")}
              </label>
            ))}
          </fieldset>
          <p>{t("help")}</p>
          {review.characters.length === 0 ? (
            <p>{t("empty")}</p>
          ) : (
            <ul className="divided-list">
              {review.characters.map((c) => (
                <li key={c.id} className="list-row list-row-center">
                  <div>
                    <div className="actions">
                      <strong>
                        {c.server} · {c.name}
                      </strong>
                      <span
                        className="badge"
                        data-tone={c.state === "approved" ? "ok" : c.state === "pending" ? "warn" : undefined}
                      >
                        {t(c.state)}
                      </span>
                    </div>
                    <small>{c.installation_active ? c.installation : t("revoked", { name: c.installation })}</small>
                  </div>
                  <div className="actions">
                    {c.state === "pending" && c.installation_active && (
                      <Button
                        disabled={busy}
                        onClick={() =>
                          apply({ character: c, action: "approve" })
                        }
                      >
                        {t("approve")}
                      </Button>
                    )}
                    {c.state !== "ignored" ? (
                      <Button
                        variant="outline"
                        disabled={busy}
                        onClick={() =>
                          apply({ character: c, action: "ignore" })
                        }
                      >
                        {t("ignore")}
                      </Button>
                    ) : (
                      <Button
                        variant="outline"
                        disabled={busy}
                        onClick={() =>
                          apply({ character: c, action: "reconsider" })
                        }
                      >
                        {t("reconsider")}
                      </Button>
                    )}
                  </div>
                </li>
              ))}
            </ul>
          )}
        </>
      )}
      {list.isPending && <p role="status">{t("loading")}</p>}
      {!review && list.error && <p role="alert"><RequestErrorText error={list.error} /></p>}
      {currentChange && change.error && <p role="alert"><RequestErrorText error={change.error} /></p>}
    </section>
  );
}
