import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { equipmentStatCopy, formattedEquipmentInstance, type EquipmentRanges, type EquipmentRolls } from "./lib/equipment-stats";
import { inventoryCopy } from "./lib/inventory-copy";
import { LocaleContext, useBrowserLocale, useCopy, useLocale } from "./lib/locale";
import { overlayCopy } from "./lib/overlay-copy";
import { publicOptions, publicRead, usePublicToken } from "./lib/public";
import { shellCopy } from "./lib/shell-copy";
import { RequestErrorText } from "./request-error-text";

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
type Change =
  | { kind: "save"; settings: Settings }
  | { kind: "links" | "revoke" | "session" };

interface Panel {
  name: string;
  sample?: boolean;
  alias_number?: number;
  sample_slot?: 1 | 2;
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
    alias_number?: number;
    item: string | null;
    at: number;
    rare: boolean;
    icon?: string;
    blue_options?: number;
    sample?: boolean;
    sample_kind?: "rare_drop" | "blue_drop";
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
const corners = ["top_left", "top_right", "bottom_left", "bottom_right"] as const;
const fields = ["hide_names", "panels", "level_xp", "hp_mp", "job", "session_totals", "drops", "split"] as const;

function Meter({
  kind,
  value,
  max,
}: {
  kind: "hp" | "mp" | "exp" | "jobExp";
  value?: number;
  max?: number;
}) {
  const locale = useLocale();
  const t = useCopy(overlayCopy);
  if (value == null) return null;
  const label = t(kind);
  return (
    <div className={`stream-meter ${kind}`}>
      <span>{label}</span>
      {max != null && max > 0 && (
        <progress aria-label={label} value={value} max={max} />
      )}
      <span>
        {value.toLocaleString(locale)}
        {max != null && " / " + max.toLocaleString(locale)}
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
  const t = useCopy(overlayCopy);
  const stat = useCopy(equipmentStatCopy);
  const itemText = useCopy(inventoryCopy);
  const count = (value: number) => ({ count: value.toLocaleString(locale) });
  const signed = (value: number) => ({ count: value.toLocaleString(locale, { signDisplay: "exceptZero" }) });
  function panelName(panel: Panel) {
    if (panel.alias_number != null) return t(panel.sample ? "sampleAlias" : "characterAlias", count(panel.alias_number));
    if (panel.sample_slot != null) return t(panel.sample_slot === 1 ? "sampleBlade" : "sampleBard");
    return panel.name;
  }
  return (
    <div
      className={`stream-stage ${frame.corner} ${frame.theme}`}
      style={{ zoom: frame.scale / 100 }}
      aria-label={t("content")}
    >
      {frame.panels.map((c, i) => {
        const gold = c.session?.adjusted_gold_change ?? c.session?.carried_gold_change;
        return (
          <article className="stream-card" key={i}>
            <div className="stream-title">
              <strong>{panelName(c)}</strong>
              {c.level !== undefined && <span>{t("lv", count(c.level))}</span>}
            </div>
            <Meter kind="hp" value={c.hp} max={c.hp_max} />
            <Meter kind="mp" value={c.mp} max={c.mp_max} />
            <Meter kind="exp" value={c.xp} max={c.max_xp} />
            {(c.job_level != null || c.job_name) && (
              <p>
                {c.job_name ? c.sample ? t("sampleTrader") : c.job_name : t("profession")}
                {c.job_level != null && <> · {t("lv", count(c.job_level))}</>}
              </p>
            )}
            <Meter kind="jobExp" value={c.job_xp} max={c.job_max_xp} />
            {c.session && (
              <div className="stream-totals">
                {c.session.xp_change != null && (
                  <span>{t("experience", signed(c.session.xp_change))}</span>
                )}
                {c.session.kills != null && <span>{t(c.session.kills === 1 ? "kill" : "kills", count(c.session.kills))}</span>}
                <span>{t(c.session.drops === 1 ? "drop" : "dropCount", count(c.session.drops))}</span>
                <span>{t(c.session.deaths === 1 ? "death" : "deaths", count(c.session.deaths))}</span>
                {gold != null && <span>{t("gold", signed(gold))}</span>}
              </div>
            )}
          </article>
        );
      })}
      {frame.drops.map((d, i) => {
        const sample = d.sample ? d.sample_kind : undefined;
        const item = sample ? t(sample === "rare_drop" ? "sampleRareItem" : "sampleBlueItem")
          : d.item ?? t(d.rare ? "rareDrop" : "itemDrop");
        const name = sample ? t("sampleCharacter") : d.alias_number != null ? t("characterAlias", count(d.alias_number)) : d.name;
        const attributes = sample === "blue_drop" ? [t("sampleStrength"), t("sampleIntelligence")] : d.attributes;
        return (
          <article
            className={"stream-card stream-drop" + (d.rare ? " rare" : "")}
            key={i}
          >
            <div className="stream-drop-detail">
              <div className="stream-drop-item">
                {d.icon && <DropIcon icon={d.icon} token={token} />}
                <strong>{item}</strong>
              </div>
              {d.seal_grade && <div className="stream-drop-options">{d.seal_grade}</div>}
              {d.stat_rolls && <ul className="m-0 flex list-none flex-wrap gap-x-3 p-0" aria-label={itemText(d.stat_values ? "equipmentValues" : "rolledStats")}>
                {formattedEquipmentInstance(d.stat_rolls, d.stat_values, locale).map(({ key, value }) =>
                  <li key={key}>{stat(key)} · {value}</li>)}
              </ul>}
              {d.blue_options != null && d.blue_options > 0 && (
                <div className="stream-drop-options">{t("blueCount", count(d.blue_options))}</div>
              )}
              {!!attributes?.length && (
                <ul className="item-blue-attributes">
                  {attributes.map((attribute, index) => <li key={index}>{attribute}</li>)}
                </ul>
              )}
            </div>
            <span>{name}</span>
          </article>
        );
      })}
    </div>
  );
}
export function StreamSource() {
  const locale = useBrowserLocale();
  return <LocaleContext.Provider value={locale}><StreamContent /></LocaleContext.Provider>;
}

const streamKey = (token: string) => ["public-stream", token] as const;

function useStreamConnection(token: string) {
  const client = useQueryClient();
  const [liveToken, setLiveToken] = useState("");
  useEffect(() => {
    if (!token) return;
    const query = { queryKey: streamKey(token), exact: true };
    const endpoint = new URL("/api/public/stream/live", location.href);
    endpoint.protocol = location.protocol === "https:" ? "wss:" : "ws:";
    let active: WebSocket | undefined;
    let retry: ReturnType<typeof setTimeout>;
    let delay = 1000;
    let lastSignal = 0;

    function connect() {
      let socket: WebSocket;
      try { socket = new WebSocket(endpoint); } catch { return; }
      active = socket;
      lastSignal = Date.now();
      socket.onopen = () => {
        if (active === socket) socket.send(JSON.stringify({ token }));
      };
      socket.onmessage = ({ data }) => {
        if (active !== socket) return;
        let message: { type: "frame"; data: Frame } | { type: "heartbeat" };
        try { message = JSON.parse(data); } catch { return; }
        if (message?.type === "heartbeat") {
          lastSignal = Date.now();
          return;
        }
        if (message?.type !== "frame" || !Array.isArray(message.data?.panels) || !Array.isArray(message.data?.drops)) return;
        lastSignal = Date.now();
        delay = 1000;
        void client.cancelQueries(query);
        client.setQueryData(query.queryKey, message.data);
        setLiveToken(token);
      };
      socket.onclose = ({ code }) => {
        if (active !== socket) return;
        active = undefined;
        setLiveToken("");
        if (code === 1008) {
          void client.resetQueries(query);
          return;
        }
        void client.invalidateQueries(query);
        retry = setTimeout(connect, delay);
        delay = Math.min(delay * 2, 15_000);
      };
    }

    connect();
    const watchdog = setInterval(() => {
      if (active && Date.now() - lastSignal > 35_000) active.close();
    }, 5000);
    return () => {
      clearTimeout(retry);
      clearInterval(watchdog);
      const socket = active;
      active = undefined;
      socket?.close();
      setLiveToken("");
    };
  }, [client, token]);
  return token !== "" && liveToken === token;
}

function StreamContent() {
  const locale = useLocale();
  const t = useCopy(overlayCopy);
  const token = usePublicToken();
  const live = useStreamConnection(token);
  const result = useQuery({
    queryKey: streamKey(token),
    enabled: !!token && !live,
    retry: false,
    gcTime: 0,
    refetchInterval: live ? false : ({ state }) => refreshAfter(state.data, 3000),
    refetchIntervalInBackground: true,
    queryFn: ({ signal }) => publicRead<Frame>("/api/public/stream", token, signal),
  });
  return (
    <div className="stream-page" lang={locale}>
      {!token || result.isError ? (
        <p className="sr-only" role="status">
          {t("unavailable")}
        </p>
      ) : result.data ? (
        <Output frame={result.data} token={token} />
      ) : (
        <p className="sr-only" role="status">
          {t("loading")}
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
  const t = useCopy(overlayCopy);
  const shell = useCopy(shellCopy);
  const locale = useLocale();
  return (
    <form
      className="panel overlay-form"
      onSubmit={(e) => {
        e.preventDefault();
        save(d);
      }}
    >
      <fieldset>
        <legend>{t("characters")}</legend>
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
          <p>{t("noCharacters")}</p>
        )}
      </fieldset>
      <fieldset>
        <legend>{t("display")}</legend>
        {fields.map((key) => (
          <label key={key}>
            <input
              type="checkbox"
              checked={d[key]}
              onChange={(e) => set({ ...d, [key]: e.target.checked })}
            />
            {t(key)}
          </label>
        ))}
        <label>
          {t("corner")}{" "}
          <select
            value={d.corner}
            onChange={(e) => set({ ...d, corner: e.target.value })}
          >
            {corners.map((id) => (
              <option key={id} value={id}>
                {t(id)}
              </option>
            ))}
          </select>
        </label>
        <label>
          {shell("theme")}
          <select
            value={d.theme}
            onChange={(e) =>
              set({ ...d, theme: e.target.value as Settings["theme"] })
            }
          >
            <option value="dark">{shell("dark")}</option>
            <option value="light">{shell("light")}</option>
          </select>
        </label>
        <label>
          {t("size")}
          <select
            value={d.scale}
            onChange={(e) => set({ ...d, scale: Number(e.target.value) })}
          >
            {[75, 100, 125, 150].map((n) => (
              <option key={n} value={n}>
                {(n / 100).toLocaleString(locale, { style: "percent" })}
              </option>
            ))}
          </select>
        </label>
        {d.drops && (
          <>
            <label>
              {t("whichDrops")}
              <select
                value={d.drop_filter}
                onChange={(e) => set({ ...d, drop_filter: e.target.value as Settings["drop_filter"] })}
              >
                <option value="all">{t("all")}</option>
                <option value="rare">{t("rare")}</option>
                <option value="rare_and_blue">{t("rare_and_blue")}</option>
              </select>
            </label>
            {d.drop_filter === "rare_and_blue" && (
              <p className="muted">{t("blueAvailability")}</p>
            )}
            <label>
              {t("dropDisplay")}
              <select
                value={d.keep_drops ? "keep" : "timed"}
                onChange={(e) =>
                  set({ ...d, keep_drops: e.target.value === "keep" })
                }
              >
                <option value="timed">{t("timed")}</option>
                <option value="keep">{t("keep")}</option>
              </select>
            </label>
            {!d.keep_drops && (
              <label>
                {t("duration")}
                <select
                  value={d.drop_seconds}
                  onChange={(e) =>
                    set({ ...d, drop_seconds: Number(e.target.value) })
                  }
                >
                  {[5, 8, 12, 15, 20].map((n) => (
                    <option key={n} value={n}>
                      {t("seconds", { count: n.toLocaleString(locale) })}
                    </option>
                  ))}
                </select>
              </label>
            )}
          </>
        )}
      </fieldset>
      <Button type="submit" disabled={pending}>
        {t("saveOverlay")}
      </Button>
    </form>
  );
}
function Address({ kind, address }: { kind: "panel" | "drops"; address: string }) {
  const t = useCopy(overlayCopy);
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
        {t(kind === "panel" ? "openPanel" : "openDrops")}
      </a>
      <Button variant="outline" onClick={copy}>
        {t(kind === "panel" ? "copyPanel" : "copyDrops")}
      </Button>
      {copied && <span role="status">{t("copied")}</span>}
      {fallback && (
        <input
          aria-label={t(kind === "panel" ? "panelAddress" : "dropsAddress")}
          value={address}
          readOnly
          onFocus={(e) => e.currentTarget.select()}
        />
      )}
    </div>
  );
}
export function Overlay({ csrf }: { csrf: string }) {
  const t = useCopy(overlayCopy);
  const [links, showLinks] = useState<SourceLinks | null>(null);
  const [notice, setNotice] = useState<Change["kind"]>();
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
      return action.kind;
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
  if (state.isError) return <p role="alert"><RequestErrorText error={state.error} /></p>;
  if (!state.data) return <p role="status">{t("loadingSettings")}</p>;
  const s = state.data;
  return (
    <>
      <div className="page-header">
        <div>
          <h1>{t("title")}</h1>
          <p>{t("intro")}</p>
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
            <h2>{t("preview")}</h2>
            <div className="actions">
              <Button
                variant="outline"
                size="sm"
                disabled={sample.isPending}
                onClick={() => sample.mutate("characters")}
              >
                {t("sampleCharacters")}
              </Button>
              <Button
                variant="outline"
                size="sm"
                disabled={sample.isPending}
                onClick={() => sample.mutate("rare_drop")}
              >
                {t("testRare")}
              </Button>
              <Button
                variant="outline"
                size="sm"
                disabled={sample.isPending || s.settings.drop_filter === "rare"}
                onClick={() => sample.mutate("blue_drop")}
              >
                {t("testBlue")}
              </Button>
            </div>
            {sample.error && <p role="alert"><RequestErrorText error={sample.error} /></p>}
            {preview.isError ? (
              <p role="alert"><RequestErrorText error={preview.error} /></p>
            ) : preview.data ? (
              <div className="preview-surface">
                {!preview.data.panels.length && !preview.data.drops.length && (
                  <p>{t("waiting")}</p>
                )}
                <Output frame={preview.data} />
              </div>
            ) : (
              <p>{t("loadingPreview")}</p>
            )}
          </section>
          <section className="panel">
            <h2>{t("sources")}</h2>
            <p>{t("sourceHelp")}</p>
            <div className="actions">
              <Button
                disabled={!s.settings.characters.length || change.isPending}
                onClick={() => change.mutate({ kind: "links" })}
              >
                {t(s.active ? "rotate" : "issue")}
              </Button>
              {s.active && (
                <Button
                  variant="outline"
                  disabled={change.isPending}
                  onClick={() => change.mutate({ kind: "revoke" })}
                >
                  {t("revokeAddresses")}
                </Button>
              )}
              {s.revision > 0 && (
                <Button
                  variant="outline"
                  disabled={change.isPending}
                  onClick={() => change.mutate({ kind: "session" })}
                >
                  {t("resetTotals")}
                </Button>
              )}
            </div>
            {s.active && links && (
              <div key={links.panel}>
                <Address kind="panel" address={links.panel} />
                {links.drops && <Address kind="drops" address={links.drops} />}
              </div>
            )}
            {notice && <p role="status">{t(notice)}</p>}
            {change.error && <p role="alert"><RequestErrorText error={change.error} /></p>}
          </section>
        </div>
      </div>
    </>
  );
}
