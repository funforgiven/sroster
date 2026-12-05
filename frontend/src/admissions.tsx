import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, readableQueryData } from "./lib/api";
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
const key = ["admissions"];
const path = "/api/admissions";

export default function Admissions({ csrf }: { csrf: string }) {
  const t = useCopy(admissionCopy);
  const client = useQueryClient();
  const session = useSession();
  const live = useLiveView({ topic: "admissions" }, key, true);
  const list = useQuery({
    queryKey: key,
    queryFn: () => api<{ ask_first: boolean; characters: Candidate[] }>(path),
    refetchInterval: live ? false : 5000,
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
  const data = readableQueryData(list);
  const busy = list.isError || change.isPending || !csrf || !!session.data?.user?.locked;
  return (
    <section className="panel" aria-labelledby="new-characters-heading">
      <h2 id="new-characters-heading">{t("title")}</h2>
      {data && (
        <>
          <fieldset disabled={busy}>
            <legend>{t("policy")}</legend>
            {[false, true].map((ask) => (
              <label key={String(ask)}>
                <input
                  type="radio"
                  name="character-admission"
                  checked={data.ask_first === ask}
                  onChange={() => change.mutate({ ask_first: ask })}
                />{" "}
                {t(ask ? "ask" : "direct")}
              </label>
            ))}
          </fieldset>
          <p>{t("help")}</p>
          {data.characters.length === 0 ? (
            <p>{t("empty")}</p>
          ) : (
            <ul className="divided-list">
              {data.characters.map((c) => (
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
                          change.mutate({ character: c, action: "approve" })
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
                          change.mutate({ character: c, action: "ignore" })
                        }
                      >
                        {t("ignore")}
                      </Button>
                    ) : (
                      <Button
                        variant="outline"
                        disabled={busy}
                        onClick={() =>
                          change.mutate({ character: c, action: "reconsider" })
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
      {!data && list.error && <p role="alert"><RequestErrorText error={list.error} /></p>}
      {change.error && <p role="alert"><RequestErrorText error={change.error} /></p>}
    </section>
  );
}
