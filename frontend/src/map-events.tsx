import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";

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
type EventFrame = { region: number | null; server: string; now: number; markers: EventMarker[]; truncated: boolean };
const labels: Record<EventMarker["kind"], string> = { death: "Death", rare_drop: "Rare drop", drop: "Equipment drop" };

export function eventTitle(marker: EventMarker) {
  return `${labels[marker.kind]}${marker.label ? ` · ${marker.label}` : ""}`;
}

function eventArea(marker: EventMarker) {
  if (marker.zone) return ` · ${marker.zone}`;
  return marker.region === undefined ? "" : ` · Region ${marker.region}`;
}

export function useMapEvents(character: number, region: number, server: string, settings?: MapEventSettings, active = true) {
  const hours = settings?.hours ?? 1;
  const deaths = settings?.deaths ?? true;
  const rares = settings?.rares ?? true;
  const equipment = settings?.equipment ?? true;
  return useQuery({
    queryKey: ["map-events", character, server, region, hours, deaths, rares, equipment],
    queryFn: ({ signal }) => api<EventFrame>(`/api/characters/${character}/map/events?` + new URLSearchParams({
      hours: String(hours), deaths: String(deaths), rares: String(rares), equipment: String(equipment),
    }), { signal }),
    enabled: active && !!settings?.visible && (deaths || rares || equipment),
    refetchInterval: 10000,
    meta: { characterAccess: true },
  });
}

export function EventFilters({ settings, disabled, update }: {
  settings: MapEventSettings; disabled: boolean; update: (change: Partial<MapEventSettings>) => void;
}) {
  return <fieldset disabled={disabled}>
    <legend>Deaths and drops</legend>
    {([['deaths', 'Deaths'], ['rares', 'Rares'], ['equipment', 'Equipment']] as const).map(([kind, title]) => (
      <label key={kind}><input type="checkbox" checked={settings[kind]}
        onChange={(event) => update({ [kind]: event.target.checked })} /> {title}</label>
    ))}
    <label>Last <select value={settings.hours} onChange={(event) => {
      const value = hourOptions.find((hours) => hours === Number(event.target.value));
      if (value !== undefined) update({ hours: value });
    }}>
      {hourOptions.map((hours) => <option value={hours} key={hours}>{hours} h</option>)}
    </select></label>
  </fieldset>;
}

export function MapEventPins({ markers, selected, projectX, projectY, focus }: {
  markers: EventMarker[]; selected?: EventMarker; projectX: (x: number) => number; projectY: (y: number) => number;
  focus: ((marker: EventMarker) => void) | null;
}) {
  return <g className="map-event-pins">
    {markers.map((marker) => <g key={marker.id} className={`map-event-pin ${marker.kind}`}
      transform={`translate(${projectX(marker.x)} ${projectY(marker.y)})`}
      onClick={focus ? (event) => { event.stopPropagation(); focus(marker); } : undefined}>
      <title>{eventTitle(marker)} · {marker.character}{eventArea(marker)} · {new Date(marker.at * 1000).toLocaleString()}</title>
      <circle r={selected?.id === marker.id ? 11 : 8} />
      {marker.kind === "death" ? <path d="M-3 -3L3 3M3 -3L-3 3" /> : marker.kind === "rare_drop"
        ? <path d="M0 -4L4 0 0 4 -4 0Z" /> : <path d="M-3 -3H3V3H-3Z" />}
    </g>)}
  </g>;
}

function EventTime({ at }: { at: number }) {
  const date = new Date(at * 1000);
  return <time dateTime={date.toISOString()}>{date.toLocaleString()}</time>;
}

export function MapEventList({ markers, selected, focus, loading, truncated }: {
  markers: EventMarker[]; selected?: EventMarker; focus: (marker: EventMarker) => void; loading: boolean; truncated: boolean;
}) {
  return <div className="map-events-list">
    {selected && <p role="status">{eventTitle(selected)} · {selected.character}{eventArea(selected)} · <EventTime at={selected.at} />
      {` · ${selected.x.toFixed(1)}, ${selected.y.toFixed(1)}`}</p>}
    {loading ? <p role="status">Loading map events…</p> : markers.length ? (
      <details>
        <summary>Map events ({markers.length})</summary>
        <ul>{markers.map((marker) => <li key={marker.id}>
          <Button variant="outline" aria-pressed={selected?.id === marker.id} onClick={() => focus(marker)}>
            {eventTitle(marker)} · {marker.character}
          </Button> <EventTime at={marker.at} />
        </li>)}</ul>
      </details>
    ) : <p>No matching events with reported positions in this region.</p>}
    {truncated && <p>Results are limited to the newest 256 matching events. Narrow the filters to see a smaller set.</p>}
  </div>;
}
