import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";
import { useSession } from "./lib/session";

const key = ["quiet-hours"];
const path = "/api/alerts/quiet-hours";

type Settings = {
  revision: number;
  enabled: boolean;
  timezone: string;
  starts: number;
  ends: number;
  exceptions: string[];
};
type Options = {
  settings: Settings;
  available_exceptions: string[];
  quiet_now: boolean;
};
type Draft = Omit<Settings, "starts" | "ends"> & { starts: string; ends: string };

function clock(minutes: number) {
  const part = (n: number) => String(n).padStart(2, "0");
  return `${part(Math.floor(minutes / 60))}:${part(minutes % 60)}`;
}

function minutes(clock: string) {
  const [hour, minute] = clock.split(":").map(Number);
  return hour * 60 + minute;
}

export function QuietHours({ labels }: { labels: Record<string, string> }) {
  const session = useSession();
  const csrf = session.data?.csrf_token ?? "";
  const client = useQueryClient();
  const [draft, setDraft] = useState<Draft | null>(null);
  const query = useQuery({
    queryKey: key,
    queryFn: () => api<Options>(path),
    refetchInterval: 30000,
  });
  const save = useMutation({
    mutationFn: async (edit: Draft) =>
      api<Options>(path, {
        method: "PUT",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        body: JSON.stringify({
          ...edit,
          starts: minutes(edit.starts),
          ends: minutes(edit.ends),
        }),
      }),
    onSuccess: (data) => {
      client.setQueryData(key, data);
      setDraft(null);
    },
  });
  const settings = query.data?.settings;
  const current =
    draft ??
    (settings && {
      ...settings,
      starts: clock(settings.starts),
      ends: clock(settings.ends),
      timezone:
        settings.revision === 0
          ? Intl.DateTimeFormat().resolvedOptions().timeZone
          : settings.timezone,
    });
  const disabled = !csrf || !!session.data?.user?.locked || save.isPending;
  function edit(changes: Partial<Draft>) {
    if (!current) return;
    save.reset();
    setDraft({ ...current, ...changes });
  }
  return (
    <section className="panel alert-settings">
      <h2>Quiet hours</h2>
      <p>Mute external alerts during a daily window in your time zone.</p>
      {query.data?.quiet_now && <p role="status">Your quiet period is active.</p>}
      {query.isPending && <p role="status">Loading quiet hours…</p>}
      {query.error && <p role="alert">{query.error.message}</p>}
      {current && (
        <form
          className="stack"
          onSubmit={(event) => {
            event.preventDefault();
            if (draft && !disabled && draft.starts && draft.ends) save.mutate(draft);
          }}
        >
          <label>
            <input
              type="checkbox"
              checked={current.enabled}
              disabled={disabled}
              onChange={(event) => edit({ enabled: event.target.checked })}
            />
            Enable quiet hours
          </label>
          <fieldset disabled={disabled || !current.enabled}>
            <legend>Daily quiet window</legend>
            <label>
              Start
              <input type="time" value={current.starts} required
                onChange={(event) => edit({ starts: event.target.value })} />
            </label>
            <label>
              End
              <input type="time" value={current.ends} required
                onChange={(event) => edit({ ends: event.target.value })} />
            </label>
            <label>
              Time zone
              <input value={current.timezone} placeholder="Europe/Istanbul" required
                onChange={(event) => edit({ timezone: event.target.value })} />
            </label>
          </fieldset>
          <fieldset disabled={disabled || !current.enabled}>
            <legend>Allow during quiet hours</legend>
            {query.data?.available_exceptions.map((kind) => (
              <label key={kind}>
                <input
                  type="checkbox"
                  checked={current.exceptions.includes(kind)}
                  onChange={(event) => edit({
                    exceptions: event.target.checked
                      ? [...current.exceptions, kind]
                      : current.exceptions.filter((exception) => exception !== kind),
                  })}
                />
                {labels[kind] ?? kind}
              </label>
            ))}
          </fieldset>
          <div className="actions">
            <Button type="submit" disabled={disabled || !draft}>Save quiet hours</Button>
            {draft && (
              <Button type="button" variant="outline" disabled={disabled} onClick={() => {
                setDraft(null);
                save.reset();
                void query.refetch();
              }}>Discard changes</Button>
            )}
          </div>
        </form>
      )}
      {save.error && <p role="alert">{save.error.message}</p>}
      {save.isSuccess && <p role="status">Quiet hours saved.</p>}
    </section>
  );
}
