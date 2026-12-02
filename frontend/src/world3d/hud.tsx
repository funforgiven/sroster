import { useEffect, useState, type ReactNode } from "react";
import { Link } from "@tanstack/react-router";
import {
  ArrowLeft,
  Backpack,
  Expand,
  ExternalLink,
  Maximize2,
  Minimize2,
  PawPrint,
  Shrink,
  SlidersHorizontal,
  Sparkles,
  User,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { Button } from "../components/ui/button";
import { useCopy, useLocale, type Locale } from "../lib/locale";
import type { World3dAssetManager } from "./asset-manager";
import { hudCopy, monsterRankCopy } from "./hud-copy";
import type {
  CatalogDefaults3d,
  Scene3dSnapshot,
  SelectedEntity3d,
  Teleport3d,
  TeleportLink3d,
  Viewer3dSettings,
} from "./types";

function pct(value: number | null | undefined, max: number | null | undefined): number {
  if (typeof value !== "number" || typeof max !== "number" || max <= 0) return 0;
  return Math.max(0, Math.min(100, (value / max) * 100));
}

function formatDuration(seconds: number | null | undefined, locale: Locale): string | null {
  if (typeof seconds !== "number" || !Number.isFinite(seconds) || seconds <= 0) return null;
  const s = Math.ceil(seconds);
  const unit = s >= 3600 ? "hour" : s >= 60 ? "minute" : "second";
  const count = s >= 3600 ? Math.floor(s / 3600) : s >= 60 ? Math.floor(s / 60) : s;
  return count.toLocaleString(locale, { style: "unit", unit, unitDisplay: "narrow" });
}

export function World3dHud({
  snapshot,
  settings,
  assetManager,
  fps,
  selected,
  inventoryOpen,
  petOpen,
  settingsOpen,
  expanded,
  fullscreen,
  detached,
  locked,
  actionBusy,
  statusMessage,
  sessionDismissedTips,
  onClearSelected,
  onZoomIn,
  onZoomOut,
  onToggleInventory,
  onTogglePet,
  onToggleExpand,
  onToggleFullscreen,
  onToggleSettings,
  onOpenDetached,
  onUseTeleport,
  onDismissTip,
}: {
  snapshot: Scene3dSnapshot;
  settings: Viewer3dSettings;
  assetManager?: World3dAssetManager | null;
  fps: number;
  selected: SelectedEntity3d | null;
  inventoryOpen: boolean;
  petOpen: boolean;
  settingsOpen: boolean;
  expanded: boolean;
  fullscreen: boolean;
  detached: boolean;
  locked: boolean;
  actionBusy: boolean;
  statusMessage: { tone: "info" | "ok" | "warn" | "danger"; text: ReactNode } | null;
  sessionDismissedTips: { controls: boolean; appearance: boolean };
  onClearSelected: () => void;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onToggleInventory: () => void;
  onTogglePet: () => void;
  onToggleExpand: () => void;
  onToggleFullscreen: () => void;
  onToggleSettings: () => void;
  onOpenDetached: () => void;
  onUseTeleport: (teleport: Teleport3d, destination: TeleportLink3d) => void;
  onDismissTip: (tip: "controls" | "appearance", permanent: boolean) => void;
}) {
  const locale = useLocale();
  const t = useCopy(hudCopy);
  const rank = useCopy(monsterRankCopy);
  const formatNum = (value: number | null | undefined) =>
    typeof value === "number" && Number.isFinite(value) ? Math.round(value).toLocaleString(locale) : "—";
  const ch = snapshot.character;
  const buffs = ch.buffs ?? [];
  const [uiDefaults, setUiDefaults] = useState<CatalogDefaults3d["ui"] | null>(null);
  const [portraitUrl, setPortraitUrl] = useState<string | null>(null);
  const [rankUrls, setRankUrls] = useState<Record<string, string>>({});
  const [buffIconUrls, setBuffIconUrls] = useState<Record<number, string>>({});

  // Resolve native Silkroad character portrait & target window rank/gem icons
  useEffect(() => {
    let alive = true;
    setUiDefaults(null);
    setPortraitUrl(null);
    setRankUrls({});
    setBuffIconUrls({});
    if (!assetManager || assetManager.source === "procedural") return;
    void assetManager.loadDefaults().then((defs) => {
      if (!alive || !defs?.ui) return;
      setUiDefaults(defs.ui);
    });
    return () => {
      alive = false;
    };
  }, [assetManager]);

  useEffect(() => {
    let alive = true;
    if (!assetManager || !uiDefaults?.portraits) return;
    const race = ch.race === "european" ? "european" : "chinese";
    const gender = ch.gender === "female" ? "female" : "male";
    const key = uiDefaults.portraits[`${race}_${gender}`] ?? uiDefaults.portraits.chinese_male;
    if (!key) return;
    void assetManager.ensureTextureAvailable(key).then((url) => {
      if (alive && url) setPortraitUrl(url);
    });
    return () => {
      alive = false;
    };
  }, [assetManager, uiDefaults, ch.race, ch.gender]);

  // Lazily resolve native 28x28 Silkroad skill icons for active buffs
  const buffIdsKey = buffs.map((b) => b.id ?? 0).filter((id) => id > 0).join(",");
  useEffect(() => {
    let alive = true;
    if (!assetManager || assetManager.source === "procedural" || !buffIdsKey) return;
    const ids = buffIdsKey.split(",").map(Number);
    for (const sid of ids) {
      if (buffIconUrls[sid]) continue;
      void assetManager.loadSkillCatalog(sid).then((skill) => {
        if (!alive || !skill?.icon) return;
        void assetManager.ensureTextureAvailable(skill.icon).then((url) => {
          if (!alive || !url) return;
          setBuffIconUrls((prev) => (prev[sid] === url ? prev : { ...prev, [sid]: url }));
        });
      });
    }
    return () => {
      alive = false;
    };
  }, [assetManager, buffIdsKey, buffIconUrls]);

  const hpPct = pct(ch.hp, ch.hp_max);
  const mpPct = pct(ch.mp, ch.mp_max);
  const xpPct =
    typeof ch.xp_percent === "number" && Number.isFinite(ch.xp_percent)
      ? Math.max(0, Math.min(100, ch.xp_percent))
      : typeof ch.xp === "number" && typeof ch.max_xp === "number" && ch.max_xp > 0
        ? Math.max(0, Math.min(100, (ch.xp / ch.max_xp) * 100))
        : 0;

  const activeTarget: SelectedEntity3d | null =
    selected ??
    (snapshot.target
      ? {
          id: `live-target:${snapshot.target.uid ?? snapshot.target.name}`,
          kind: snapshot.target.kind === "npc" ? "npc" : snapshot.target.kind === "player" ? "player" : "monster",
          monster_rank: snapshot.target.kind !== "npc" && snapshot.target.kind !== "player" ? snapshot.target.kind : null,
          name: snapshot.target.name,
          level: snapshot.target.level,
          hp: snapshot.target.hp,
          hp_max: snapshot.target.hp_max,
        }
      : null);

  // Resolve target window native rank/gem icon when a target is active
  const targetIconKey = (() => {
    if (!activeTarget || !uiDefaults) return null;
    if (activeTarget.kind === "monster") {
      const r = (activeTarget.monster_rank ?? "normal").toLowerCase();
      if (r.includes("unique")) return uiDefaults.ranks?.unique ?? null;
      if (r.includes("titan")) return uiDefaults.ranks?.titan ?? null;
      if (r.includes("elite")) return uiDefaults.ranks?.elite ?? null;
      if (r.includes("giant")) return uiDefaults.ranks?.giant ?? null;
      if (r.includes("champion")) return uiDefaults.ranks?.champion ?? null;
      return uiDefaults.ranks?.normal ?? null;
    }
    if (activeTarget.kind === "npc") return uiDefaults.gems?.npc ?? null;
    if (activeTarget.kind === "pet") return uiDefaults.gems?.animal ?? null;
    if (activeTarget.kind === "player" || activeTarget.kind === "party" || activeTarget.kind === "character") {
      return uiDefaults.gems?.player ?? null;
    }
    return null;
  })();

  useEffect(() => {
    let alive = true;
    if (!assetManager || !targetIconKey || rankUrls[targetIconKey]) return;
    void assetManager.ensureTextureAvailable(targetIconKey).then((url) => {
      if (!alive || !url) return;
      setRankUrls((prev) => (prev[targetIconKey] === url ? prev : { ...prev, [targetIconKey]: url }));
    });
    return () => {
      alive = false;
    };
  }, [assetManager, targetIconKey, rankUrls]);

  const targetIconUrl = targetIconKey ? rankUrls[targetIconKey] ?? null : null;

  const showControlsTip = !settings.dismissed_tips.controls && !sessionDismissedTips.controls;
  const showAppearanceTip = !settings.dismissed_tips.appearance && !sessionDismissedTips.appearance;

  const statusTone = !ch.online ? "warn" : ch.dead ? "danger" : ch.botting ? "ok" : "primary";
  const statusLabel = t(!ch.online ? "offline" : ch.dead ? "dead" : ch.botting ? "botting" : "manual");
  const xp = (xpPct / 100).toLocaleString(locale, {
    style: "percent", minimumFractionDigits: 2, maximumFractionDigits: 2,
  });

  function targetCaption(target: SelectedEntity3d) {
    if (typeof target.level === "number") return t("level", { level: formatNum(target.level) });
    if (target.guild) return `<${target.guild}>`;
    if (target.appearance) return t(target.appearance === "real" ? "realGear" : "approximate");
    if (target.teleport?.destinations.length) {
      const count = target.teleport.destinations.length;
      return t(count === 1 ? "oneDestination" : "destinationCount", { count: formatNum(count) });
    }
    if (target.kind === "npc" && target.stall) return t("stall");
    if (target.kind === "drop" && target.pickup_available === false) return t("pickupUnavailable");
    if (target.kind === "pet" && target.pet_kind) return `${t("pet")} · ${target.pet_kind}`;
    const monsterRank = target.monster_rank;
    if (monsterRank && monsterRank !== "normal") {
      return Object.hasOwn(monsterRankCopy, monsterRank) ? rank(monsterRank as keyof typeof monsterRankCopy) : monsterRank;
    }
    return t(target.kind === "character" ? "self" : target.kind);
  }

  return (
    <div className="world3d-hud-layer">
      {/* Top Left: Character Vitals, Buff Icons & FPS */}
      <div className="world3d-hud-tl">
        {settings.show_character_hud && (
          <section className="world3d-char-hud" aria-label={t("characterStatus")}>
            <div className="world3d-char-layout">
              <div className="world3d-char-portrait" aria-hidden="true">
                {portraitUrl ? (
                  <img src={portraitUrl} alt="" className="world3d-portrait-img" />
                ) : (
                  <User size={22} className="world3d-portrait-fallback" />
                )}
                {typeof ch.level === "number" && (
                  <span className="world3d-portrait-level">{formatNum(ch.level)}</span>
                )}
              </div>
              <div className="world3d-char-main">
                <div className="world3d-char-head">
                  <div className="world3d-char-identity">
                    <strong className="world3d-char-name">{ch.name}</strong>
                    {typeof ch.level === "number" && <span className="world3d-char-level">{t("level", { level: formatNum(ch.level) })}</span>}
                  </div>
                  <span className="badge" data-tone={statusTone} data-dot>
                    {statusLabel}
                  </span>
                </div>
                <div className="world3d-vital-bars">
                  <div className="world3d-vital-row">
                    <span className="world3d-vital-tag">{t("hp")}</span>
                    <div className="world3d-bar" data-kind="hp">
                      <span className="world3d-bar-fill" style={{ width: `${hpPct}%` }} aria-hidden="true" />
                      <span className="world3d-bar-text">
                        {formatNum(ch.hp)} / {formatNum(ch.hp_max)}
                      </span>
                    </div>
                  </div>
                  <div className="world3d-vital-row">
                    <span className="world3d-vital-tag">{t("mp")}</span>
                    <div className="world3d-bar" data-kind="mp">
                      <span className="world3d-bar-fill" style={{ width: `${mpPct}%` }} aria-hidden="true" />
                      <span className="world3d-bar-text">
                        {formatNum(ch.mp)} / {formatNum(ch.mp_max)}
                      </span>
                    </div>
                  </div>
                </div>
              </div>
            </div>
          </section>
        )}

        {settings.show_buffs && buffs.length > 0 && (
          <ul className="world3d-buffs" aria-label={t("buffs")}>
            {buffs.map((buff, idx) => {
              const rem = formatDuration(buff.remaining_seconds, locale);
              const iconUrl = typeof buff.id === "number" ? buffIconUrls[buff.id] ?? null : null;
              const titleText = rem ? `${buff.name} (${rem})` : buff.name;
              return iconUrl ? (
                <li
                  key={`${buff.id ?? buff.name}-${idx}`}
                  className="world3d-buff-icon-slot"
                  data-element={buff.element ?? "generic"}
                  title={titleText}
                  aria-label={titleText}
                >
                  <img src={iconUrl} alt={buff.name} className="world3d-buff-img" />
                  {rem && <small className="world3d-buff-timer">{rem}</small>}
                </li>
              ) : (
                <li
                  key={`${buff.id ?? buff.name}-${idx}`}
                  className="world3d-buff-chip"
                  data-element={buff.element ?? "generic"}
                  title={titleText}
                >
                  <Sparkles size={11} aria-hidden="true" />
                  <span>{buff.name}</span>
                  {rem && <small>{rem}</small>}
                </li>
              );
            })}
          </ul>
        )}

        {settings.show_fps && (
          <output className="world3d-fps-badge" aria-label={t("fpsLabel")}>
            {t("fps", { count: formatNum(fps) })}
          </output>
        )}
      </div>

      {/* Top Center: Selected Target & Teleport Picker */}
      {settings.show_selected_target && activeTarget && (
        <section className="world3d-target-hud" aria-label={t("selectedTarget")}>
          <div className="world3d-target-head">
            <div className="world3d-target-title">
              {targetIconUrl && (
                <img src={targetIconUrl} alt="" className="world3d-target-icon" aria-hidden="true" />
              )}
              <strong>{activeTarget.name}</strong>
              <span className="world3d-target-sub">
                {targetCaption(activeTarget)}
              </span>
            </div>
            <div className="world3d-target-badges">
              {activeTarget.appearance === "approximate" && (
                <span className="badge" data-tone="warn">{t("approximate")}</span>
              )}
              {(activeTarget.kind === "npc" || activeTarget.stall) && (
                <span className="badge">{t("viewOnly")}</span>
              )}
              {selected && (
                <button
                  type="button"
                  className="world3d-icon-btn"
                  aria-label={t("clearTarget")}
                  onClick={onClearSelected}
                >
                  <X size={13} />
                </button>
              )}
            </div>
          </div>

          {typeof activeTarget.hp_max === "number" && activeTarget.hp_max > 0 && (
            <div className="world3d-bar" data-kind="hp">
              <span
                className="world3d-bar-fill"
                style={{ width: `${pct(activeTarget.hp, activeTarget.hp_max)}%` }}
                aria-hidden="true"
              />
              <span className="world3d-bar-text">
                {formatNum(activeTarget.hp)} / {formatNum(activeTarget.hp_max)}
              </span>
            </div>
          )}

          {activeTarget.kind === "npc" && (
            <p className="world3d-target-note">
              {t("npcHelp")}
            </p>
          )}

          {activeTarget.kind === "teleport" && activeTarget.teleport && (
            <div className="world3d-teleport-box">
              {activeTarget.teleport.destinations.length === 0 ? (
                <p className="world3d-target-note">{t("noDestinations")}</p>
              ) : (
                <>
                  <div className="world3d-teleport-list" role="group" aria-label={t("destinations")}>
                    {activeTarget.teleport.destinations.map((dest) => (
                      <Button
                        key={dest.id}
                        type="button"
                        size="sm"
                        variant="outline"
                        disabled={!snapshot.capabilities.can_teleport || locked || actionBusy}
                        onClick={() => onUseTeleport(activeTarget.teleport!, dest)}
                      >
                        {dest.name}
                        {typeof dest.gold === "number" && dest.gold > 0 ? ` (${t("gold", { count: formatNum(dest.gold) })})` : ""}
                      </Button>
                    ))}
                  </div>
                  {(!snapshot.capabilities.can_teleport || locked) && (
                    <p className="world3d-target-note">
                      {t(locked ? "unlockTeleport" : snapshot.access === "read" ? "teleportAccess" : "teleportUnavailable")}
                    </p>
                  )}
                </>
              )}
            </div>
          )}
        </section>
      )}

      {/* Top Right: 3D Toolbar */}
      <div className="world3d-toolbar" role="toolbar" aria-label={t("controls")}>
        <button
          type="button"
          className="world3d-tool-btn"
          aria-label={t("zoomIn")}
          title={t("zoomInHint")}
          onClick={onZoomIn}
        >
          <ZoomIn size={15} />
        </button>
        <button
          type="button"
          className="world3d-tool-btn"
          aria-label={t("zoomOut")}
          title={t("zoomOutHint")}
          onClick={onZoomOut}
        >
          <ZoomOut size={15} />
        </button>
        <button
          type="button"
          className="world3d-tool-btn"
          aria-label={t("inventoryShortcut")}
          aria-pressed={inventoryOpen}
          data-active={inventoryOpen || undefined}
          title={t("inventoryShortcut")}
          onClick={onToggleInventory}
        >
          <Backpack size={15} />
        </button>
        <button
          type="button"
          className="world3d-tool-btn"
          aria-label={t("petInventory")}
          aria-pressed={petOpen}
          data-active={petOpen || undefined}
          title={t(snapshot.capabilities.has_pet_bag ? "petShortcut" : "petUnavailable")}
          onClick={onTogglePet}
        >
          <PawPrint size={15} />
        </button>
        {!detached && (
          <button
            type="button"
            className="world3d-tool-btn"
            aria-label={t(expanded ? "backIntoPage" : "expandOverPage")}
            aria-pressed={expanded}
            data-active={expanded || undefined}
            title={t(expanded ? "backIntoPage" : "expandOverPage")}
            onClick={onToggleExpand}
          >
            {expanded ? <Shrink size={15} /> : <Expand size={15} />}
          </button>
        )}
        <button
          type="button"
          className="world3d-tool-btn"
          aria-label={t(fullscreen ? "exitFullscreen" : "fullscreen")}
          aria-pressed={fullscreen}
          data-active={fullscreen || undefined}
          title={t(fullscreen ? "exitFullscreen" : "fullscreen")}
          onClick={onToggleFullscreen}
        >
          {fullscreen ? <Minimize2 size={15} /> : <Maximize2 size={15} />}
        </button>
        <button
          type="button"
          className="world3d-tool-btn world3d-tool-btn-label"
          aria-label={t("effectsSettings")}
          aria-pressed={settingsOpen}
          data-active={settingsOpen || undefined}
          title={t("effectsDisplay")}
          onClick={onToggleSettings}
        >
          <SlidersHorizontal size={14} />
          <span>{t("effects")}</span>
        </button>
        {detached ? (
          <Link
            to="/characters/$id"
            params={{ id: String(ch.id) }}
            search={{ panel: "map" }}
            className="world3d-tool-btn world3d-tool-btn-label"
            title={t("returnCharacter")}
          >
            <ArrowLeft size={14} />
            <span>{t("character")}</span>
          </Link>
        ) : (
          <button
            type="button"
            className="world3d-tool-btn"
            aria-label={t("openWindow")}
            title={t("openWindow")}
            onClick={onOpenDetached}
          >
            <ExternalLink size={15} />
          </button>
        )}
      </div>

      {/* Bottom Stack: Tips, Status Feedback, EXP Bar & Coordinate Strip */}
      <div className="world3d-hud-bottom">
        {statusMessage && (
          <div className="world3d-status-toast" role="status" data-tone={statusMessage.tone}>
            {statusMessage.text}
          </div>
        )}

        {(showControlsTip || showAppearanceTip) && (
          <div className="world3d-tips-stack">
            {showControlsTip && (
              <div className="world3d-tip-banner" role="note">
                <span>
                  {t("controlTip")}
                </span>
                <div className="world3d-tip-actions">
                  <button
                    type="button"
                    className="world3d-tip-link"
                    onClick={() => onDismissTip("controls", true)}
                  >
                    {t("dontShow")}
                  </button>
                  <button
                    type="button"
                    className="world3d-icon-btn"
                    aria-label={t("dismissControl")}
                    onClick={() => onDismissTip("controls", false)}
                  >
                    <X size={13} />
                  </button>
                </div>
              </div>
            )}
            {showAppearanceTip && (
              <div className="world3d-tip-banner" role="note">
                <span>
                  {t("appearanceTip")}
                </span>
                <div className="world3d-tip-actions">
                  <button
                    type="button"
                    className="world3d-tip-link"
                    onClick={() => onDismissTip("appearance", true)}
                  >
                    {t("dontShow")}
                  </button>
                  <button
                    type="button"
                    className="world3d-icon-btn"
                    aria-label={t("dismissAppearance")}
                    onClick={() => onDismissTip("appearance", false)}
                  >
                    <X size={13} />
                  </button>
                </div>
              </div>
            )}
          </div>
        )}

        {settings.show_experience_bar && (
          <div className="world3d-exp-bar" aria-label={t("experience", { percent: xp })}>
            <div className="world3d-exp-segments" aria-hidden="true">
              {Array.from({ length: 10 }, (_, idx) => {
                const segStart = idx * 10;
                const fill = Math.max(0, Math.min(100, (xpPct - segStart) * 10));
                return (
                  <span key={idx} className="world3d-exp-seg">
                    <span className="world3d-exp-seg-fill" style={{ width: `${fill}%` }} />
                  </span>
                );
              })}
            </div>
            <span className="world3d-exp-label">{t("experienceShort", { percent: xp })}</span>
          </div>
        )}

        <div className="world3d-coord-strip">
          <span>
            {t("dragZoom")} · X {formatNum(ch.x)} · Y {formatNum(ch.y)}
            {ch.zone ? ` · ${ch.zone}` : ch.region != null ? ` · ${t("region", { id: String(ch.region) })}` : null}
          </span>
          <span className="world3d-asset-pill">
            {t(snapshot.assets.source === "configured" ? "clientAssets" :
              snapshot.assets.source === "publisher" ? "publisherAssets" : "procedural")}
          </span>
        </div>
      </div>
    </div>
  );
}
