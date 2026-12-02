import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";
import { useLiveView } from "./lib/live-views";
import { copyFor, useCopy, useLocale, type Locale } from "./lib/locale";
import { mapCopy, mapEventCopy, mapPointFormatter } from "./lib/map-copy";
import { useSession } from "./lib/session";

const hourOptions = [1, 6, 12, 24] as const;
type Hours = (typeof hourOptions)[number];
export type MapEventSettings = { visible: boolean; hours: Hours; deaths: boolean; rares: boolean; equipment: boolean };
export type EventMarker = {
  id: number;
  character_id: number;
  character: string;
  kind: "death" | "rare_drop" | "drop";
  label: string | null;
  at: number;
  region?: number;
  zone?: string | null;
  x: number;
  y: number;
};
type EventFrame = {
  region: number | null; server: string; now: number; markers: EventMarker[]; truncated: boolean;
  floor_calibrated?: boolean; height_range?: [number, number] | null;
};
function eventTitle(marker: EventMarker, locale: Locale) {
  const kind = copyFor(mapEventCopy, locale)(marker.kind);
  return marker.label ? `${kind} · ${marker.label}` : kind;
}

function eventArea(marker: EventMarker, locale: Locale) {
  if (marker.zone) return ` · ${marker.zone}`;
  return marker.region === undefined ? "" : ` · ${copyFor(mapCopy, locale)("region", { id: String(marker.region) })}`;
}

export function useMapEvents(character: number, region: number, server: string, settings?: MapEventSettings, active = true) {
  const hours = settings?.hours ?? 1;
  const deaths = settings?.deaths ?? true;
  const rares = settings?.rares ?? true;
  const equipment = settings?.equipment ?? true;
  const scope = useSession(false).data?.cache_scope ?? null;
  const enabled = scope !== null && active && !!settings?.visible && (deaths || rares || equipment);
  const queryKey = ["map-events", scope, character, server, region, hours, deaths, rares, equipment];
  const live = useLiveView({ topic: "map_events", character, filter: { hours, deaths, rares, equipment } }, queryKey, enabled);
  return useQuery({
    queryKey,
    queryFn: ({ signal }) => api<EventFrame>(`/api/characters/${character}/map/events?` + new URLSearchParams({
      hours: String(hours), deaths: String(deaths), rares: String(rares), equipment: String(equipment),
    }), { signal }),
    enabled: enabled && !live,
    refetchInterval: enabled && !live ? 10000 : false,
    meta: { characterAccess: true },
  });
}

export function EventFilters({ settings, disabled, update }: {
  settings: MapEventSettings; disabled: boolean; update: (change: Partial<MapEventSettings>) => void;
}) {
  const locale = useLocale();
  const t = useCopy(mapEventCopy);
  return <fieldset disabled={disabled} lang={locale}>
    <legend>{t("filter")}</legend>
    {(["deaths", "rares", "equipment"] as const).map((kind) => (
      <label key={kind}><input type="checkbox" checked={settings[kind]}
        onChange={(event) => update({ [kind]: event.target.checked })} /> {t(kind)}</label>
    ))}
    <label>{t("last")} <select value={settings.hours} onChange={(event) => {
      const value = hourOptions.find((hours) => hours === Number(event.target.value));
      if (value !== undefined) update({ hours: value });
    }}>
      {hourOptions.map((hours) => <option value={hours} key={hours}>{t("hours", { number: hours.toLocaleString(locale) })}</option>)}
    </select></label>
  </fieldset>;
}

export function MapEventPins({ markers, selected, projectX, projectY, focus }: {
  markers: EventMarker[]; selected?: EventMarker; projectX: (x: number) => number; projectY: (y: number) => number;
  focus: ((marker: EventMarker) => void) | null;
}) {
  const locale = useLocale();
  return <g className="map-event-pins">
    {markers.map((marker) => <g key={marker.id} className={`map-event-pin ${marker.kind}`}
      transform={`translate(${projectX(marker.x)} ${projectY(marker.y)})`}
      onClick={focus ? (event) => { event.stopPropagation(); focus(marker); } : undefined}>
      <title>{eventTitle(marker, locale)} · {marker.character}{eventArea(marker, locale)} · {new Date(marker.at * 1000).toLocaleString(locale)}</title>
      <circle r={selected?.id === marker.id ? 11 : 8} />
      {marker.kind === "death" ? <path d="M-3 -3L3 3M3 -3L-3 3" /> : marker.kind === "rare_drop"
        ? <path d="M0 -4L4 0 0 4 -4 0Z" /> : <path d="M-3 -3H3V3H-3Z" />}
    </g>)}
  </g>;
}

function EventTime({ at, locale }: { at: number; locale: Locale }) {
  const date = new Date(at * 1000);
  return <time dateTime={date.toISOString()}>{date.toLocaleString(locale)}</time>;
}

export function MapEventList({ markers, selected, focus, loading, truncated }: {
  markers: EventMarker[]; selected?: EventMarker; focus: (marker: EventMarker) => void; loading: boolean; truncated: boolean;
}) {
  const locale = useLocale();
  const t = useCopy(mapEventCopy);
  return <div className="map-events-list" lang={locale}>
    {selected && <p role="status">{eventTitle(selected, locale)} · {selected.character}{eventArea(selected, locale)} · <EventTime at={selected.at} locale={locale} />
      {` · ${mapPointFormatter(locale)(selected)}`}</p>}
    {loading ? <p role="status">{t("loading")}</p> : markers.length ? (
      <details>
        <summary>{t("count", { number: markers.length.toLocaleString(locale) })}</summary>
        <ul>{markers.map((marker) => <li key={marker.id}>
          <Button variant="outline" aria-pressed={selected?.id === marker.id} onClick={() => focus(marker)}>
            {eventTitle(marker, locale)} · {marker.character}
          </Button> <EventTime at={marker.at} locale={locale} />
        </li>)}</ul>
      </details>
    ) : <p>{t("empty")}</p>}
    {truncated && <p>{t("limited", { limit: (256).toLocaleString(locale) })}</p>}
  </div>;
}
