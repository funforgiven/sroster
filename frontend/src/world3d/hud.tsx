import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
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
import { isCaveRegion } from "./coordinates";
import { hudCopy, monsterRankCopy } from "./hud-copy";
import type {
  Actor3d,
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

function caveFloorNumber(zone: string | null | undefined): number | null {
  if (!zone) return null;
  const match = /\b([1-4])\s*F\b/i.exec(zone) ?? /\bB([1-4])\b/i.exec(zone);
  return match ? Number(match[1]) : 1;
}

function MiniRadarCanvas({ snapshot }: { snapshot: Scene3dSnapshot }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const size = 108;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    if (canvas.width !== size * dpr || canvas.height !== size * dpr) {
      canvas.width = size * dpr;
      canvas.height = size * dpr;
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const styles = getComputedStyle(canvas);
    const bg = styles.getPropertyValue("--sro-radar-bg").trim() || "rgb(18 22 28)";
    const grid = styles.getPropertyValue("--sro-radar-grid").trim() || "rgb(185 155 98 / 18%)";
    const colSelf = styles.getPropertyValue("--sro-radar-self").trim() || "rgb(140 242 121)";
    const colParty = styles.getPropertyValue("--sro-radar-party").trim() || "rgb(98 208 255)";
    const colMob = styles.getPropertyValue("--sro-radar-mob").trim() || "rgb(235 88 72)";
    const colNpc = styles.getPropertyValue("--sro-radar-npc").trim() || "rgb(245 208 92)";

    const half = size / 2;
    ctx.clearRect(0, 0, size, size);
    ctx.save();
    ctx.beginPath();
    ctx.arc(half, half, half - 1, 0, Math.PI * 2);
    ctx.clip();

    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, size, size);

    // Subtle Silkroad radar rings & crosshairs
    ctx.strokeStyle = grid;
    ctx.lineWidth = 1;
    for (const r of [18, 36]) {
      ctx.beginPath();
      ctx.arc(half, half, r, 0, Math.PI * 2);
      ctx.stroke();
    }
    ctx.beginPath();
    ctx.moveTo(half, 4);
    ctx.lineTo(half, size - 4);
    ctx.moveTo(4, half);
    ctx.lineTo(size - 4, half);
    ctx.stroke();

    const cx = snapshot.character.x ?? 0;
    const cy = snapshot.character.y ?? 0;
    const scale = 1.15; // ~45 world units radius fits inside 52px radar

    const drawDot = (wx: number, wy: number, color: string, radius: number) => {
      const dx = (wx - cx) * scale;
      const dy = -(wy - cy) * scale;
      if (Math.hypot(dx, dy) > half - 4) return;
      ctx.fillStyle = color;
      ctx.beginPath();
      ctx.arc(half + dx, half + dy, radius, 0, Math.PI * 2);
      ctx.fill();
    };

    for (const m of snapshot.monsters) drawDot(m.x, m.y, colMob, 2.2);
    for (const n of snapshot.npcs) drawDot(n.x, n.y, colNpc, 2.3);
    for (const p of snapshot.party) drawDot(p.x, p.y, colParty, 2.7);

    // Self heading arrow at center
    const heading = snapshot.character.heading ?? 0;
    ctx.save();
    ctx.translate(half, half);
    ctx.rotate(heading);
    ctx.fillStyle = colSelf;
    ctx.beginPath();
    ctx.moveTo(0, -5.5);
    ctx.lineTo(3.8, 4.2);
    ctx.lineTo(0, 2.0);
    ctx.lineTo(-3.8, 4.2);
    ctx.closePath();
    ctx.fill();
    ctx.restore();
    ctx.restore();
  }, [snapshot]);

  return <canvas ref={canvasRef} className="world3d-sro-radar-canvas" aria-hidden="true" />;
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
  onSelectEntity,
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
  onUiSkinsReady,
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
  onSelectEntity?: (entity: SelectedEntity3d) => void;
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
  onUiSkinsReady?: (ready: boolean) => void;
}) {
  const locale = useLocale();
  const t = useCopy(hudCopy);
  const rank = useCopy(monsterRankCopy);
  const formatNum = (value: number | null | undefined) =>
    typeof value === "number" && Number.isFinite(value) ? Math.round(value).toLocaleString(locale) : "—";
  const ch = snapshot.character;
  const buffs = ch.buffs ?? [];
  const [uiDefaults, setUiDefaults] = useState<CatalogDefaults3d["ui"] | null>(null);
  const [skins, setSkins] = useState<Record<string, string>>({});
  const [buffIconUrls, setBuffIconUrls] = useState<Record<number, string>>({});

  // Batch-load all native Silkroad HUD skins once per assetManager
  useEffect(() => {
    let alive = true;
    setUiDefaults(null);
    setSkins({});
    setBuffIconUrls({});
    if (!assetManager || assetManager.source === "procedural") {
      onUiSkinsReady?.(true);
      return;
    }
    onUiSkinsReady?.(false);
    void (async () => {
      const defs = await assetManager.loadDefaults();
      if (!alive) return;
      if (!defs?.ui) {
        onUiSkinsReady?.(true);
        return;
      }
      setUiDefaults(defs.ui);
      const ui = defs.ui;
      const needed: string[] = [
        ...Object.values(ui.hud ?? {}),
        ...Object.values(ui.party ?? {}),
        ...Object.values(ui.target ?? {}),
        ...Object.values(ui.underbar ?? {}),
        ...Object.values(ui.minimap ?? {}),
        ...Object.values(ui.portraits ?? {}),
        ...Object.values(ui.ranks ?? {}),
        ...Object.values(ui.gems ?? {}),
      ].filter((v): v is string => typeof v === "string");
      const resolved = await assetManager.ensureTexturesAvailable(needed);
      if (!alive) return;
      setSkins(resolved);
      onUiSkinsReady?.(true);
    })();
    return () => {
      alive = false;
    };
  }, [assetManager, onUiSkinsReady]);

  // Lazily resolve native 32x32 Silkroad skill icons for active buffs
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

  const skin = (key?: string | null) => (key ? skins[key] ?? null : null);

  const portraitUrlFor = (race?: string, gender?: string) => {
    if (!uiDefaults?.portraits) return null;
    const r = race === "european" ? "european" : "chinese";
    const g = gender === "female" ? "female" : "male";
    return skin(uiDefaults.portraits[`${r}_${g}`] ?? uiDefaults.portraits.chinese_male);
  };

  const selfPortrait = portraitUrlFor(ch.race, ch.gender);
  const pmiWindow = skin(uiDefaults?.hud?.window);
  const pmiHp = skin(uiDefaults?.hud?.hp);
  const pmiMp = skin(uiDefaults?.hud?.mp);
  const pmiOrb = skin(uiDefaults?.hud?.berserk_orb);
  const ptBox = skin(uiDefaults?.party?.box2 ?? uiDefaults?.party?.box);
  const ptFace = skin(uiDefaults?.party?.face);
  const ptHp = skin(uiDefaults?.party?.hp);
  const ptMp = skin(uiDefaults?.party?.mp);
  const twFrame = skin(uiDefaults?.target?.type2);
  const twHp = skin(uiDefaults?.target?.hp);
  const mmWindow = skin(uiDefaults?.minimap?.window);
  const mmFloor = skin(uiDefaults?.minimap?.dungeonfloor);
  const mmZoomIn = skin(uiDefaults?.minimap?.zoomin);
  const mmZoomOut = skin(uiDefaults?.minimap?.zoomout);
  const ubMain = skin(uiDefaults?.underbar?.mainbar2);
  const ubDecoL = skin(uiDefaults?.underbar?.deco_left);
  const ubDecoR = skin(uiDefaults?.underbar?.deco_right);
  const ubExp = skin(uiDefaults?.underbar?.exp_bar);
  const ubPet = skin(uiDefaults?.underbar?.pet);
  const ubInv = skin(uiDefaults?.underbar?.inventory);

  const hpPct = pct(ch.hp, ch.hp_max);
  const mpPct = pct(ch.mp, ch.mp_max);
  const xpPct =
    typeof ch.xp_percent === "number" && Number.isFinite(ch.xp_percent)
      ? Math.max(0, Math.min(100, ch.xp_percent))
      : typeof ch.xp === "number" && typeof ch.max_xp === "number" && ch.max_xp > 0
        ? Math.max(0, Math.min(100, (ch.xp / ch.max_xp) * 100))
        : 0;
  const berserkCount = Math.max(0, Math.min(5, Math.round(ch.berserk ?? 0)));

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

  const targetGemUrl = useMemo(() => {
    if (!activeTarget || !uiDefaults?.gems) return null;
    if (activeTarget.kind === "npc") return skin(uiDefaults.gems.npc);
    if (activeTarget.kind === "pet") return skin(uiDefaults.gems.animal);
    if (activeTarget.kind === "player" || activeTarget.kind === "party" || activeTarget.kind === "character") {
      return skin(uiDefaults.gems.player);
    }
    if (typeof activeTarget.level === "number" && typeof ch.level === "number") {
      const diff = activeTarget.level - ch.level;
      if (diff >= 6) return skin(uiDefaults.gems.strong2 ?? uiDefaults.gems.monster);
      if (diff >= 2) return skin(uiDefaults.gems.strong1 ?? uiDefaults.gems.monster);
      if (diff <= -6) return skin(uiDefaults.gems.weak2 ?? uiDefaults.gems.monster);
      if (diff <= -2) return skin(uiDefaults.gems.weak1 ?? uiDefaults.gems.monster);
    }
    return skin(uiDefaults.gems.monster);
  }, [activeTarget, uiDefaults, skins, ch.level]);

  const targetRankUrl = useMemo(() => {
    if (!activeTarget || activeTarget.kind !== "monster" || !uiDefaults?.ranks) return null;
    const r = (activeTarget.monster_rank ?? "normal").toLowerCase();
    if (r.includes("unique")) return skin(uiDefaults.ranks.unique);
    if (r.includes("titan")) return skin(uiDefaults.ranks.titan);
    if (r.includes("elite")) return skin(uiDefaults.ranks.elite);
    if (r.includes("giant")) return skin(uiDefaults.ranks.giant);
    if (r.includes("champion")) return skin(uiDefaults.ranks.champion);
    return skin(uiDefaults.ranks.normal);
  }, [activeTarget, uiDefaults, skins]);

  const xp = (xpPct / 100).toLocaleString(locale, {
    style: "percent", minimumFractionDigits: 2, maximumFractionDigits: 2,
  });
  const inCave = ch.region != null && isCaveRegion(ch.region);
  const floorNum = inCave ? caveFloorNumber(ch.zone) : null;

  function targetCaption(target: SelectedEntity3d) {
    const monsterRank = target.monster_rank;
    if (target.kind === "monster") {
      if (monsterRank && monsterRank !== "normal" && Object.hasOwn(monsterRankCopy, monsterRank)) {
        return rank(monsterRank as keyof typeof monsterRankCopy);
      }
      return t("normalMonster");
    }
    if (target.guild) return `<${target.guild}>`;
    if (target.appearance) return t(target.appearance === "real" ? "realGear" : "approximate");
    if (target.teleport?.destinations.length) {
      const count = target.teleport.destinations.length;
      return t(count === 1 ? "oneDestination" : "destinationCount", { count: formatNum(count) });
    }
    if (target.kind === "npc" && target.stall) return t("stall");
    if (target.kind === "drop" && target.pickup_available === false) return t("pickupUnavailable");
    if (target.kind === "pet" && target.pet_kind) return `${t("pet")} · ${target.pet_kind}`;
    return t(target.kind === "character" ? "self" : target.kind);
  }

  function selectPartyMember(member: Actor3d) {
    if (!onSelectEntity) return;
    onSelectEntity({
      id: `party:${member.character_id ?? member.uid ?? member.name}`,
      kind: "party",
      name: member.name,
      guild: member.guild,
      level: member.level,
      hp: member.hp,
      hp_max: member.hp_max,
      appearance: member.appearance,
    });
  }

  return (
    <div className="world3d-hud-layer">
      {/* Top Left: Native 1:1 Silkroad Player Mini Info + Buff Icons + Left Party Stack */}
      <div className="world3d-hud-tl">
        <div className="world3d-sro-tl-row">
          {settings.show_character_hud && (
            <section
              className={pmiWindow ? "world3d-sro-pmi" : "world3d-char-hud"}
              aria-label={t("characterStatus")}
            >
              {pmiWindow ? (
                <>
                  <img src={pmiWindow} alt="" className="world3d-sro-pmi-frame" aria-hidden="true" />
                  <div className="world3d-sro-pmi-portrait" aria-hidden="true">
                    {selfPortrait ? (
                      <img src={selfPortrait} alt="" />
                    ) : (
                      <User size={22} className="world3d-portrait-fallback" />
                    )}
                  </div>
                  <div className="world3d-sro-pmi-orbs" aria-label={t("berserkGauge", { count: formatNum(berserkCount) })}>
                    {[0, 1, 2, 3, 4].map((idx) => (
                      <span
                        key={idx}
                        className={`world3d-sro-orb world3d-sro-orb-${idx}`}
                        data-lit={idx < berserkCount || undefined}
                      >
                        {idx < berserkCount && pmiOrb && <img src={pmiOrb} alt="" aria-hidden="true" />}
                      </span>
                    ))}
                  </div>
                  <div className="world3d-sro-pmi-ident">
                    <strong className="world3d-sro-pmi-name">{ch.name}</strong>
                    {typeof ch.level === "number" && (
                      <span className="world3d-sro-pmi-lv">{t("level", { level: formatNum(ch.level) })}</span>
                    )}
                  </div>
                  <div className="world3d-sro-pmi-track world3d-sro-pmi-hp" data-kind="hp">
                    <span
                      className="world3d-sro-pmi-fill"
                      style={{
                        width: `${hpPct}%`,
                        backgroundImage: pmiHp ? `url("${pmiHp}")` : undefined,
                      }}
                      aria-hidden="true"
                    />
                    <span className="world3d-sro-pmi-num">
                      {formatNum(ch.hp)} / {formatNum(ch.hp_max)}
                    </span>
                  </div>
                  <div className="world3d-sro-pmi-track world3d-sro-pmi-mp" data-kind="mp">
                    <span
                      className="world3d-sro-pmi-fill"
                      style={{
                        width: `${mpPct}%`,
                        backgroundImage: pmiMp ? `url("${pmiMp}")` : undefined,
                      }}
                      aria-hidden="true"
                    />
                    <span className="world3d-sro-pmi-num">
                      {formatNum(ch.mp)} / {formatNum(ch.mp_max)}
                    </span>
                  </div>
                </>
              ) : (
                <div className="world3d-char-layout">
                  <div className="world3d-char-portrait" aria-hidden="true">
                    {selfPortrait ? (
                      <img src={selfPortrait} alt="" className="world3d-portrait-img" />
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
                        {typeof ch.level === "number" && (
                          <span className="world3d-char-level">{t("level", { level: formatNum(ch.level) })}</span>
                        )}
                      </div>
                    </div>
                    <div className="world3d-vital-bars">
                      <div className="world3d-vital-row">
                        <span className="world3d-vital-tag">{t("hp")}</span>
                        <div className="world3d-bar" data-kind="hp">
                          <span className="world3d-bar-fill" style={{ width: `${hpPct}%` }} aria-hidden="true" />
                          <span className="world3d-bar-text">{formatNum(ch.hp)} / {formatNum(ch.hp_max)}</span>
                        </div>
                      </div>
                      <div className="world3d-vital-row">
                        <span className="world3d-vital-tag">{t("mp")}</span>
                        <div className="world3d-bar" data-kind="mp">
                          <span className="world3d-bar-fill" style={{ width: `${mpPct}%` }} aria-hidden="true" />
                          <span className="world3d-bar-text">{formatNum(ch.mp)} / {formatNum(ch.mp_max)}</span>
                        </div>
                      </div>
                    </div>
                  </div>
                </div>
              )}
            </section>
          )}

          {settings.show_buffs && buffs.length > 0 && (
            <ul className="world3d-buffs world3d-sro-buffs" aria-label={t("buffs")}>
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
        </div>

        {/* Left-Side Native Silkroad Party Member Stack */}
        {settings.show_character_hud && snapshot.party.length > 0 && (
          <ul className="world3d-sro-party" aria-label={t("partyMembers")}>
            {snapshot.party.slice(0, 7).map((member) => {
              const pHp = member.hp != null && member.hp_max ? pct(member.hp, member.hp_max) : 100;
              const pMp = member.mp != null && member.mp_max ? pct(member.mp, member.mp_max) : 100;
              const faceUrl = portraitUrlFor(member.race, member.gender);
              return (
                <li key={member.character_id ?? member.uid ?? member.name} className="world3d-sro-party-row">
                  <button
                    type="button"
                    className="world3d-sro-party-btn"
                    onClick={() => selectPartyMember(member)}
                  >
                    <span className="world3d-sro-party-face" aria-hidden="true">
                      {ptFace && <img src={ptFace} alt="" className="world3d-sro-party-face-bg" />}
                      <span className="world3d-sro-party-face-clip">
                        {faceUrl ? <img src={faceUrl} alt="" /> : <User size={14} />}
                      </span>
                    </span>
                    <span className="world3d-sro-party-info">
                      <span className="world3d-sro-party-name">{member.name}</span>
                      <span
                        className="world3d-sro-party-bars"
                        style={ptBox ? { backgroundImage: `url("${ptBox}")` } : undefined}
                      >
                        <span className="world3d-sro-party-track" data-kind="hp">
                          <span
                            className="world3d-sro-party-fill"
                            style={{ width: `${pHp}%`, backgroundImage: ptHp ? `url("${ptHp}")` : undefined }}
                          />
                        </span>
                        <span className="world3d-sro-party-track" data-kind="mp">
                          <span
                            className="world3d-sro-party-fill"
                            style={{ width: `${pMp}%`, backgroundImage: ptMp ? `url("${ptMp}")` : undefined }}
                          />
                        </span>
                      </span>
                    </span>
                  </button>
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

      {/* Top Center: Native 1:1 Silkroad Target Window (tw_type2.ddj) */}
      {settings.show_selected_target && activeTarget && (
        <section
          className={twFrame ? "world3d-sro-target" : "world3d-target-hud"}
          aria-label={t("selectedTarget")}
        >
          {twFrame ? (
            <div className="world3d-sro-target-box">
              <img src={twFrame} alt="" className="world3d-sro-target-frame" aria-hidden="true" />
              {targetGemUrl && (
                <img src={targetGemUrl} alt="" className="world3d-sro-target-gem" aria-hidden="true" />
              )}
              <strong className="world3d-sro-target-name" title={activeTarget.name}>
                {activeTarget.name}
              </strong>
              {selected && (
                <button
                  type="button"
                  className="world3d-sro-target-close"
                  aria-label={t("clearTarget")}
                  onClick={onClearSelected}
                >
                  <X size={11} />
                </button>
              )}
              <div className="world3d-sro-target-hp-track">
                <span
                  className="world3d-sro-target-hp-fill"
                  style={{
                    width:
                      typeof activeTarget.hp_max === "number" && activeTarget.hp_max > 0
                        ? `${pct(activeTarget.hp, activeTarget.hp_max)}%`
                        : "100%",
                    backgroundImage: twHp ? `url("${twHp}")` : undefined,
                  }}
                />
              </div>
              <div className="world3d-sro-target-meta">
                {typeof activeTarget.level === "number" && (
                  <span className="world3d-sro-target-lv">{t("level", { level: formatNum(activeTarget.level) })}</span>
                )}
                {targetRankUrl && (
                  <img src={targetRankUrl} alt="" className="world3d-sro-target-rank" aria-hidden="true" />
                )}
                <span className="world3d-sro-target-kind">{targetCaption(activeTarget)}</span>
              </div>
            </div>
          ) : (
            <>
              <div className="world3d-target-head">
                <div className="world3d-target-title">
                  <strong>{activeTarget.name}</strong>
                  <span className="world3d-target-sub">{targetCaption(activeTarget)}</span>
                </div>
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
            </>
          )}

          {activeTarget.kind === "npc" && (
            <p className="world3d-sro-target-extra">{t("npcHelp")}</p>
          )}

          {activeTarget.kind === "teleport" && activeTarget.teleport && (
            <div className="world3d-sro-target-extra world3d-teleport-box">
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

      {/* Top Right: Compact Silkroad Viewer Controls + Native 1:1 Minimap Compass (mm_window.ddj) */}
      <div className="world3d-hud-tr">
        <div className="world3d-toolbar" role="toolbar" aria-label={t("controls")}>
          {!mmWindow && (
            <>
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
            </>
          )}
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

        {mmWindow && settings.show_character_hud && (
          <section className="world3d-sro-minimap" aria-label={t("minimap")}>
            <div className="world3d-sro-radar-wrap">
              <MiniRadarCanvas snapshot={snapshot} />
            </div>
            <img src={mmWindow} alt="" className="world3d-sro-mm-frame" aria-hidden="true" />
            <span className="world3d-sro-mm-zone" title={ch.zone ?? ""}>
              {ch.zone ?? (ch.region != null ? t("region", { id: String(ch.region) }) : "")}
            </span>
            <span className="world3d-sro-mm-coords">
              X:{formatNum(ch.x)} Y:{formatNum(ch.y)}
            </span>
            {floorNum != null && (
              <span
                className="world3d-sro-mm-floor"
                style={mmFloor ? { backgroundImage: `url("${mmFloor}")` } : undefined}
              >
                {t("floorTag", { floor: String(floorNum) })}
              </span>
            )}
            <button
              type="button"
              className="world3d-sro-mm-zoomin"
              aria-label={t("zoomIn")}
              title={t("zoomInHint")}
              onClick={onZoomIn}
            >
              {mmZoomIn ? <img src={mmZoomIn} alt="" aria-hidden="true" /> : <ZoomIn size={12} />}
            </button>
            <button
              type="button"
              className="world3d-sro-mm-zoomout"
              aria-label={t("zoomOut")}
              title={t("zoomOutHint")}
              onClick={onZoomOut}
            >
              {mmZoomOut ? <img src={mmZoomOut} alt="" aria-hidden="true" /> : <ZoomOut size={12} />}
            </button>
          </section>
        )}
      </div>

      {/* Bottom Stack: Status Toast & Native 1:1 Silkroad Underbar + 10-Segment EXP Gauge */}
      <div className="world3d-hud-bottom">
        {statusMessage && (
          <div className="world3d-status-toast" role="status" data-tone={statusMessage.tone}>
            {statusMessage.text}
          </div>
        )}

        {settings.show_experience_bar && (
          ubMain ? (
            <div className="world3d-sro-underbar-wrap" aria-label={t("experience", { percent: xp })}>
              {ubDecoL && <img src={ubDecoL} alt="" className="world3d-sro-ub-deco world3d-sro-ub-deco-l" aria-hidden="true" />}
              <div className="world3d-sro-underbar">
                <img src={ubMain} alt="" className="world3d-sro-ub-bg" aria-hidden="true" />
                <div className="world3d-sro-ub-stats">
                  <span className="world3d-sro-ub-sp">
                    <span>{t("skillPoint")}</span>
                    <strong>{formatNum(ch.sp)}</strong>
                  </span>
                  <span className="world3d-sro-ub-lv">
                    <strong>{t("level", { level: formatNum(ch.level) })}</strong>
                    <span>{t("experienceShort", { percent: xp })}</span>
                  </span>
                </div>
                <button
                  type="button"
                  className="world3d-sro-ub-pet"
                  aria-label={t("petInventory")}
                  title={t("petShortcut")}
                  onClick={onTogglePet}
                >
                  {ubPet && <img src={ubPet} alt="" aria-hidden="true" />}
                </button>
                <div className="world3d-sro-ub-slots" aria-hidden="true">
                  {Array.from({ length: 10 }, (_, idx) => {
                    const buff = buffs[idx];
                    const iconUrl = buff && typeof buff.id === "number" ? buffIconUrls[buff.id] ?? null : null;
                    return (
                      <span key={idx} className="world3d-sro-ub-slot">
                        {iconUrl && <img src={iconUrl} alt="" />}
                      </span>
                    );
                  })}
                </div>
                <div className="world3d-sro-ub-actions">
                  <button
                    type="button"
                    className="world3d-sro-ub-btn"
                    aria-label={t("inventoryShortcut")}
                    title={t("inventoryShortcut")}
                    onClick={onToggleInventory}
                  >
                    {ubInv ? <img src={ubInv} alt="" aria-hidden="true" /> : <Backpack size={14} />}
                  </button>
                  <button
                    type="button"
                    className="world3d-sro-ub-btn"
                    aria-label={t("effectsSettings")}
                    title={t("effectsDisplay")}
                    onClick={onToggleSettings}
                  >
                    <SlidersHorizontal size={13} />
                  </button>
                </div>
                <div className="world3d-sro-ub-exp" aria-hidden="true">
                  {Array.from({ length: 10 }, (_, idx) => {
                    const fill = Math.max(0, Math.min(100, (xpPct - idx * 10) * 10));
                    return (
                      <span key={idx} className="world3d-sro-ub-exp-seg">
                        <span
                          className="world3d-sro-ub-exp-fill"
                          style={{
                            width: `${fill}%`,
                            backgroundImage: ubExp ? `url("${ubExp}")` : undefined,
                          }}
                        />
                      </span>
                    );
                  })}
                </div>
              </div>
              {ubDecoR && <img src={ubDecoR} alt="" className="world3d-sro-ub-deco world3d-sro-ub-deco-r" aria-hidden="true" />}
            </div>
          ) : (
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
          )
        )}
      </div>
    </div>
  );
}
