import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { ApiError, api, post, type Character } from "./lib/api";
import { profileLabel } from "./native-selection";

type Setting = number | boolean;

type Field = {
  section: string;
  key: string;
  label: string;
  unit: "toggle" | "percent" | "ms" | "count" | "minutes" | "integer_percent";
  max?: number;
};
type Profile = {
  profile: string | null;
  at: number | null;
  values: Record<string, Setting> | null;
  revision: string | null;
  fields: Field[];
};
type Update = {
  action: "set_protection";
  request_id: string;
  parameters: { profile: string; expected_revision: string; changes: Record<string, Setting> };
};

const unitLabel: Record<Field["unit"], string> = {
  toggle: "", percent: "%", integer_percent: "%", count: "", minutes: "min", ms: "ms",
};
function displayValue(field: Field, setting: Setting | undefined) {
  if (setting === undefined) return "Unavailable";
  if (typeof setting === "boolean") return setting ? "On" : "Off";
  return [setting.toLocaleString(), unitLabel[field.unit]].filter(Boolean).join(" ");
}

function maximum(field: Field) {
  return field.max ?? (field.unit === "ms" ? 600000 : 100);
}

function parseValue(field: Field, raw: string | boolean): Setting | undefined {
  if (field.unit === "toggle") return typeof raw === "boolean" ? raw : undefined;
  if (typeof raw !== "string" || !raw.trim()) return undefined;
  const value = Number(raw);
  if (Number.isFinite(value) && value >= 0 && value <= maximum(field)
    && (field.unit === "percent" || Number.isInteger(value))) return value;
}

function ProtectionEditor({ data, section, character, profile, pending, onSave }: {
  data: Profile; section: string; character: Character; profile: string; pending: boolean;
  onSave: (changes: Record<string, Setting>) => void;
}) {
  const [draft, setDraft] = useState<Record<string, string | boolean>>({});
  const [review, setReview] = useState(false);
  const edits = data.fields.flatMap((field) => {
    const raw = draft[field.key];
    const previous = data.values?.[field.key];
    if (raw === undefined || previous === undefined) return [];
    const next = parseValue(field, raw);
    return next === previous ? [] : [{ field, previous, next }];
  });
  const invalid = edits.some(({ next }) => next === undefined);
  const ready = !pending && edits.length > 0 && !invalid;
  function change(key: string, raw: string | boolean) {
    setDraft((previous) => ({ ...previous, [key]: raw }));
    setReview(false);
  }
  function save() {
    if (!ready) return;
    const changes: Record<string, Setting> = {};
    for (const { field, next } of edits) {
      if (next === undefined) return;
      changes[field.key] = next;
    }
    setReview(false);
    onSave(changes);
  }
  return <>
    <dl>
      {data.fields.filter((field) => field.section === section).map((field) => {
        const previous = data.values?.[field.key];
        const raw = draft[field.key];
        const unit = unitLabel[field.unit];
        return <div key={field.key}>
          <dt>{field.label}</dt>
          <dd>{previous === undefined ? "Unavailable" : typeof previous === "boolean" ? (
            <label className="protection-value">
              <input type="checkbox" aria-label={field.label} checked={(raw ?? previous) === true}
                disabled={pending} onChange={(event) => change(field.key, event.target.checked)} />
              {(raw ?? previous) === true ? "On" : "Off"}
            </label>
          ) : (
            <label className="protection-value">
              <input type="number" aria-label={unit ? `${field.label} (${unit})` : field.label}
                min={0} max={maximum(field)} step={field.unit === "percent" ? "any" : "1"}
                aria-invalid={raw !== undefined && parseValue(field, raw) === undefined}
                value={typeof raw === "string" ? raw : previous} disabled={pending}
                onChange={(event) => change(field.key, event.target.value)} />
              {unit}
            </label>
          )}</dd>
        </div>;
      })}
    </dl>
    {invalid && <p role="alert">Enter a value in range for each edited setting.</p>}
    {review && <section className="stack" aria-label="Review protection changes">
      <h3>Review protection changes</h3>
      <p>Save to {character.name} on {character.server} and reload {profileLabel(profile)} in phBot.</p>
      <ul>{edits.map(({ field, previous, next }) => <li key={field.key}>
        {field.section} · {field.label}: {displayValue(field, previous)} → {displayValue(field, next)}
      </li>)}</ul>
    </section>}
    <div className="actions">
      {review ? <>
        <Button disabled={!ready} onClick={save}>Confirm save</Button>
        <Button variant="outline" onClick={() => setReview(false)}>Cancel review</Button>
      </> : <Button disabled={!ready} onClick={() => setReview(true)}>Review changes</Button>}
      <Button variant="outline" disabled={pending || !Object.keys(draft).length} onClick={() => {
        setDraft({});
        setReview(false);
      }}>Discard changes</Button>
    </div>
  </>;
}

export function SavedProtection({ id, character, csrf, canWrite, expanded = false }: {
  id: string; character: Character; csrf: string; canWrite: boolean; expanded?: boolean;
}) {
  const [open, setOpen] = useState(expanded);
  const [section, setSection] = useState("Potions");
  const [last, setLast] = useState<string | null>(null);
  const [attempt, setAttempt] = useState<Update | null>(null);
  const client = useQueryClient();
  const target = `/api/characters/${encodeURIComponent(id)}`;
  const reportedRevision = typeof character.protection_edit_revision === "string" ? character.protection_edit_revision : null;
  const query = useQuery({
    meta: { characterAccess: true },
    queryKey: ["protection", id, reportedRevision],
    queryFn: () => api<Profile>(`${target}/protection`),
    enabled: open,
    refetchInterval: open ? 15000 : false,
  });
  const receipts = useQuery({
    queryKey: ["commands", id], meta: { characterAccess: true }, enabled: canWrite && last !== null,
    queryFn: () => api<{ commands: { id: string; status: string }[] }>(`${target}/commands`),
    refetchInterval: (receiptQuery) => {
      const state = receiptQuery.state.data?.commands.find((command) => command.id === last)?.status;
      return state === undefined || state === "queued" || state === "dispatched" ? 1500 : false;
    },
  });
  const write = useMutation({
    mutationFn: (request: Update) => post<{ id: string }>(`${target}/commands`, csrf, request),
    onSuccess: ({ id: command }) => {
      setLast(command);
      setAttempt(null);
      void client.invalidateQueries({ queryKey: ["commands", id] });
    },
    onError: (error) => {
      if (error instanceof ApiError && error.status < 500) setAttempt(null);
    },
  });
  const data = query.data;
  const profile = data?.profile;
  const revision = data?.revision;
  const editable = canWrite && character.online && profile != null && profile === character.profile
    && revision != null && revision === reportedRevision;
  const status = receipts.data?.commands.find((command) => command.id === last)?.status;
  const pending = write.isPending || (last !== null && (status === undefined || status === "queued" || status === "dispatched"));
  return (
    <details
      className="panel profile-settings"
      open={open}
      onToggle={(e) => setOpen(e.currentTarget.open)}
    >
      <summary>Saved protection settings</summary>
      {open &&
        (query.error ? (
          <p role="alert">{query.error.message}</p>
        ) : !data ? (
          <p role="status">Loading profile…</p>
        ) : (
          <>
            <p>
              {data.profile === null
                ? "Active profile unavailable"
                : data.profile || "Default profile"}
              {data.at !== null &&
                ` · Sampled ${new Date(data.at * 1000).toLocaleString()}`}
            </p>
            {data.values === null ? (
              <p>Saved settings unavailable for this profile.</p>
            ) : (
              <>
                <div className="actions" aria-label="Protection sections">
                  {[...new Set(data.fields.map((f) => f.section))].map(
                    (name) => (
                      <Button
                        key={name}
                        variant={section === name ? "default" : "outline"}
                        aria-pressed={section === name}
                        onClick={() => setSection(name)}
                      >
                        {name}
                      </Button>
                    ),
                  )}
                </div>
                {editable ? <ProtectionEditor key={revision} data={data} section={section} character={character}
                  profile={profile} pending={pending || attempt !== null} onSave={(changes) => {
                    const request: Update = { action: "set_protection", request_id: crypto.randomUUID(),
                      parameters: { profile, expected_revision: revision, changes } };
                    setAttempt(request);
                    write.mutate(request);
                  }} /> : <dl>{data.fields.filter((field) => field.section === section).map((field) => (
                    <div key={field.key}>
                      <dt>{field.label}</dt><dd>{displayValue(field, data.values?.[field.key])}</dd>
                    </div>
                  ))}</dl>}
                {canWrite && !editable && <p>Editing requires a fresh saved profile from a publisher with Protection editing enabled.</p>}
              </>
            )}
            {canWrite && status && <p role="status">Protection save · {status}</p>}
            {canWrite && receipts.error && <p role="alert">Unable to load the save receipt.</p>}
            {canWrite && write.error && <div className="actions">
              <p role="alert">{write.error.message}</p>
              {attempt && <Button variant="outline" disabled={pending} onClick={() => write.mutate(attempt)}>Retry same request</Button>}
            </div>}
          </>
        ))}
    </details>
  );
}
