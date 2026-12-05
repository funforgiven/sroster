import { useState, type FormEvent } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { deliveryCopy, deliveryStateLabel, discordCopy } from "./lib/alert-delivery-copy";
import { ApiError, api, post, readableQueryData } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

type Receipt = { id: number; kind: string; state: string; created: number };
type Settings = {
  available: boolean;
  revision: number;
  configured: boolean;
  enabled: boolean;
  last_delivery: Receipt | null;
  last_test: Receipt | null;
};
type Edit = { revision: number; enabled: boolean; webhook?: string };

const path = "/api/alerts/discord";
const key = ["discord-alerts"];

export function DiscordAlerts() {
  const t = useCopy(discordCopy);
  const delivery = useCopy(deliveryCopy);
  const locale = useLocale();
  const cache = useQueryClient();
  const session = useSession();
  const csrf = session.data?.csrf_token ?? "";
  const [editing, setEditing] = useState(false);
  const [savingWebhook, setSavingWebhook] = useState(false);
  const [webhookError, setWebhookError] = useState<ApiError | "requestFailed" | null>(null);
  const query = useQuery({
    queryKey: key,
    queryFn: () => api<Settings>(path),
    refetchInterval: (query) => {
      const current = query.state.data;
      if (!current?.enabled) return false;
      return [current.last_delivery, current.last_test].some(
        (receipt) => receipt?.state === "queued" || receipt?.state === "sending",
      ) ? 1500 : 8000;
    },
  });
  const update = (settings: Settings) => cache.setQueryData(key, settings);
  const write = (edit: Edit) => api<Settings>(path, {
    method: "PUT",
    headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
    body: JSON.stringify(edit),
  });
  const save = useMutation({
    mutationFn: (edit: Omit<Edit, "webhook">) => write(edit),
    onSuccess: (settings) => {
      update(settings);
      setEditing(false);
    },
  });
  const remove = useMutation({
    mutationFn: (revision: number) => api<Settings>(`${path}?revision=${revision}`, {
      method: "DELETE",
      headers: { "X-CSRF-Token": csrf },
    }),
    onSuccess: (settings) => {
      update(settings);
      setEditing(false);
    },
  });
  const send = useMutation({
    mutationFn: () => post<Settings>(`${path}/test`, csrf),
    onSuccess: update,
  });
  const prefs = readableQueryData(query);
  const busy = !csrf || !!session.data?.user?.locked
    || savingWebhook || save.isPending || remove.isPending || send.isPending;
  const problem = webhookError ?? save.error ?? remove.error ?? send.error;

  async function saveWebhook(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!prefs || busy) return;
    const form = event.currentTarget;
    const webhook = String(new FormData(form).get("webhook") ?? "").trim();
    if (!webhook) return;
    form.reset();
    setWebhookError(null);
    setSavingWebhook(true);
    try {
      update(await write({ revision: prefs.revision, enabled: prefs.enabled, webhook }));
      setEditing(false);
    } catch (error) {
      setWebhookError(error instanceof ApiError ? error : "requestFailed");
    } finally {
      setSavingWebhook(false);
    }
  }

  return (
    <section className="panel alert-settings">
      <h3>Discord</h3>
      {query.isPending && <p role="status">{t("loading")}</p>}
      {!prefs && query.error && (query.error instanceof ApiError ? <p role="alert"><RequestErrorText error={query.error} /></p>
        : <p role="alert">{t("requestFailed")}</p>)}
      {problem && (
        <p role="alert">
          {problem instanceof ApiError ? <span><RequestErrorText error={problem} /></span> : t("requestFailed")}{" "}
          <Button variant="outline" size="sm" onClick={() => {
            setWebhookError(null);
            save.reset();
            remove.reset();
            send.reset();
            void query.refetch();
          }}>{t("reload")}</Button>
        </p>
      )}
      {prefs && (
        <>
          {!prefs.available && <p>{t("unavailable")}</p>}
          <p>{t("help")}</p>
          <div className="actions">
            <Button
              variant="outline"
              size="sm"
              disabled={busy || !prefs.available || editing}
              onClick={() => { save.reset(); setWebhookError(null); setEditing(true); }}
            >
              {t(prefs.configured ? "replace" : "add")}
            </Button>
            {prefs.configured && (
              <Button variant="outline" size="sm" disabled={busy || editing} onClick={() => remove.mutate(prefs.revision)}>
                {t("remove")}
              </Button>
            )}
          </div>
          {editing && (
            <form className="stack" onSubmit={saveWebhook}>
              <label>
                {t("url")}
                <input name="webhook" type="password" maxLength={512} autoComplete="off"
                  spellCheck={false} disabled={busy} required />
              </label>
              <div className="actions">
                <Button type="submit" size="sm" disabled={busy}>{t("save")}</Button>
                <Button type="button" variant="outline" size="sm" disabled={busy} onClick={() => setEditing(false)}>
                  {t("cancel")}
                </Button>
              </div>
            </form>
          )}
          <div className="actions">
            <label>
              <input type="checkbox" checked={prefs.enabled}
                disabled={busy || editing || !prefs.configured || (!prefs.available && !prefs.enabled)}
                onChange={(event) => save.mutate({ revision: prefs.revision, enabled: event.target.checked })} />
              {t("enable")}
            </label>
            <Button variant="outline" size="sm" disabled={busy || editing || !prefs.available || !prefs.enabled}
              onClick={() => send.mutate()}>{t("sendTest")}</Button>
          </div>
          {prefs.last_test && <p role="status">{delivery("test")} · {deliveryStateLabel(prefs.last_test.state, "discord", locale)}</p>}
          {prefs.last_delivery && prefs.last_delivery.kind !== "test" && (
            <p>{delivery("latest")} · {deliveryStateLabel(prefs.last_delivery.state, "discord", locale)}</p>
          )}
        </>
      )}
    </section>
  );
}
