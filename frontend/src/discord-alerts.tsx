import { useState, type FormEvent } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { useSession } from "./lib/session";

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
const states: Record<string, string> = {
  queued: "Queued",
  sending: "Sending",
  sent: "Sent",
  muted: "Muted during quiet hours",
  cancelled: "Cancelled",
  expired: "Expired",
  failed: "Delivery failed",
  unconfirmed: "Delivery unconfirmed",
};

export function DiscordAlerts() {
  const cache = useQueryClient();
  const session = useSession();
  const csrf = session.data?.csrf_token ?? "";
  const [editing, setEditing] = useState(false);
  const [savingWebhook, setSavingWebhook] = useState(false);
  const [webhookError, setWebhookError] = useState("");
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
  const prefs = query.data;
  const busy = !csrf || !!session.data?.user?.locked
    || savingWebhook || save.isPending || remove.isPending || send.isPending;
  const problem = webhookError || (save.error ?? remove.error ?? send.error)?.message;

  async function saveWebhook(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!prefs || busy) return;
    const form = event.currentTarget;
    const webhook = String(new FormData(form).get("webhook") ?? "").trim();
    if (!webhook) return;
    form.reset();
    setWebhookError("");
    setSavingWebhook(true);
    try {
      update(await write({ revision: prefs.revision, enabled: prefs.enabled, webhook }));
      setEditing(false);
    } catch (error) {
      setWebhookError((error as Error).message);
    } finally {
      setSavingWebhook(false);
    }
  }

  return (
    <section className="panel alert-settings">
      <h2>Discord</h2>
      {query.isPending && <p role="status">Loading Discord delivery…</p>}
      {query.error && <p role="alert">{query.error.message}</p>}
      {problem && (
        <p role="alert">
          {problem}{" "}
          <Button variant="outline" onClick={() => {
            setWebhookError("");
            save.reset();
            remove.reset();
            send.reset();
            void query.refetch();
          }}>Reload Discord settings</Button>
        </p>
      )}
      {prefs && (
        <>
          {!prefs.available && <p>Discord delivery is unavailable on this deployment.</p>}
          <p>
            Choose a Discord channel where these alerts can be posted.
            Gameplay alerts include the character name, server and a link to Sroster.
          </p>
          <div className="actions">
            <Button
              variant="outline"
              disabled={busy || !prefs.available || editing}
              onClick={() => { save.reset(); setWebhookError(""); setEditing(true); }}
            >
              {prefs.configured ? "Replace webhook" : "Add webhook"}
            </Button>
            {prefs.configured && (
              <Button variant="outline" disabled={busy || editing} onClick={() => remove.mutate(prefs.revision)}>
                Remove webhook
              </Button>
            )}
          </div>
          {editing && (
            <form className="stack" onSubmit={saveWebhook}>
              <label>
                Discord webhook URL
                <input name="webhook" type="password" maxLength={512} autoComplete="off"
                  spellCheck={false} disabled={busy} required />
              </label>
              <div className="actions">
                <Button type="submit" disabled={busy}>Save webhook</Button>
                <Button type="button" variant="outline" disabled={busy} onClick={() => setEditing(false)}>
                  Cancel
                </Button>
              </div>
            </form>
          )}
          <div className="actions">
            <label>
              <input type="checkbox" checked={prefs.enabled}
                disabled={busy || editing || !prefs.configured || (!prefs.available && !prefs.enabled)}
                onChange={(event) => save.mutate({ revision: prefs.revision, enabled: event.target.checked })} />
              Receive Discord alerts
            </label>
            <Button variant="outline" disabled={busy || editing || !prefs.available || !prefs.enabled}
              onClick={() => send.mutate()}>Send Discord test alert</Button>
          </div>
          {prefs.last_test && <p role="status">Test alert · {states[prefs.last_test.state]}</p>}
          {prefs.last_delivery && prefs.last_delivery.kind !== "test" && (
            <p>Latest delivery · {states[prefs.last_delivery.state]}</p>
          )}
        </>
      )}
    </section>
  );
}
