import { useEffect, useState } from "react";
import { Popover } from "@base-ui/react/popover";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Columns3 } from "lucide-react";
import { Button, buttonVariants } from "./components/ui/button";
import { api, ApiError, type Character } from "./lib/api";
import { characterPresence } from "./lib/character-presence";
import { useLiveView } from "./lib/live-views";
import { latestPreferenceRevision } from "./lib/preference-revision";
import { defaultColumnWidth, withColumnWidth, type ColumnWidthLimits } from "./lib/roster-column-widths";
import { useSession } from "./lib/session";
import { display } from "./measurements";
import { PremiumTimer, VipTimer } from "./premium-timer";
import { copyFor, useCopy, useLocale, type Locale } from "./lib/locale";
import { characterCopy } from "./lib/character-copy";
import { overviewTileCopy } from "./lib/layout-copy";
import { rosterColumnCopy, rosterTableCopy } from "./lib/roster-table-copy";
import { formatPing, formatStatistics } from "./lib/statistics-format";
import { RequestErrorText } from "./request-error-text";

const path = "/api/roster/columns";
export const initialColumns = [
  "character",
  "server",
  "status",
  "level",
  "hp",
  "xp_rate",
  "camp",
];
export function columnTitle(key: string, locale: Locale) {
  return Object.hasOwn(rosterColumnCopy, key) ? copyFor(rosterColumnCopy, locale)(key as keyof typeof rosterColumnCopy) : key;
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

export function useRosterColumns(csrf: string, compact: boolean) {
  const client = useQueryClient();
  const session = useSession().data;
  const scope = session?.cache_scope ?? null;
  const key = ["roster-columns", scope];
  const live = useLiveView({ topic: "roster_columns" }, key, scope !== null);
  const editable = scope !== null && !!csrf && !session?.user?.locked;
  const resizeAvailable = editable && !compact;
  const [preview, setPreview] = useState<{ column: string; width: number; revision: number } | null>(null);
  const query = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<Preferences>(path, { signal }),
    enabled: scope !== null,
    refetchInterval: !live && scope !== null ? 10000 : false,
    refetchOnWindowFocus: !live,
    structuralSharing: (previous, incoming) =>
      latestPreferenceRevision(previous as Preferences | undefined, incoming as Preferences),
  });
  const save = useMutation({
    mutationFn: (settings: { visible: string[]; revision: number; widths?: Record<string, number> }) =>
      api<Preferences>(path, {
        method: "PUT",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        body: JSON.stringify(settings),
      }),
    onSuccess: (updated) => client.setQueryData<Preferences>(key, (current) => latestPreferenceRevision(current, updated)),
    onError: (error) => {
      if (error instanceof ApiError && error.status === 409) return client.invalidateQueries({ queryKey: key, exact: true });
    },
    onSettled: () => setPreview(null),
  });
  const settings = query.data;
  const savedRevision = settings?.revision;
  useEffect(() => {
    setPreview((previous) => resizeAvailable && previous?.revision === savedRevision ? previous : null);
  }, [resizeAvailable, savedRevision]);
  const savedWidths = settings?.widths ?? {};
  const visiblePreview = resizeAvailable && preview?.revision === savedRevision ? preview : null;
  const widths = visiblePreview ? { ...savedWidths, [visiblePreview.column]: visiblePreview.width } : savedWidths;
  function previewWidth(column: string, width: number | null, revision: number) {
    if (width === null) setPreview((previous) => previous?.column === column && previous.revision === revision ? null : previous);
    else if (resizeAvailable && !save.isPending && settings?.revision === revision) setPreview({ column, width, revision });
  }
  function commitWidth(column: string, width: number | null, revision: number) {
    if (!resizeAvailable || save.isPending || !settings?.width_limits || settings.revision !== revision) {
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
  return { query, save, editable, resizeAvailable, widths, previewWidth, commitWidth, previewing: visiblePreview !== null };
}

export function ColumnPicker({
  controls,
  compact,
}: {
  controls: ReturnType<typeof useRosterColumns>;
  compact: boolean;
}) {
  const t = useCopy(rosterTableCopy);
  const locale = useLocale();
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
          {t("columns")}
        </Popover.Trigger>
        <Popover.Portal>
          <Popover.Positioner className="layout-popover-position" side="bottom" align="end" sideOffset={6} collisionPadding={8}>
            <Popover.Popup className="roster-columns-popup">
              {compact && <p className="muted">{t("compactColumns")}</p>}
              <fieldset disabled={disabled}>
                <legend>{t("visible")}</legend>
                {settings.available.map((key) => {
                  const checked = settings.visible.includes(key);
                  return (
                    <label className="checkbox-option" key={key}>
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
                      {columnTitle(key, locale)}
                    </label>
                  );
                })}
              </fieldset>
              <div className="actions">
                <Button variant="outline" size="sm" disabled={disabled} onClick={() => save.mutate({
                  revision: settings.revision,
                  visible: settings.defaults,
                })}>{t("restore")}</Button>
                {settings.widths && Object.keys(settings.widths).length > 0 &&
                  <Button variant="outline" size="sm" disabled={disabled} onClick={() => save.mutate({
                    revision: settings.revision,
                    visible: settings.visible,
                    widths: {},
                  })}>{t("reset")}</Button>}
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
            {t("reloadColumns")}
          </Button>
        </p>
      )}
    </>
  );
}

function elapsed(seconds: number, locale: Locale) {
  const n = Math.max(0, Math.round(seconds));
  const duration = (value: number, unit: "hour" | "minute" | "second") =>
    value.toLocaleString(locale, { style: "unit", unit, unitDisplay: "narrow" });
  if (n < 60) return duration(n, "second");
  if (n < 3600) return `${duration(Math.floor(n / 60), "minute")} ${duration(n % 60, "second")}`;
  return `${duration(Math.floor(n / 3600), "hour")} ${duration(Math.floor((n % 3600) / 60), "minute")}`;
}
export function columnCell(key: string, m: Character, now: number, locale: Locale) {
  const t = copyFor(rosterTableCopy, locale);
  const stats = copyFor(overviewTileCopy, locale);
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
          {t(characterPresence(m))}
          {m.online && m.tracing === true && ` · ${t("tracing")}`}
        </span>
      );
    case "hp":
      return `${display(m.hp, locale)} / ${display(m.hp_max, locale)}`;
    case "vitals":
      return (
        <>
          {display(m.hp, locale)} / {display(m.hp_max, locale)} {stats("hp_vitals")}
          <br />
          {display(m.mp, locale)} / {display(m.mp_max, locale)} {stats("mp_vitals")}
          <br />
          {display(m.xp, locale)} / {display(m.max_xp, locale)} {stats("xp_percent")}
        </>
      );
    case "last_report":
      return new Intl.RelativeTimeFormat(locale, { style: "short" }).format(-Math.max(0, now - m.received_at), "second");
    case "xp_percent":
      return formatStatistics(locale).percent(n);
    case "level_eta_seconds":
    case "botting_seconds":
      return typeof n === "number" ? elapsed(n, locale) : "—";
    case "session_deaths":
      return m.session_events ? (
        <span title={t("observedSince", { time: new Date(m.session_events.started_at * 1000).toLocaleString(locale) })}>
          {m.session_events.deaths.toLocaleString(locale)}
        </span>
      ) : "—";
    case "inventory":
      return typeof m.free_slots === "number"
        ? t(m.free_slots === 1 ? "oneFree" : "manyFree", { count: m.free_slots.toLocaleString(locale) })
        : "—";
    case "job":
      return typeof m.job_type === "string"
        ? m.job_type +
            (m.job_type.toLowerCase() !== "none" &&
            typeof m.job_level === "number"
              ? ` · ${copyFor(characterCopy, locale)("levelBadge", { level: m.job_level.toLocaleString(locale) })}`
              : "")
        : "—";
    case "job_goods": {
      const { pouch_units, transport_units } = m.job_goods ?? {};
      const counts: string[] = [];
      if (pouch_units !== undefined) {
        counts.push(t("inPouch", { count: pouch_units.toLocaleString(locale) }));
      }
      if (transport_units !== undefined) {
        counts.push(t("inTransport", { count: transport_units.toLocaleString(locale) }));
      }
      return counts.join(" · ") || "—";
    }
    case "premium":
      return m.premium ? <PremiumTimer premium={m.premium} /> : "—";
    case "vip":
      return m.vip ? <VipTimer vip={m.vip} /> : "—";
    case "ping":
      return formatPing(m.ping?.ms, locale);
    default:
      return display(typeof n === "number" ? Math.round(n) : n, locale);
  }
}
