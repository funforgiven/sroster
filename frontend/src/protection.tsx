import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";

type Field = {
  section: string;
  key: string;
  label: string;
  unit: "toggle" | "percent" | "ms" | "count" | "minutes" | "integer_percent";
};
type Profile = {
  profile: string | null;
  at: number | null;
  values: Record<string, number | boolean> | null;
  fields: Field[];
};
function value(field: Field, data: Profile) {
  const setting = data.values?.[field.key];
  if (setting === undefined) return "Unavailable";
  if (typeof setting === "boolean") return setting ? "On" : "Off";
  const suffix = {
    toggle: "",
    percent: "%",
    integer_percent: "%",
    count: "",
    minutes: " min",
    ms: " ms",
  };
  return setting.toLocaleString() + suffix[field.unit];
}
export function SavedProtection({ id, expanded = false }: { id: string; expanded?: boolean }) {
  const [open, setOpen] = useState(expanded);
  const [section, setSection] = useState("Potions");
  const query = useQuery({
    meta: { characterAccess: true },
    queryKey: ["protection", id],
    queryFn: () =>
      api<Profile>(`/api/characters/${encodeURIComponent(id)}/protection`),
    enabled: open,
    refetchInterval: open ? 15000 : false,
  });
  const data = query.data;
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
                <dl>
                  {data.fields
                    .filter((f) => f.section === section)
                    .map((f) => (
                      <div key={f.key}>
                        <dt>{f.label}</dt>
                        <dd>{value(f, data)}</dd>
                      </div>
                    ))}
                </dl>
              </>
            )}
          </>
        ))}
    </details>
  );
}
