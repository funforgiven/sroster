import { useEffect, useState } from "react";
import { Popover } from "@base-ui/react/popover";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Columns3 } from "lucide-react";
import { Button, buttonVariants } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { defaultColumnWidth, withColumnWidth, type ColumnWidthLimits } from "./lib/roster-column-widths";
import { useSession } from "./lib/session";
import { display } from "./measurements";
import { PremiumTimer, VipTimer } from "./premium-timer";
import { formatPing } from "./lib/statistics-format";
import { RequestErrorText } from "./request-error-text";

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
  session_deaths: "Deaths",
  botting_seconds: "Botting for",
  job: "Job",
  job_goods: "Job goods",
  premium: "Premium",
  vip: "VIP",
  ping: "Ping",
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
  widths?: Record<string, number>;
  width_limits?: ColumnWidthLimits;
};

export function useRosterColumns(csrf: string) {
  const client = useQueryClient();
  const locked = useSession().data?.user?.locked;
  const editable = !!csrf && !locked;
  const [preview, setPreview] = useState<{ column: string; width: number; revision: number } | null>(null);
  useEffect(() => {
    if (!editable) setPreview(null);
  }, [editable]);
  const query = useQuery({
    queryKey: key,
    queryFn: () => api<Preferences>(path),
  });
  const save = useMutation({
    mutationFn: (settings: { visible: string[]; revision: number; widths?: Record<string, number> }) =>
      api<Preferences>(path, {
        method: "PUT",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        body: JSON.stringify(settings),
      }),
    onSuccess: (updated) => client.setQueryData(key, updated),
    onSettled: () => setPreview(null),
  });
  const settings = query.data;
  const savedWidths = settings?.widths ?? {};
  const visiblePreview = editable && preview?.revision === settings?.revision ? preview : null;
  const widths = visiblePreview ? { ...savedWidths, [visiblePreview.column]: visiblePreview.width } : savedWidths;
  function previewWidth(column: string, width: number | null, revision: number) {
    if (width === null) setPreview((previous) => previous?.column === column ? null : previous);
    else if (editable && !save.isPending && settings?.revision === revision) setPreview({ column, width, revision });
  }
  function commitWidth(column: string, width: number | null, revision: number) {
    if (!editable || save.isPending || !settings?.width_limits || settings.revision !== revision) {
      previewWidth(column, null, revision);
      return;
    }
    const updated = withColumnWidth(savedWidths, column, width);
    if (updated[column] === savedWidths[column]) {
      previewWidth(column, null, revision);
      return;
    }
    setPreview({ column, width: updated[column] ?? defaultColumnWidth(column), revision });
    save.mutate({ revision, visible: settings.visible, widths: updated });
  }
  return { query, save, editable, widths, previewWidth, commitWidth, previewing: visiblePreview !== null };
}

export function ColumnPicker({
  controls,
}: {
  controls: ReturnType<typeof useRosterColumns>;
}) {
  const { query, save } = controls;
  const settings = query.data;
  if (!settings)
    return query.error ? <p role="alert"><RequestErrorText error={query.error} /></p> : null;
  const disabled = !controls.editable || save.isPending || controls.previewing;
  return (
    <>
      <Popover.Root>
        <Popover.Trigger className={buttonVariants({ variant: "outline", size: "sm" })}>
          <Columns3 aria-hidden="true" />
          Columns
        </Popover.Trigger>
        <Popover.Portal>
          <Popover.Positioner className="layout-popover-position" side="bottom" align="end" sideOffset={6} collisionPadding={8}>
            <Popover.Popup className="roster-columns-popup">
              <fieldset disabled={disabled}>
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
              <div className="actions">
                <Button variant="outline" size="sm" disabled={disabled} onClick={() => save.mutate({
                  revision: settings.revision,
                  visible: settings.defaults,
                })}>Restore default columns</Button>
                {settings.widths && Object.keys(settings.widths).length > 0 &&
                  <Button variant="outline" size="sm" disabled={disabled} onClick={() => save.mutate({
                    revision: settings.revision,
                    visible: settings.visible,
                    widths: {},
                  })}>Reset column widths</Button>}
              </div>
            </Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      </Popover.Root>
      {save.error && (
        <p role="alert">
          <RequestErrorText error={save.error} />{" "}
          <Button
            variant="outline"
            size="sm"
            onClick={() => {
              save.reset();
              void query.refetch();
            }}
          >
            Reload columns
          </Button>
        </p>
      )}
    </>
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
        <span className="badge" data-tone={m.online ? "ok" : "warn"} data-dot>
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
    case "session_deaths":
      return m.session_events ? (
        <span title={`Observed since ${new Date(m.session_events.started_at * 1000).toLocaleString()}`}>
          {m.session_events.deaths.toLocaleString()}
        </span>
      ) : "—";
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
    case "premium":
      return m.premium ? <PremiumTimer premium={m.premium} now={now} /> : "—";
    case "vip":
      return m.vip ? <VipTimer vip={m.vip} now={now} /> : "—";
    case "ping":
      return formatPing(m.ping?.ms);
    default:
      return display(typeof n === "number" ? Math.round(n) : n);
  }
}
