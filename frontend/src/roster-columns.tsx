import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { display } from "./measurements";

const path = "/api/roster/columns";
const key = ["roster-columns"];
const names: Record<string, string> = {
  character: "Character",
  server: "Server",
  status: "Status",
  level: "Level",
  hp: "HP",
  xp_rate: "XP/min",
  camp: "Camp",
  last_report: "Last report",
  zone: "Zone",
  vitals: "HP, MP and EXP",
  xp_per_hour: "EXP per hour",
  xp_percent: "EXP %",
  level_eta_seconds: "Level up in",
  gold: "Gold",
  gold_per_hour: "Gold / h",
  sp_per_hour: "SP per hour",
  kill_count: "Kills",
  kills_per_hour: "Kills / h",
  botting_seconds: "Botting for",
  job: "Job",
  job_goods: "Job goods",
  inventory: "Inventory",
};
export const initialColumns = [
  "character",
  "server",
  "status",
  "level",
  "hp",
  "xp_rate",
  "camp",
  "last_report",
];
export function columnTitle(key: string) {
  return names[key] ?? key;
}
type Preferences = {
  revision: number;
  visible: string[];
  required: string[];
  available: string[];
  defaults: string[];
};

export function useRosterColumns(csrf: string) {
  const client = useQueryClient();
  const query = useQuery({
    queryKey: key,
    queryFn: () => api<Preferences>(path),
  });
  const save = useMutation({
    mutationFn: ({
      visible,
      revision,
    }: {
      visible: string[];
      revision: number;
    }) =>
      api<Preferences>(path, {
        method: "PUT",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        body: JSON.stringify({ visible, revision }),
      }),
    onSuccess: (updated) => client.setQueryData(key, updated),
  });
  return { query, save };
}

export function ColumnPicker({
  controls,
}: {
  controls: ReturnType<typeof useRosterColumns>;
}) {
  const { query, save } = controls;
  const settings = query.data;
  if (!settings)
    return query.error ? <p role="alert">{query.error.message}</p> : null;
  return (
    <details className="roster-columns">
      <summary>Columns</summary>
      <fieldset disabled={save.isPending}>
        <legend>Visible columns</legend>
        {settings.available.map((key) => {
          const checked = settings.visible.includes(key);
          return (
            <label key={key}>
              <input
                type="checkbox"
                checked={checked}
                disabled={settings.required.includes(key)}
                onChange={() =>
                  save.mutate({
                    revision: settings.revision,
                    visible: checked
                      ? settings.visible.filter((c) => c !== key)
                      : [...settings.visible, key],
                  })
                }
              />
              {columnTitle(key)}
            </label>
          );
        })}
      </fieldset>
      <Button
        variant="outline"
        disabled={save.isPending}
        onClick={() =>
          save.mutate({
            revision: settings.revision,
            visible: settings.defaults,
          })
        }
      >
        Restore default columns
      </Button>
      {save.error && (
        <p role="alert">
          {save.error.message}{" "}
          <Button
            variant="outline"
            onClick={() => {
              save.reset();
              void query.refetch();
            }}
          >
            Reload columns
          </Button>
        </p>
      )}
    </details>
  );
}

function elapsed(seconds: number) {
  const n = Math.max(0, Math.round(seconds));
  if (n < 60) return `${n}s`;
  if (n < 3600) return `${Math.floor(n / 60)}m ${n % 60}s`;
  return `${Math.floor(n / 3600)}h ${Math.floor((n % 3600) / 60)}m`;
}
export function columnCell(key: string, m: Character, now: number) {
  const n = m[key];
  switch (key) {
    case "character":
      return (
        <Link to="/characters/$id" params={{ id: String(m.id) }}>
          {m.name}
        </Link>
      );
    case "status":
      return (
        <span className={m.online ? "online" : "stale"}>
          {m.online ? "Online" : "Stale"}
          {m.online && m.tracing === true && " · Tracing"}
        </span>
      );
    case "hp":
      return `${display(m.hp)} / ${display(m.hp_max)}`;
    case "vitals":
      return (
        <>
          {display(m.hp)} / {display(m.hp_max)} HP
          <br />
          {display(m.mp)} / {display(m.mp_max)} MP
          <br />
          {display(m.xp)} / {display(m.max_xp)} EXP
        </>
      );
    case "last_report":
      return Math.max(0, now - m.received_at) + "s ago";
    case "xp_percent":
      return typeof n === "number"
        ? n.toLocaleString(undefined, { maximumFractionDigits: 2 }) + "%"
        : "—";
    case "level_eta_seconds":
    case "botting_seconds":
      return typeof n === "number" ? elapsed(n) : "—";
    case "inventory":
      return typeof m.free_slots === "number"
        ? m.free_slots + " free slots"
        : "—";
    case "job":
      return typeof m.job_type === "string"
        ? m.job_type +
            (m.job_type.toLowerCase() !== "none" &&
            typeof m.job_level === "number"
              ? ` · Lv ${m.job_level}`
              : "")
        : "—";
    case "job_goods": {
      const { pouch_units, transport_units } = m.job_goods ?? {};
      const counts: string[] = [];
      if (pouch_units !== undefined) {
        counts.push(`${pouch_units.toLocaleString()} pouch`);
      }
      if (transport_units !== undefined) {
        counts.push(`${transport_units.toLocaleString()} transport`);
      }
      return counts.join(" · ") || "—";
    }
    default:
      return display(typeof n === "number" ? Math.round(n) : n);
  }
}
