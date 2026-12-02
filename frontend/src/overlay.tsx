import { useId, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowDown, ArrowUp } from "lucide-react";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { equipmentStatCopy, formattedEquipmentInstance, type EquipmentRanges, type EquipmentRolls } from "./lib/equipment-stats";
import { inventoryCopy } from "./lib/inventory-copy";
import { useItemArtUrl } from "./lib/item-art";
import { useLiveView } from "./lib/live-views";
import { LocaleContext, useBrowserLocale, useCopy, useLocale } from "./lib/locale";
import { overlayCopy } from "./lib/overlay-copy";
import {
  isCurrentOverlaySource,
  moveOverlayCharacter,
  overlayDurations,
  reviewOverlayDraft,
  type OverlayDraft,
  type OverlaySettings as Settings,
} from "./lib/overlay-settings";
import { usePublicToken, usePublicView } from "./lib/public";
import { useSession } from "./lib/session";
import { shellCopy } from "./lib/shell-copy";
import { RequestErrorText } from "./request-error-text";
import { GroupedCharacterChoices } from "./roster-character-choices";

interface OverlayState {
  revision: number;
  active: boolean;
  source_version?: string | null;
  session_at: number | null;
  settings: Settings;
  characters: { id: number; name: string; server: string }[];
}
interface SourceLinks {
  revision: number;
  source_version?: string;
  panel: string;
  drops: string | null;
}
type Change =
  | { kind: "save"; revision: number; settings: Settings }
  | { kind: "links" | "revoke" | "session"; revision: number };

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
  const path = token ? "/api/public/stream/icons/" : "/api/overlay/preview/icons/";
  const url = useItemArtUrl(path + encodeURIComponent(icon), token);
  return url ? <img src={url} alt="" width="24" height="24" /> : null;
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

const streamKey = "public-stream";
function validOverlay(frame: Frame) {
  return Array.isArray(frame?.panels) && Array.isArray(frame.drops);
}

function StreamContent() {
  const locale = useLocale();
  const t = useCopy(overlayCopy);
  const token = usePublicToken();
  const result = usePublicView(token, streamKey, "/api/public/stream", validOverlay, (data) => refreshAfter(data, 3000));
  return (
    <div className="stream-page" lang={locale}>
      {!token || result.data === null || result.isError ? (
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
  saved,
  error,
}: {
  state: OverlayState;
  save: (settings: Settings, revision: number, onSaved: () => void) => void;
  pending: boolean;
  saved: boolean;
  error: Error | null;
}) {
  const [draft, setDraft] = useState<OverlayDraft | null>(null);
  const d = draft?.settings ?? state.settings;
  const stale = draft !== null && draft.revision !== state.revision;
  function set(settings: Settings) {
    setDraft((previous) => ({
      revision: previous?.revision ?? state.revision,
      base: previous?.base ?? state.settings,
      settings,
    }));
  }
  const t = useCopy(overlayCopy);
  const shell = useCopy(shellCopy);
  const locale = useLocale();
  const orderHeading = useId();
  const byId = new Map(state.characters.map((character) => [character.id, character]));
  const order = d.characters.flatMap((id) => {
    const character = byId.get(id);
    return character ? [character] : [];
  });
  const orderedIds = order.map(({ id }) => id);
  return (
    <form
      className="panel overlay-form"
      aria-label={t("title")}
      tabIndex={-1}
      onSubmit={(e) => {
        e.preventDefault();
        if (draft && !stale && !pending) {
          save(draft.settings, draft.revision, () => setDraft(null));
        }
      }}
    >
      <fieldset disabled={pending}>
        <legend>{t("characters")}</legend>
        {state.characters.length ? (
          <GroupedCharacterChoices characters={state.characters} render={(c) => (
            <label className="checkbox-option" key={c.id}>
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
              <span>{c.name} <small>{c.server}</small></span>
            </label>
          )} />
        ) : (
          <p>{t("noCharacters")}</p>
        )}
        {order.length > 0 && <div className="stack">
          <h3 id={orderHeading} className="card-label">{t("characterOrder")}</h3>
          <ol className="divided-list" aria-labelledby={orderHeading}>
            {order.map(({ id, name, server }, index) => (
              <li key={id} className="row">
                <span className="min-w-0 [overflow-wrap:anywhere]">
                  {name} <small>{server}</small>
                </span>
                <div className="actions">
                  <Button type="button" variant="outline" size="icon-sm" disabled={index === 0}
                    aria-label={t("moveCharacterUp", { name, server })}
                    onClick={() => set({ ...d, characters: moveOverlayCharacter(orderedIds, id, -1) })}>
                    <ArrowUp aria-hidden="true" />
                  </Button>
                  <Button type="button" variant="outline" size="icon-sm" disabled={index === order.length - 1}
                    aria-label={t("moveCharacterDown", { name, server })}
                    onClick={() => set({ ...d, characters: moveOverlayCharacter(orderedIds, id, 1) })}>
                    <ArrowDown aria-hidden="true" />
                  </Button>
                </div>
              </li>
            ))}
          </ol>
        </div>}
      </fieldset>
      <fieldset disabled={pending}>
        <legend>{t("display")}</legend>
        <div className="overlay-checkboxes">
          {fields.map((key) => (
            <label className="checkbox-option" key={key}>
              <input
                type="checkbox"
                checked={d[key]}
                onChange={(e) => set({ ...d, [key]: e.target.checked })}
              />
              {t(key)}
            </label>
          ))}
        </div>
        <div className="overlay-selects">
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
                    {overlayDurations(d.drop_seconds, state.settings.drop_seconds).map((n) => (
                      <option key={n} value={n}>
                        {t("seconds", { count: n.toLocaleString(locale) })}
                      </option>
                    ))}
                  </select>
                </label>
              )}
              {d.drop_filter === "rare_and_blue" && (
                <p className="muted">{t("blueAvailability")}</p>
              )}
            </>
          )}
        </div>
      </fieldset>
      {stale && <p role="status">{t("changedElsewhere")}</p>}
      <div className="actions">
        <Button type="submit" disabled={!draft || stale || pending}>{t("saveOverlay")}</Button>
        {draft && stale && (
          <>
            <Button
              type="button"
              variant="outline"
              disabled={pending}
              onClick={(event) => {
                event.currentTarget.form?.focus();
                setDraft(reviewOverlayDraft(draft, state));
              }}
            >
              {t("reviewLatest")}
            </Button>
            <Button
              type="button"
              variant="outline"
              disabled={pending}
              onClick={(event) => {
                event.currentTarget.form?.focus();
                setDraft(null);
              }}
            >
              {t("discardDraft")}
            </Button>
          </>
        )}
      </div>
      {saved && !draft && <p role="status">{t("save")}</p>}
      {error && !stale && <p role="alert"><RequestErrorText error={error} /></p>}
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
function SourceAddresses({ links }: { links: SourceLinks }) {
  const t = useCopy(overlayCopy);
  const id = useId();
  const [revealed, setRevealed] = useState(false);
  return <div className="stack">
    <div className="actions">
      <Button type="button" variant="outline" aria-expanded={revealed} aria-controls={id}
        onClick={() => setRevealed(!revealed)}>{t(revealed ? "hideAddresses" : "showAddresses")}</Button>
    </div>
    <div id={id} hidden={!revealed}>
      {revealed && <>
        <Address kind="panel" address={links.panel} />
        {links.drops && <Address kind="drops" address={links.drops} />}
      </>}
    </div>
  </div>;
}

export function Overlay({ csrf }: { csrf: string }) {
  const t = useCopy(overlayCopy);
  const [links, showLinks] = useState<SourceLinks | null>(null);
  const [notice, setNotice] = useState<Change["kind"]>();
  const client = useQueryClient();
  const scope = useSession().data?.cache_scope ?? null;
  const settingsKey = ["overlay", scope];
  const previewKey = ["overlay-preview", scope];
  const settingsLive = useLiveView({ topic: "overlay_settings" }, settingsKey, scope !== null);
  const previewLive = useLiveView({ topic: "overlay_preview" }, previewKey, scope !== null);
  const state = useQuery({
    queryKey: settingsKey,
    enabled: scope !== null,
    queryFn: ({ signal }) => api<OverlayState>("/api/overlay", { signal, cacheScope: scope }),
    refetchInterval: settingsLive ? false : 10000,
    refetchOnWindowFocus: !settingsLive,
  });
  const preview = useQuery({
    queryKey: previewKey,
    enabled: scope !== null,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<Frame>("/api/overlay/preview", { signal, cacheScope: scope }),
    refetchInterval: previewLive ? false : ({ state }) => refreshAfter(state.data, 5000),
    refetchOnWindowFocus: !previewLive,
  });
  const sample = useMutation({
    mutationFn: (kind: "characters" | "rare_drop" | "blue_drop") =>
      post("/api/overlay/preview/samples", csrf, { kind }, { cacheScope: scope }),
    onSuccess: () => {
      if (!previewLive) return client.invalidateQueries({ queryKey: previewKey });
    },
  });
  const change = useMutation({
    onMutate: () => setNotice(undefined),
    mutationFn: async (action: Change) => {
      const { revision } = action;
      if (action.kind === "save") {
        await api("/api/overlay", {
          cacheScope: scope,
          method: "PUT",
          headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
          body: JSON.stringify({ revision, settings: action.settings }),
        });
      } else if (action.kind === "links") {
        showLinks(
          await post<SourceLinks>("/api/overlay/links", csrf, { revision }, { cacheScope: scope }),
        );
      } else {
        await post("/api/overlay/" + action.kind, csrf, { revision }, { cacheScope: scope });
        if (action.kind === "revoke") showLinks(null);
      }
      return action.kind;
    },
    onSuccess: async (msg) => {
      setNotice(msg);
      await Promise.all([
        client.invalidateQueries({ queryKey: settingsKey }),
        !previewLive && client.invalidateQueries({ queryKey: previewKey }),
      ]);
    },
    onError: () => client.invalidateQueries({ queryKey: settingsKey }),
  });
  if (state.isError && !state.data) return <p role="alert"><RequestErrorText error={state.error} /></p>;
  if (!state.data) return <p role="status">{t("loadingSettings")}</p>;
  const s = state.data;
  const visibleLinks = links && isCurrentOverlaySource(links, s) ? links : null;
  return (
    <>
      <div className="page-header">
        <div>
          <h1>{t("title")}</h1>
          <p>{t("intro")}</p>
        </div>
      </div>
      {state.isRefetchError && <p role="alert"><RequestErrorText error={state.error} /></p>}
      <div className="columns overlay-workspace">
        <SettingsForm
          state={s}
          pending={change.isPending}
          saved={notice === "save"}
          error={change.variables?.kind === "save" ? change.error : null}
          save={(settings, revision, onSuccess) =>
            change.mutate({ kind: "save", settings, revision }, { onSuccess })}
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
                onClick={() => change.mutate({ kind: "links", revision: s.revision })}
              >
                {t(s.active ? "rotate" : "issue")}
              </Button>
              {s.active && (
                <Button
                  variant="outline"
                  disabled={change.isPending}
                  onClick={() => change.mutate({ kind: "revoke", revision: s.revision })}
                >
                  {t("revokeAddresses")}
                </Button>
              )}
              {s.revision > 0 && (
                <Button
                  variant="outline"
                  disabled={change.isPending}
                  onClick={() => change.mutate({ kind: "session", revision: s.revision })}
                >
                  {t("resetTotals")}
                </Button>
              )}
            </div>
            {visibleLinks && <SourceAddresses key={visibleLinks.source_version ?? visibleLinks.revision} links={visibleLinks} />}
            {links && s.revision >= links.revision && !visibleLinks && (
              <p role="status">{t("addressesInactive")}</p>
            )}
            {notice && notice !== "save" && <p role="status">{t(notice)}</p>}
            {change.error && change.variables?.kind !== "save" && (
              <p role="alert"><RequestErrorText error={change.error} /></p>
            )}
          </section>
        </div>
      </div>
    </>
  );
}
