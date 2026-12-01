import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { equipmentStatCopy, formattedEquipmentInstance, type EquipmentRanges, type EquipmentRolls } from "./lib/equipment-stats";
import { inventoryCopy } from "./lib/inventory-copy";
import { copyFor, useCopy, useLocale, type Translation } from "./lib/locale";
import { publicOptions, publicRead, usePublicToken } from "./lib/public";

interface Settings {
  characters: number[];
  corner: string;
  hide_names: boolean;
  split: boolean;
  panels: boolean;
  level_xp: boolean;
  hp_mp: boolean;
  job: boolean;
  drops: boolean;
  drop_filter: "all" | "rare" | "rare_and_blue";
  session_totals: boolean;
  theme: "light" | "dark";
  scale: number;
  drop_seconds: number;
  keep_drops: boolean;
}
interface OverlayState {
  revision: number;
  active: boolean;
  session_at: number | null;
  settings: Settings;
  characters: { id: number; name: string; server: string }[];
}
interface SourceLinks {
  panel: string;
  drops: string | null;
}
interface Panel {
  name: string;
  sample?: boolean;
  level?: number;
  xp?: number;
  max_xp?: number;
  hp?: number;
  hp_max?: number;
  mp?: number;
  mp_max?: number;
  job_level?: number;
  job_name?: string;
  job_xp?: number;
  job_max_xp?: number;
  session?: {
    deaths: number;
    drops: number;
    carried_gold_change: number | null;
    adjusted_gold_change?: number | null;
    kills: number | null;
    xp_change: number | null;
  };
}
interface Frame {
  corner: string;
  theme: Settings["theme"];
  scale: number;
  panels: Panel[];
  drops: {
    name: string;
    item: string | null;
    at: number;
    rare: boolean;
    icon?: string;
    blue_options?: number;
    sample?: boolean;
    attributes?: string[];
    stat_rolls?: EquipmentRolls;
    stat_values?: EquipmentRanges;
    seal_grade?: string;
  }[];
  sample_expires_at?: number | null;
  drop_expires_at?: number | null;
}
function refreshAfter(frame: Frame | undefined, interval: number) {
  const expiry = Math.min(
    frame?.sample_expires_at ?? Infinity,
    frame?.drop_expires_at ?? Infinity,
  );
  return Math.max(250, Math.min(interval, expiry * 1000 - Date.now()));
}
const corners: Record<string, string> = {
  top_left: "Top left",
  top_right: "Top right",
  bottom_left: "Bottom left",
  bottom_right: "Bottom right",
};
const fields = {
  hide_names: "Hide character names",
  panels: "Character panels",
  level_xp: "Level and EXP",
  hp_mp: "HP and MP",
  job: "Job level, EXP and nickname",
  session_totals: "Session totals",
  drops: "Drop cards",
  split: "Separate drop-card source",
};
const blueDropCopy = {
  count: [
    "Blue attributes {count}", "Mavi özellikler {count}", "Blaue Attribute {count}",
    "Atributos azules {count}", "Atributos azuis {count}",
  ],
  availability: [
    "Live blue cards require pickup observation on the character’s publisher.",
    "Canlı mavi kartlar için karakterin yayıncısında eşya toplama takibi gerekir.",
    "Für blaue Live-Karten muss beim Sender des Charakters die Beuteerfassung aktiv sein.",
    "Las tarjetas azules en directo requieren que el emisor del personaje registre las recogidas.",
    "Os cartões azuis ao vivo exigem que o publicador do personagem observe as coletas.",
  ],
} satisfies Record<string, Translation>;

function Meter({
  label,
  value,
  max,
}: {
  label: string;
  value?: number;
  max?: number;
}) {
  if (value == null) return null;
  return (
    <div className={"stream-meter " + label.toLowerCase()}>
      <span>{label}</span>
      {max != null && max > 0 && (
        <progress aria-label={label} value={value} max={max} />
      )}
      <span>
        {value.toLocaleString()}
        {max != null && " / " + max.toLocaleString()}
      </span>
    </div>
  );
}
function DropIcon({ icon, token }: { icon: string; token?: string }) {
  const { data: png } = useQuery({
    queryKey: ["stream-drop-icon", token ?? null, icon],
    retry: false,
    staleTime: Infinity,
    gcTime: 0,
    queryFn: async ({ signal }) => {
      const path = token ? "/api/public/stream/icons/" : "/api/overlay/preview/icons/";
      const response = await fetch(path + encodeURIComponent(icon), {
        credentials: "same-origin",
        cache: "no-store",
        ...(token ? publicOptions(token) : {}),
        signal,
      });
      if (!response.ok) throw new Error("Drop icon unavailable.");
      return response.blob();
    },
  });
  const [image, setImage] = useState<{ png: Blob; url: string }>();
  useEffect(() => {
    if (!png) return;
    const url = URL.createObjectURL(png);
    setImage({ png, url });
    return () => URL.revokeObjectURL(url);
  }, [png]);
  if (!image || image.png !== png) return null;
  return <img src={image.url} alt="" width="24" height="24" />;
}

function Output({ frame, token }: { frame: Frame; token?: string }) {
  const locale = useLocale();
  const t = copyFor(blueDropCopy, locale);
  const stat = copyFor(equipmentStatCopy, locale);
  const itemText = copyFor(inventoryCopy, locale);
  return (
    <div
      className={`stream-stage ${frame.corner} ${frame.theme}`}
      style={{ zoom: frame.scale / 100 }}
      aria-label="Stream content"
    >
      {frame.panels.map((c, i) => (
        <article className="stream-card" key={i}>
          <div className="stream-title">
            <strong>{c.name}</strong>
            {c.level !== undefined && <span>Lv. {c.level}</span>}
          </div>
          <Meter label="HP" value={c.hp} max={c.hp_max} />
          <Meter label="MP" value={c.mp} max={c.mp_max} />
          <Meter label="EXP" value={c.xp} max={c.max_xp} />
          {(c.job_level != null || c.job_name) && (
            <p>
              {c.job_name ?? "Job"}
              {c.job_level != null && ` · Lv. ${c.job_level}`}
            </p>
          )}
          <Meter label="Job EXP" value={c.job_xp} max={c.job_max_xp} />
          {c.session && (
            <div className="stream-totals">
              {c.session.xp_change != null && (
                <span>
                  {c.session.xp_change.toLocaleString(undefined, {
                    signDisplay: "exceptZero",
                  })}{" "}
                  EXP
                </span>
              )}
              {c.session.kills != null && <span>{c.session.kills} kills</span>}
              <span>{c.session.drops} drops</span>
              <span>{c.session.deaths} deaths</span>
              {(c.session.adjusted_gold_change ?? c.session.carried_gold_change) != null && (
                <span>
                  Gold{" "}
                  {(
                    c.session.adjusted_gold_change ?? c.session.carried_gold_change
                  )?.toLocaleString(undefined, { signDisplay: "exceptZero" })}
                </span>
              )}
            </div>
          )}
        </article>
      ))}
      {frame.drops.map((d, i) => (
        <article
          className={"stream-card stream-drop" + (d.rare ? " rare" : "")}
          key={i}
        >
          <div className="stream-drop-detail">
            <div className="stream-drop-item">
              {d.icon && <DropIcon icon={d.icon} token={token} />}
              <strong>{d.item ?? (d.rare ? "Rare drop" : "Item drop")}</strong>
            </div>
            {d.seal_grade && <div className="stream-drop-options">{d.seal_grade}</div>}
            {d.stat_rolls && <ul className="m-0 flex list-none flex-wrap gap-x-3 p-0" aria-label={itemText(d.stat_values ? "equipmentValues" : "rolledStats")}>
              {formattedEquipmentInstance(d.stat_rolls, d.stat_values, locale).map(({ key, value }) =>
                <li key={key}>{stat(key)} · {value}</li>)}
            </ul>}
            {d.blue_options != null && d.blue_options > 0 && (
              <div className="stream-drop-options">{t("count", { count: d.blue_options.toLocaleString(locale) })}</div>
            )}
            {!!d.attributes?.length && (
              <ul className="item-blue-attributes">
                {d.attributes.map((attribute, index) => <li key={index}>{attribute}</li>)}
              </ul>
            )}
          </div>
          <span>{d.name}</span>
        </article>
      ))}
    </div>
  );
}
export function StreamSource() {
  const token = usePublicToken();
  const result = useQuery({
    queryKey: ["public-stream", token],
    enabled: !!token,
    retry: false,
    gcTime: 0,
    refetchInterval: ({ state }) => refreshAfter(state.data, 3000),
    refetchIntervalInBackground: true,
    queryFn: () => publicRead<Frame>("/api/public/stream", token),
  });
  return (
    <div className="stream-page">
      {!token || result.isError ? (
        <p className="sr-only" role="status">
          This overlay is unavailable.
        </p>
      ) : result.data ? (
        <Output frame={result.data} token={token} />
      ) : (
        <p className="sr-only" role="status">
          Loading overlay…
        </p>
      )}
    </div>
  );
}
function SettingsForm({
  state,
  save,
  pending,
}: {
  state: OverlayState;
  save: (d: Settings) => void;
  pending: boolean;
}) {
  const [d, set] = useState(state.settings);
  const t = useCopy(blueDropCopy);
  return (
    <form
      className="panel overlay-form"
      onSubmit={(e) => {
        e.preventDefault();
        save(d);
      }}
    >
      <fieldset>
        <legend>Characters</legend>
        {state.characters.length ? (
          state.characters.map((c) => (
            <label key={c.id}>
              <input
                type="checkbox"
                checked={d.characters.includes(c.id)}
                onChange={(e) =>
                  set({
                    ...d,
                    characters: e.target.checked
                      ? [...d.characters, c.id]
                      : d.characters.filter((id) => id !== c.id),
                  })
                }
              />
              {c.name} <small>{c.server}</small>
            </label>
          ))
        ) : (
          <p>No owned characters yet.</p>
        )}
      </fieldset>
      <fieldset>
        <legend>Display</legend>
        {Object.entries(fields).map(([key, label]) => (
          <label key={key}>
            <input
              type="checkbox"
              checked={d[key as keyof typeof fields]}
              onChange={(e) => set({ ...d, [key]: e.target.checked })}
            />
            {label}
          </label>
        ))}
        <label>
          Corner{" "}
          <select
            value={d.corner}
            onChange={(e) => set({ ...d, corner: e.target.value })}
          >
            {Object.entries(corners).map(([id, name]) => (
              <option key={id} value={id}>
                {name}
              </option>
            ))}
          </select>
        </label>
        <label>
          Theme
          <select
            value={d.theme}
            onChange={(e) =>
              set({ ...d, theme: e.target.value as Settings["theme"] })
            }
          >
            <option value="dark">Dark</option>
            <option value="light">Light</option>
          </select>
        </label>
        <label>
          Size
          <select
            value={d.scale}
            onChange={(e) => set({ ...d, scale: Number(e.target.value) })}
          >
            {[75, 100, 125, 150].map((n) => (
              <option key={n} value={n}>
                {n}%
              </option>
            ))}
          </select>
        </label>
        {d.drops && (
          <>
            <label>
              Which drops to show
              <select
                value={d.drop_filter}
                onChange={(e) => set({ ...d, drop_filter: e.target.value as Settings["drop_filter"] })}
              >
                <option value="all">Every drop</option>
                <option value="rare">Rares only</option>
                <option value="rare_and_blue">Rares and blues</option>
              </select>
            </label>
            {d.drop_filter === "rare_and_blue" && (
              <p className="muted">{t("availability")}</p>
            )}
            <label>
              Drop display
              <select
                value={d.keep_drops ? "keep" : "timed"}
                onChange={(e) =>
                  set({ ...d, keep_drops: e.target.value === "keep" })
                }
              >
                <option value="timed">Show temporarily</option>
                <option value="keep">Keep latest drops</option>
              </select>
            </label>
            {!d.keep_drops && (
              <label>
                Drop duration
                <select
                  value={d.drop_seconds}
                  onChange={(e) =>
                    set({ ...d, drop_seconds: Number(e.target.value) })
                  }
                >
                  {[5, 8, 12, 15, 20].map((n) => (
                    <option key={n} value={n}>
                      {n} seconds
                    </option>
                  ))}
                </select>
              </label>
            )}
          </>
        )}
      </fieldset>
      <Button type="submit" disabled={pending}>
        Save overlay
      </Button>
    </form>
  );
}
function Address({ name, address }: { name: string; address: string }) {
  const [copied, setCopied] = useState(false);
  const [fallback, setFallback] = useState(false);
  async function copy() {
    try {
      await navigator.clipboard.writeText(address);
      setCopied(true);
    } catch {
      setFallback(true);
    }
  }
  return (
    <div className="overlay-address">
      <a href={address} target="_blank" rel="noreferrer">
        Open {name.toLowerCase()} source
      </a>
      <Button variant="outline" onClick={copy}>
        Copy {name.toLowerCase()} address
      </Button>
      {copied && <span role="status">Copied</span>}
      {fallback && (
        <input
          aria-label={name + " source address"}
          value={address}
          readOnly
          onFocus={(e) => e.currentTarget.select()}
        />
      )}
    </div>
  );
}
export function Overlay({ csrf }: { csrf: string }) {
  const [links, showLinks] = useState<SourceLinks | null>(null);
  const [notice, setNotice] = useState("");
  const client = useQueryClient();
  const state = useQuery({
    queryKey: ["overlay"],
    queryFn: () => api<OverlayState>("/api/overlay"),
  });
  const preview = useQuery({
    queryKey: ["overlay-preview"],
    queryFn: () => api<Frame>("/api/overlay/preview"),
    refetchInterval: ({ state }) => refreshAfter(state.data, 5000),
  });
  const sample = useMutation({
    mutationFn: (kind: "characters" | "rare_drop" | "blue_drop") =>
      post("/api/overlay/preview/samples", csrf, { kind }),
    onSuccess: () =>
      client.invalidateQueries({ queryKey: ["overlay-preview"] }),
  });
  type Change =
    | { kind: "save"; settings: Settings }
    | { kind: "links" | "revoke" | "session" };
  const change = useMutation({
    mutationFn: async (action: Change) => {
      const revision = state.data!.revision;
      if (action.kind === "save") {
        await api("/api/overlay", {
          method: "PUT",
          headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
          body: JSON.stringify({ revision, settings: action.settings }),
        });
        if (
          action.settings.split !== state.data!.settings.split ||
          !action.settings.characters.length
        )
          showLinks(null);
      } else if (action.kind === "links") {
        showLinks(
          await post<SourceLinks>("/api/overlay/links", csrf, { revision }),
        );
      } else {
        await post("/api/overlay/" + action.kind, csrf, { revision });
        if (action.kind === "revoke") showLinks(null);
      }
      return {
        save: "Overlay saved.",
        links: "New source addresses issued.",
        revoke: "Source addresses revoked.",
        session: "Session counters reset.",
      }[action.kind];
    },
    onSuccess: async (msg) => {
      setNotice(msg);
      await Promise.all([
        client.invalidateQueries({ queryKey: ["overlay"] }),
        client.invalidateQueries({ queryKey: ["overlay-preview"] }),
      ]);
    },
    onError: () => client.invalidateQueries({ queryKey: ["overlay"] }),
  });
  if (state.isError) return <p role="alert">{state.error.message}</p>;
  if (!state.data) return <p role="status">Loading overlay settings…</p>;
  const s = state.data;
  return (
    <>
      <div className="page-header">
        <div>
          <h1>Stream overlay</h1>
          <p>Configure OBS browser sources for live character vitals and drop cards.</p>
        </div>
      </div>
      <div className="overlay-columns">
        <SettingsForm
          key={s.revision}
          state={s}
          pending={change.isPending}
          save={(settings) => change.mutate({ kind: "save", settings })}
        />
        <div className="stack">
          <section className="panel overlay-preview">
            <h2>Preview</h2>
            <div className="actions">
              <Button
                variant="outline"
                size="sm"
                disabled={sample.isPending}
                onClick={() => sample.mutate("characters")}
              >
                Sample characters (20 s)
              </Button>
              <Button
                variant="outline"
                size="sm"
                disabled={sample.isPending}
                onClick={() => sample.mutate("rare_drop")}
              >
                Test rare drop
              </Button>
              <Button
                variant="outline"
                size="sm"
                disabled={sample.isPending || s.settings.drop_filter === "rare"}
                onClick={() => sample.mutate("blue_drop")}
              >
                Test drop with blues
              </Button>
            </div>
            {sample.error && <p role="alert">{sample.error.message}</p>}
            {preview.isError ? (
              <p role="alert">{preview.error.message}</p>
            ) : preview.data ? (
              <div className="preview-surface">
                {!preview.data.panels.length && !preview.data.drops.length && (
                  <p>Waiting for selected characters or drops.</p>
                )}
                <Output frame={preview.data} />
              </div>
            ) : (
              <p>Loading preview…</p>
            )}
          </section>
          <section className="panel">
            <h2>OBS sources</h2>
            <p>
              Add the address to an OBS Browser Source. Use a width of 460 pixels
              and a height of 900 pixels, or more for multiple characters.
            </p>
            <div className="actions">
              <Button
                disabled={!s.settings.characters.length || change.isPending}
                onClick={() => change.mutate({ kind: "links" })}
              >
                {s.active ? "Rotate addresses" : "Issue addresses"}
              </Button>
              {s.active && (
                <Button
                  variant="outline"
                  disabled={change.isPending}
                  onClick={() => change.mutate({ kind: "revoke" })}
                >
                  Revoke addresses
                </Button>
              )}
              {s.revision > 0 && (
                <Button
                  variant="outline"
                  disabled={change.isPending}
                  onClick={() => change.mutate({ kind: "session" })}
                >
                  Reset session totals
                </Button>
              )}
            </div>
            {s.active && links && (
              <div key={links.panel}>
                <Address name="Panel" address={links.panel} />
                {links.drops && <Address name="Drops" address={links.drops} />}
              </div>
            )}
            {notice && <p role="status">{notice}</p>}
            {change.error && <p role="alert">{change.error.message}</p>}
          </section>
        </div>
      </div>
    </>
  );
}
