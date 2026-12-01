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
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { Button } from "../components/ui/button";
import type {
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

function formatNum(value: number | null | undefined): string {
  return typeof value === "number" && Number.isFinite(value) ? Math.round(value).toLocaleString() : "—";
}

function formatDuration(seconds: number | null | undefined): string | null {
  if (typeof seconds !== "number" || !Number.isFinite(seconds) || seconds <= 0) return null;
  const s = Math.ceil(seconds);
  if (s >= 3600) return `${Math.floor(s / 3600)}h`;
  if (s >= 60) return `${Math.floor(s / 60)}m`;
  return `${s}s`;
}

export function World3dHud({
  snapshot,
  settings,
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
  statusMessage: { tone: "info" | "ok" | "warn" | "danger"; text: string } | null;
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
  const ch = snapshot.character;
  const buffs = ch.buffs ?? [];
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
          kind: snapshot.target.kind === "monster" ? "monster" : "player",
          name: snapshot.target.name,
          level: snapshot.target.level,
          hp: snapshot.target.hp,
          hp_max: snapshot.target.hp_max,
          subtitle: snapshot.target.kind,
        }
      : null);

  const showControlsTip = !settings.dismissed_tips.controls && !sessionDismissedTips.controls;
  const showAppearanceTip = !settings.dismissed_tips.appearance && !sessionDismissedTips.appearance;

  const statusTone = !ch.online ? "warn" : ch.dead ? "danger" : ch.botting ? "ok" : "primary";
  const statusLabel = !ch.online ? "Offline" : ch.dead ? "Dead" : ch.botting ? "Botting" : "Manual";

  return (
    <div className="world3d-hud-layer">
      {/* Top Left: Character Vitals, Buff Icons & FPS */}
      <div className="world3d-hud-tl">
        {settings.show_character_hud && (
          <section className="world3d-char-hud" aria-label="Character status">
            <div className="world3d-char-head">
              <div className="world3d-char-identity">
                <strong className="world3d-char-name">{ch.name}</strong>
                {typeof ch.level === "number" && <span className="world3d-char-level">Lv {ch.level}</span>}
              </div>
              <span className="badge" data-tone={statusTone} data-dot>
                {statusLabel}
              </span>
            </div>
            <div className="world3d-vital-bars">
              <div className="world3d-vital-row">
                <span className="world3d-vital-tag">HP</span>
                <div className="world3d-bar" data-kind="hp">
                  <span className="world3d-bar-fill" style={{ width: `${hpPct}%` }} aria-hidden="true" />
                  <span className="world3d-bar-text">
                    {formatNum(ch.hp)} / {formatNum(ch.hp_max)}
                  </span>
                </div>
              </div>
              <div className="world3d-vital-row">
                <span className="world3d-vital-tag">MP</span>
                <div className="world3d-bar" data-kind="mp">
                  <span className="world3d-bar-fill" style={{ width: `${mpPct}%` }} aria-hidden="true" />
                  <span className="world3d-bar-text">
                    {formatNum(ch.mp)} / {formatNum(ch.mp_max)}
                  </span>
                </div>
              </div>
            </div>
          </section>
        )}

        {settings.show_buffs && buffs.length > 0 && (
          <ul className="world3d-buffs" aria-label="Active buffs">
            {buffs.map((buff, idx) => {
              const rem = formatDuration(buff.remaining_seconds);
              return (
                <li
                  key={`${buff.id ?? buff.name}-${idx}`}
                  className="world3d-buff-chip"
                  data-element={buff.element ?? "generic"}
                  title={rem ? `${buff.name} (${rem})` : buff.name}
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
          <output className="world3d-fps-badge" aria-label="Frames per second">
            {fps} FPS
          </output>
        )}
      </div>

      {/* Top Center: Selected Target & Teleport Picker */}
      {settings.show_selected_target && activeTarget && (
        <section className="world3d-target-hud" aria-label="Selected target">
          <div className="world3d-target-head">
            <div>
              <strong>{activeTarget.name}</strong>
              <span className="world3d-target-sub">
                {typeof activeTarget.level === "number" ? `Lv ${activeTarget.level}` : activeTarget.subtitle ?? activeTarget.kind}
              </span>
            </div>
            <div className="world3d-target-badges">
              {activeTarget.appearance === "approximate" && (
                <span className="badge" data-tone="warn">Approximate gear</span>
              )}
              {(activeTarget.kind === "npc" || activeTarget.stall) && (
                <span className="badge">View only</span>
              )}
              {selected && (
                <button
                  type="button"
                  className="world3d-icon-btn"
                  aria-label="Clear target"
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
              NPC and stall interactions are not supported in the 3D viewer.
            </p>
          )}

          {activeTarget.kind === "teleport" && activeTarget.teleport && (
            <div className="world3d-teleport-box">
              {activeTarget.teleport.destinations.length === 0 ? (
                <p className="world3d-target-note">No teleport destinations reported for this gate.</p>
              ) : (
                <>
                  <div className="world3d-teleport-list" role="group" aria-label="Teleport destinations">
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
                        {typeof dest.gold === "number" && dest.gold > 0 ? ` (${dest.gold.toLocaleString()}g)` : ""}
                      </Button>
                    ))}
                  </div>
                  {(!snapshot.capabilities.can_teleport || locked) && (
                    <p className="world3d-target-note">
                      {locked
                        ? "Unlock your PIN to use teleports."
                        : snapshot.access === "read"
                          ? "Gameplay access is required to use teleports."
                          : "Teleport control is unavailable for this character."}
                    </p>
                  )}
                </>
              )}
            </div>
          )}
        </section>
      )}

      {/* Top Right: 3D Toolbar */}
      <div className="world3d-toolbar" role="toolbar" aria-label="3D viewer controls">
        <button
          type="button"
          className="world3d-tool-btn"
          aria-label="Zoom in"
          title="Zoom in (+)"
          onClick={onZoomIn}
        >
          <ZoomIn size={15} />
        </button>
        <button
          type="button"
          className="world3d-tool-btn"
          aria-label="Zoom out"
          title="Zoom out (−)"
          onClick={onZoomOut}
        >
          <ZoomOut size={15} />
        </button>
        <button
          type="button"
          className="world3d-tool-btn"
          aria-label="Character inventory (I)"
          aria-pressed={inventoryOpen}
          data-active={inventoryOpen || undefined}
          title="Character inventory (I)"
          onClick={onToggleInventory}
        >
          <Backpack size={15} />
        </button>
        <button
          type="button"
          className="world3d-tool-btn"
          aria-label="Pet inventory"
          aria-pressed={petOpen}
          data-active={petOpen || undefined}
          title={snapshot.capabilities.has_pet_bag ? "Pet inventory (P)" : "Pet inventory (no summoned bag)"}
          onClick={onTogglePet}
        >
          <PawPrint size={15} />
        </button>
        {!detached && (
          <button
            type="button"
            className="world3d-tool-btn"
            aria-label={expanded ? "Back into page" : "Expand over page"}
            aria-pressed={expanded}
            data-active={expanded || undefined}
            title={expanded ? "Back into page" : "Expand over page"}
            onClick={onToggleExpand}
          >
            {expanded ? <Shrink size={15} /> : <Expand size={15} />}
          </button>
        )}
        <button
          type="button"
          className="world3d-tool-btn"
          aria-label={fullscreen ? "Exit full screen" : "Full screen"}
          aria-pressed={fullscreen}
          data-active={fullscreen || undefined}
          title={fullscreen ? "Exit full screen" : "Full screen"}
          onClick={onToggleFullscreen}
        >
          {fullscreen ? <Minimize2 size={15} /> : <Maximize2 size={15} />}
        </button>
        <button
          type="button"
          className="world3d-tool-btn world3d-tool-btn-label"
          aria-label="Effects settings"
          aria-pressed={settingsOpen}
          data-active={settingsOpen || undefined}
          title="Effects and display settings"
          onClick={onToggleSettings}
        >
          <SlidersHorizontal size={14} />
          <span>Effects</span>
        </button>
        {detached ? (
          <Link
            to="/characters/$id"
            params={{ id: String(ch.id) }}
            search={{ panel: "map" }}
            className="world3d-tool-btn world3d-tool-btn-label"
            title="Return to character Map & 3D"
          >
            <ArrowLeft size={14} />
            <span>Character</span>
          </Link>
        ) : (
          <button
            type="button"
            className="world3d-tool-btn"
            aria-label="Open in its own window"
            title="Open in its own window"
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
                  Drag to turn, scroll to zoom. Click ground to walk when the bot is stopped, or click a glowing teleport gate to travel.
                </span>
                <div className="world3d-tip-actions">
                  <button
                    type="button"
                    className="world3d-tip-link"
                    onClick={() => onDismissTip("controls", true)}
                  >
                    Don&apos;t show again
                  </button>
                  <button
                    type="button"
                    className="world3d-icon-btn"
                    aria-label="Dismiss controls tip"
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
                  Nearby unshared players use approximate appearance from race and skill. NPCs and stalls are view-only, and the 3D scene is silent.
                </span>
                <div className="world3d-tip-actions">
                  <button
                    type="button"
                    className="world3d-tip-link"
                    onClick={() => onDismissTip("appearance", true)}
                  >
                    Don&apos;t show again
                  </button>
                  <button
                    type="button"
                    className="world3d-icon-btn"
                    aria-label="Dismiss appearance notice"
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
          <div className="world3d-exp-bar" aria-label={`Experience ${xpPct.toFixed(2)}%`}>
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
            <span className="world3d-exp-label">EXP {xpPct.toFixed(2)}%</span>
          </div>
        )}

        <div className="world3d-coord-strip">
          <span>
            Drag to turn, scroll to zoom · {Math.round(ch.x)}, {Math.round(ch.y)}
            {ch.zone ? ` · ${ch.zone}` : ` · Region ${ch.region}`}
          </span>
          <span className="world3d-asset-pill">
            {snapshot.assets.source === "configured"
              ? "Client assets"
              : snapshot.assets.source === "publisher"
                ? "phBot assets"
                : "Procedural terrain"}
          </span>
        </div>
      </div>
    </div>
  );
}
