import { useState, type Dispatch, type MouseEvent, type SetStateAction } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useSession } from "./lib/session";
import { Link } from "@tanstack/react-router";
import { api, type Character, type Party } from "./lib/api";
import { Button } from "./components/ui/button";
import { RouteScript, type RoutePreview } from "./route-preview";
import { Gameplay } from "./gameplay";
import type { DestinationDraft } from "./native-route";

type Point = { x: number; y: number };
type Marker = Point & { name: string; region: number };
type Located = Character & Point & { region: number };
type Layer = "monsters" | "npcs" | "drops";
type MapLayer = Layer | "characters" | "names" | "training_radius";
type Preferences = { layers: MapLayer[]; hidden: MapLayer[] };
type Frame = {
  at: number | null;
  layers: Record<Layer, Marker[] | null> | null;
};
const kinds: Record<Layer, string> = {
  monsters: "Monsters",
  npcs: "NPCs",
  drops: "Drops",
};
const layerKeys = Object.keys(kinds) as Layer[];

function located(c: Character): c is Located {
  return (
    typeof c.x === "number" &&
    typeof c.y === "number" &&
    typeof c.region === "number"
  );
}

function camp(c: Located) {
  if (
    c.camp_region !== c.region ||
    typeof c.camp_x !== "number" ||
    typeof c.camp_y !== "number" ||
    typeof c.radius !== "number" ||
    c.radius <= 0
  )
    return null;
  return { x: c.camp_x, y: c.camp_y, r: c.radius };
}

function Scene({
  focus,
  members,
  at,
  draft,
  onDraft,
}: {
  focus: Located;
  members: Located[];
  at: number;
  draft: string;
  onDraft: (value: string) => void;
}) {
  const [scale, setScale] = useState(1);
  const [fit, setFit] = useState<"focus" | "party" | "route">("focus");
  const [route, setRoute] = useState<RoutePreview | null>(null);
  const [destination, setDestination] = useState<DestinationDraft>({
    region: String(focus.region),
    x: "",
    y: "",
  });
  const [pickingDestination, setPickingDestination] = useState(false);
  const session = useSession();
  const canCalculate =
    focus.online && (focus.access === "owner" || focus.access === "play") &&
    !!session.data?.user && !session.data.user.locked &&
    (focus.route_walk === true || focus.route_teleports === true);
  const [hidden, setHidden] = useState<number[]>([]);
  const cache = useQueryClient();
  const preferenceKey = ["map-preferences"];
  const preferences = useQuery({
    queryKey: preferenceKey,
    queryFn: () => api<Preferences>("/api/map/preferences"),
  });
  const updateLayer = useMutation({
    mutationFn: ({ layer, visible }: { layer: MapLayer; visible: boolean }) =>
      api<Preferences>("/api/map/preferences/" + layer, {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          "X-CSRF-Token": session.data?.csrf_token ?? "",
        },
        body: JSON.stringify({ visible }),
      }),
    onSuccess: (next) => cache.setQueryData(preferenceKey, next),
    onSettled: () => {
      void cache.invalidateQueries({ queryKey: preferenceKey });
    },
  });
  const shown = (layer: MapLayer) => !preferences.data?.hidden.includes(layer);
  const rings = shown("training_radius");
  const labels = shown("names");
  const visibleLayers = layerKeys.filter(shown);
  const [offset, setOffset] = useState<Point>({ x: 0, y: 0 });
  const frame = useQuery({
    meta: { characterAccess: true },
    queryKey: ["nearby", focus.id, focus.received_at],
    queryFn: () => api<Frame>(`/api/characters/${focus.id}/nearby`),
    refetchInterval: 5000,
    gcTime: 15000,
  });
  const visible = members.filter((m) => !hidden.includes(m.id));
  const areas = visible.flatMap((m) => {
    const a = camp(m);
    return a ? [{ ...a, id: m.id, name: m.name }] : [];
  });
  const anchors: Point[] =
    fit === "route" && route
      ? route.legs.flat()
      : fit === "party" && visible.length
        ? [...visible]
        : [focus];
  if (fit === "party" && rings) {
    for (const a of areas)
      anchors.push(
        { x: a.x - a.r, y: a.y - a.r },
        { x: a.x + a.r, y: a.y + a.r },
      );
  }
  const xs = anchors.map((p) => p.x),
    ys = anchors.map((p) => p.y);
  const left = Math.min(...xs),
    right = Math.max(...xs),
    bottom = Math.min(...ys),
    top = Math.max(...ys);
  const cx = (left + right) / 2 + offset.x,
    cy = (top + bottom) / 2 + offset.y;
  // One uniform scale preserves game distances and the circular training radius.
  const factor =
    Math.min(
      680 / Math.max(160, right - left),
      320 / Math.max(80, top - bottom),
    ) * scale;
  const projectX = (x: number) => 400 + (x - cx) * factor,
    projectY = (y: number) => 200 - (y - cy) * factor;
  const hasDestination =
    canCalculate &&
    destination.region !== "" &&
    Number(destination.region) === focus.region &&
    destination.x !== "" &&
    destination.y !== "" &&
    Number.isFinite(Number(destination.x)) &&
    Number.isFinite(Number(destination.y));
  function chooseDestination(event: MouseEvent<SVGSVGElement>) {
    if (!canCalculate || !pickingDestination) return;
    const matrix = event.currentTarget.getScreenCTM();
    if (!matrix) return;
    const point = event.currentTarget.createSVGPoint();
    point.x = event.clientX;
    point.y = event.clientY;
    const { x, y } = point.matrixTransform(matrix.inverse());
    setDestination({
      region: String(focus.region),
      x: (cx + (x - 400) / factor).toFixed(2),
      y: (cy + (200 - y) / factor).toFixed(2),
    });
    setPickingDestination(false);
  }
  const step = 10 ** Math.floor(Math.log10(100 / factor));
  const tick =
    100 / factor / step >= 5
      ? 5 * step
      : 100 / factor / step >= 2
        ? 2 * step
        : step;
  const ticks = (start: number, end: number) =>
    Array.from(
      { length: Math.ceil((end - start) / tick) + 1 },
      (_, i) => (Math.ceil(start / tick) + i) * tick,
    ).filter((v) => v <= end);
  const plotLayers = frame.data?.layers;
  function center(target: "focus" | "party" | "route") {
    setFit(target);
    setScale(1);
    setOffset({ x: 0, y: 0 });
  }
  function pan(dx: number, dy: number) {
    setOffset((v) => ({
      x: v.x + (dx * 80) / factor,
      y: v.y + (dy * 80) / factor,
    }));
  }
  return (
    <>
      <div className="map-heading">
        <div>
          <h2>
            {typeof focus.zone === "string"
              ? focus.zone
              : "Region " + focus.region}
          </h2>
          <p>
            {focus.server} · Region {focus.region} ·{" "}
            {focus.online ? "Live" : "Last known position"}
          </p>
        </div>
        <div className="actions">
          <Button variant="outline" onClick={() => center("focus")}>
            Recenter
          </Button>
          {canCalculate && (
            <Button
              variant="outline"
              aria-pressed={pickingDestination}
              onClick={() => setPickingDestination((active) => !active)}
            >
              Pick route destination
            </Button>
          )}
          <Button
            variant="outline"
            onClick={() => {
              setHidden([]);
              center("party");
            }}
          >
            Show all
          </Button>
          <Button
            variant="outline"
            aria-label="Zoom out"
            disabled={scale <= 0.125}
            onClick={() => setScale((v) => Math.max(v / 2, 0.125))}
          >
            −
          </Button>
          <output aria-label="Zoom">{scale}×</output>
          <Button
            variant="outline"
            aria-label="Zoom in"
            disabled={scale >= 16}
            onClick={() => setScale((v) => Math.min(v * 2, 16))}
          >
            +
          </Button>
        </div>
      </div>
      {canCalculate && pickingDestination && (
        <p role="status">
          Choose a point on the map, or enter coordinates in Route script.
        </p>
      )}
      <div className="map-grid">
        <div className="map-canvas">
          <svg
            viewBox="0 0 800 400"
            role="img"
            className={
              canCalculate && pickingDestination ? "map-picking-destination" : undefined
            }
            onClick={canCalculate && pickingDestination ? chooseDestination : undefined}
            aria-label={`Positions in region ${focus.region}, focused on ${focus.name}`}
          >
            <rect width="800" height="400" fill="#121e22" />
            {ticks(cx - 400 / factor, cx + 400 / factor).map((x) => (
              <g key={x} className="map-gridline">
                <line x1={projectX(x)} y1="0" x2={projectX(x)} y2="400" />
                <text x={projectX(x) + 4} y="392">
                  {x}
                </text>
              </g>
            ))}
            {ticks(cy - 200 / factor, cy + 200 / factor).map((y) => (
              <g key={y} className="map-gridline">
                <line x1="0" y1={projectY(y)} x2="800" y2={projectY(y)} />
                <text x="4" y={projectY(y) - 4}>
                  {y}
                </text>
              </g>
            ))}
            {rings &&
              areas.map((a) => (
                <circle
                  key={a.id}
                  className="map-ring"
                  cx={projectX(a.x)}
                  cy={projectY(a.y)}
                  r={a.r * factor}
                >
                  <title>
                    {a.name} training radius {a.r}
                  </title>
                </circle>
              ))}
            {route?.legs.map((leg) => (
              <g
                key={leg[0].line}
                className="map-route"
                aria-label={`Route leg from line ${leg[0].line}`}
              >
                <polyline
                  points={leg
                    .map((p) => `${projectX(p.x)},${projectY(p.y)}`)
                    .join(" ")}
                />
                {leg.map((p) => (
                  <circle
                    key={p.line}
                    cx={projectX(p.x)}
                    cy={projectY(p.y)}
                    r="3"
                  >
                    <title>
                      Line {p.line} · {p.x.toFixed(1)}, {p.y.toFixed(1)}
                    </title>
                  </circle>
                ))}
              </g>
            ))}
            {hasDestination && (
              <circle
                className="map-destination"
                r={6}
                cx={projectX(Number(destination.x))}
                cy={projectY(Number(destination.y))}
              >
                <title>Route destination {destination.x}, {destination.y}</title>
              </circle>
            )}
            {visibleLayers.flatMap((kind) =>
              (plotLayers?.[kind] ?? [])
                .filter((m) => m.region === focus.region)
                .map((m, i) => (
                  <g
                    key={kind + i}
                    transform={`translate(${projectX(m.x)} ${projectY(m.y)})`}
                    className={`map-marker ${kind}`}
                  >
                    <title>
                      {kinds[kind]} · {m.name} ({Math.round(m.x)},{" "}
                      {Math.round(m.y)})
                    </title>
                    {kind === "drops" ? (
                      <path d="M0 -4L4 0 0 4 -4 0Z" />
                    ) : kind === "npcs" ? (
                      <rect x="-3" y="-3" width="6" height="6" />
                    ) : (
                      <circle r="3" />
                    )}
                  </g>
                )),
            )}
            {shown("characters") &&
              visible.map((m) => (
                <g
                  key={m.id}
                  transform={`translate(${projectX(m.x)} ${projectY(m.y)})`}
                  className={
                    m.online ? "map-character" : "map-character offline"
                  }
                >
                  <title>
                    {m.name} ({m.x.toFixed(1)}, {m.y.toFixed(1)})
                  </title>
                  {m.id === focus.id && <circle r="9" className="map-focus" />}
                  <circle r="4.5" />
                  {labels && (
                    <text x="8" y="-7">
                      {m.name}
                    </text>
                  )}
                </g>
              ))}
          </svg>
        </div>
        <aside className="map-controls">
          <fieldset
            disabled={
              !preferences.data ||
              updateLayer.isPending ||
              !!session.data?.user?.locked
            }
          >
            <legend>Layers</legend>
            <label>
              <input
                type="checkbox"
                checked={shown("characters")}
                onChange={(e) =>
                  updateLayer.mutate({
                    layer: "characters",
                    visible: e.target.checked,
                  })
                }
              />{" "}
              Party positions
            </label>
            <label>
              <input
                type="checkbox"
                checked={rings}
                onChange={(e) =>
                  updateLayer.mutate({
                    layer: "training_radius",
                    visible: e.target.checked,
                  })
                }
              />{" "}
              Training radius
            </label>
            <label>
              <input
                type="checkbox"
                checked={labels}
                onChange={(e) =>
                  updateLayer.mutate({
                    layer: "names",
                    visible: e.target.checked,
                  })
                }
              />{" "}
              Character names
            </label>
            {layerKeys.map((k) => (
              <label key={k}>
                <input
                  type="checkbox"
                  checked={visibleLayers.includes(k)}
                  onChange={(e) =>
                    updateLayer.mutate({ layer: k, visible: e.target.checked })
                  }
                />
                <span className={`map-key ${k}`}>{kinds[k]}</span>
                <small>
                  {plotLayers?.[k]?.filter((m) => m.region === focus.region)
                    .length ?? "Unavailable"}
                </small>
              </label>
            ))}
          </fieldset>
          <fieldset>
            <legend>Characters</legend>
            {members.map((c) => (
              <label key={c.id}>
                <input
                  type="checkbox"
                  checked={!hidden.includes(c.id)}
                  onChange={(e) =>
                    setHidden((v) =>
                      e.target.checked
                        ? v.filter((id) => id !== c.id)
                        : [...v, c.id],
                    )
                  }
                />
                {c.name}
              </label>
            ))}
          </fieldset>
        </aside>
      </div>
      {(preferences.error || updateLayer.error) && (
        <p role="alert">{(preferences.error || updateLayer.error)?.message}</p>
      )}
      {frame.isError && <p role="alert">{frame.error.message}</p>}
      <div className="actions map-pan">
        {(
          [
            ["West", -1, 0],
            ["North", 0, 1],
            ["South", 0, -1],
            ["East", 1, 0],
          ] as const
        ).map(([name, x, y]) => (
          <Button
            variant="outline"
            size="sm"
            aria-label={`Pan ${name.toLowerCase()}`}
            key={name}
            onClick={() => pan(x, y)}
          >
            {name}
          </Button>
        ))}
        <span>
          Center {cx.toFixed(1)}, {cy.toFixed(1)} · Grid {tick} units
        </span>
      </div>
      <RouteScript
        character={focus.id}
        native={
          canCalculate
            ? {
                region: focus.region,
                walking: focus.route_walk === true,
                teleports: focus.route_teleports === true,
                destination,
                setDestination,
              }
            : undefined
        }
        script={draft}
        setScript={onDraft}
        onPreview={(next) => {
          setRoute(next);
          if (next || fit === "route") center(next ? "route" : "focus");
        }}
        onFit={() => center("route")}
      />
      <div className="table-scroll">
        <table>
          <thead>
            <tr>
              <th>Character</th>
              <th>Position</th>
              <th>Training center</th>
              <th>Radius</th>
              <th>Last report</th>
            </tr>
          </thead>
          <tbody>
            {members.map((c) => {
              const a = camp(c);
              return (
                <tr key={c.id}>
                  <td>
                    <Link to="/characters/$id" params={{ id: String(c.id) }}>
                      {c.name}
                    </Link>
                  </td>
                  <td>
                    {c.x.toFixed(1)}, {c.y.toFixed(1)}
                  </td>
                  <td>{a ? `${a.x.toFixed(1)}, ${a.y.toFixed(1)}` : "—"}</td>
                  <td>{a?.r ?? "—"}</td>
                  <td>{Math.max(0, at - c.received_at)}s ago</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </>
  );
}

export function CharacterMap({ member, draft, onDraft }: {
  member: Character;
  draft: string;
  onDraft: (draft: string) => void;
}) {
  const roster = useQuery({
    queryKey: ["party"],
    queryFn: () => api<Party>("/api/party"),
    refetchInterval: 10000,
  });
  if (!located(member)) return <p>This character has no available map position.</p>;
  const members = (roster.data?.members ?? []).filter(located).filter((candidate) =>
    candidate.id !== member.id && candidate.server === member.server && candidate.region === member.region,
  );
  return (
    <div className="panel">
      <Scene key={`${member.id}/${member.server}/${member.region}`} focus={member}
        members={[member, ...members]} at={roster.data?.now ?? Math.floor(Date.now() / 1000)}
        draft={draft} onDraft={onDraft} />
    </div>
  );
}

export type MapWorkspace = {
  selected?: number;
  drafts: Record<number, string>;
};

type MapWorkspaceProps = {
  workspace: MapWorkspace;
  setWorkspace: Dispatch<SetStateAction<MapWorkspace>>;
};

export function WorldMap({ character }: { character?: number }) {
  const [workspace, setWorkspace] = useState<MapWorkspace>({ selected: character, drafts: {} });
  return <FleetMap workspace={workspace} setWorkspace={setWorkspace} />;
}

export function RosterLiveMap(props: MapWorkspaceProps) {
  return <FleetMap {...props} embedded />;
}

function FleetMap({
  workspace,
  setWorkspace,
  embedded = false,
}: MapWorkspaceProps & {
  embedded?: boolean;
}) {
  const session = useSession();
  const { selected, drafts } = workspace;
  const roster = useQuery({
    queryKey: ["party"],
    queryFn: () => api<Party>("/api/party"),
    refetchInterval: 10000,
  });
  if (roster.isError) return <p role="alert">{roster.error.message}</p>;
  if (!roster.data) return <p role="status">Loading map…</p>;
  const positions = roster.data.members.filter(located);
  const focus =
    selected == null ? positions[0] : positions.find((c) => c.id === selected);
  return (
    <>
      {embedded ? <h2>Live panel</h2> : <h1>World map</h1>}
      <div className="panel">
        <label>
          {embedded ? "Character in the live panel" : "Focus character"}{" "}
          <select
            value={focus?.id ?? ""}
            onChange={(event) => {
              const value = event.target.value;
              setWorkspace((previous) => ({ ...previous, selected: value ? Number(value) : undefined }));
            }}
          >
            {!focus && <option value="">Choose a character</option>}
            {positions.map((c) => (
              <option value={c.id} key={c.id}>
                {c.server} · {c.name}
              </option>
            ))}
          </select>
        </label>
        {embedded && focus && (
          <>
            <Link to="/characters/$id" params={{ id: String(focus.id) }}>
              Open {focus.name}
            </Link>
            {(focus.access === "owner" || focus.access === "play") &&
              focus.bot_controls === true &&
              session.data?.csrf_token &&
              !session.data.user?.locked && (
                <Gameplay
                  key={focus.id}
                  id={String(focus.id)}
                  character={focus}
                  csrf={session.data.csrf_token}
                  canWrite
                  variant="compact"
                />
              )}
          </>
        )}
        {focus ? (
          <Scene
            key={`${focus.id}/${focus.server}/${focus.region}`}
            focus={focus}
            draft={drafts[focus.id] ?? ""}
            onDraft={(value) =>
              setWorkspace((previous) => ({ ...previous, drafts: { ...previous.drafts, [focus.id]: value } }))
            }
            members={positions.filter(
              (c) => c.server === focus.server && c.region === focus.region,
            )}
            at={roster.data.now}
          />
        ) : (
          <p>
            {selected
              ? "This character has no available map position."
              : "Waiting for character positions."}
          </p>
        )}
        {Object.entries(drafts)
          .filter(
            ([id, text]) => text && !positions.some((c) => c.id === Number(id)),
          )
          .map(([id, text]) => (
            <details className="route-script" key={id}>
              <summary>Recover script draft</summary>
              <label>
                Your script text
                <textarea readOnly value={text} rows={5} />
              </label>
            </details>
          ))}
      </div>
    </>
  );
}
