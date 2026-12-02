import * as THREE from "three";
import type { NameplateTarget } from "./actors";
import type { FloatingDamage3d } from "./effects";
import type { Viewer3dSettings } from "./types";

export interface HitcountSprites {
  digits: (HTMLImageElement | null)[];
  enemy: (HTMLImageElement | null)[];
  critical: HTMLImageElement | null;
  blocking: HTMLImageElement | null;
}

const projected = new THREE.Vector3();

export function shouldShowNameplate(target: NameplateTarget, settings: Viewer3dSettings): boolean {
  switch (target.kind) {
    case "own":
      return settings.show_own_name;
    case "other":
      return settings.show_other_name;
    case "monster":
      return settings.show_monster_name;
    case "npc":
      return settings.show_npc_name;
    case "teleport":
      return true;
    case "pet":
      return settings.show_own_name || settings.show_other_name;
    case "drop":
      return true;
  }
}

function drawSilkroadText(
  ctx: CanvasRenderingContext2D,
  text: string,
  x: number,
  y: number,
  fillColor: string,
) {
  // Crisp 1px Silkroad DirectX9 drop shadow (clean readability without thick cartoon stroke)
  ctx.fillStyle = "rgba(0, 0, 0, 0.92)";
  ctx.fillText(text, x + 1, y + 1);
  ctx.fillText(text, x - 0.6, y);
  ctx.fillText(text, x + 0.6, y);
  ctx.fillText(text, x, y - 0.6);
  ctx.fillStyle = fillColor;
  ctx.fillText(text, x, y);
}

function renderFloatingDamages(
  ctx: CanvasRenderingContext2D,
  camera: THREE.Camera,
  width: number,
  height: number,
  damages: FloatingDamage3d[],
  sprites?: HitcountSprites | null,
) {
  if (!damages.length) return;
  for (const dmg of damages) {
    projected.copy(dmg.worldPos).project(camera);
    if (projected.z < -1 || projected.z > 1) continue;
    const sx = Math.round((projected.x * 0.5 + 0.5) * width);
    const sy = Math.round((-projected.y * 0.5 + 0.5) * height);
    if (sx < -80 || sx > width + 80 || sy < -60 || sy > height + 60) continue;

    const alpha = dmg.progress < 0.72 ? 1 : Math.max(0, 1 - (dmg.progress - 0.72) / 0.28);
    const pop = dmg.progress < 0.14 ? 0.75 + (dmg.progress / 0.14) * 0.45 : 1.0 + (dmg.critical ? 0.18 : 0);
    ctx.save();
    ctx.globalAlpha = alpha;

    if (dmg.blocked) {
      if (sprites?.blocking) {
        const bw = sprites.blocking.naturalWidth * 0.65 * pop;
        const bh = sprites.blocking.naturalHeight * 0.65 * pop;
        ctx.drawImage(sprites.blocking, sx - bw / 2, sy - bh, bw, bh);
      } else {
        ctx.font = `700 ${Math.round(14 * pop)}px Tahoma, 'Segoe UI', sans-serif`;
        drawSilkroadText(ctx, "BLOCK", sx, sy, "#8ed2ff");
      }
      ctx.restore();
      continue;
    }

    const digitsStr = String(Math.max(0, Math.round(dmg.value)));
    const table = dmg.critical ? sprites?.digits : sprites?.enemy ?? sprites?.digits;
    const hasAllSprites =
      table &&
      table.length >= 10 &&
      [...digitsStr].every((ch) => {
        const idx = ch.charCodeAt(0) - 48;
        return idx >= 0 && idx <= 9 && Boolean(table[idx]);
      });

    if (dmg.critical && sprites?.critical) {
      const cw = sprites.critical.naturalWidth * 0.62 * pop;
      const ch = sprites.critical.naturalHeight * 0.62 * pop;
      ctx.drawImage(sprites.critical, sx - cw / 2, sy - 34 * pop - ch, cw, ch);
    }

    if (hasAllSprites && table) {
      const scale = (dmg.critical ? 0.56 : 0.46) * pop;
      const digitW = 24 * scale;
      const digitH = 38 * scale;
      const totalW = digitsStr.length * digitW;
      let cx = sx - totalW / 2;
      for (const ch of digitsStr) {
        const img = table[ch.charCodeAt(0) - 48]!;
        ctx.drawImage(img, cx, sy - digitH, digitW * 1.18, digitH);
        cx += digitW;
      }
    } else {
      ctx.font = `800 ${Math.round((dmg.critical ? 20 : 16) * pop)}px Tahoma, 'Segoe UI', sans-serif`;
      if (dmg.critical) {
        drawSilkroadText(ctx, "CRITICAL!", sx, sy - 20 * pop, "#ffdb4d");
      }
      drawSilkroadText(ctx, digitsStr, sx, sy, dmg.critical ? "#ffe46b" : "#fff7dc");
    }
    ctx.restore();
  }
}

export function renderNameplates(
  canvas: HTMLCanvasElement,
  camera: THREE.Camera,
  targets: NameplateTarget[],
  settings: Viewer3dSettings,
  selectedId: string | null,
  damages: FloatingDamage3d[] = [],
  hitcountSprites?: HitcountSprites | null,
) {
  const ctx = canvas.getContext("2d");
  if (!ctx) return;

  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
  const targetW = Math.max(1, Math.round(width * dpr));
  const targetH = Math.max(1, Math.round(height * dpr));
  if (canvas.width !== targetW || canvas.height !== targetH) {
    canvas.width = targetW;
    canvas.height = targetH;
  }

  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, width, height);
  ctx.textAlign = "center";
  ctx.textBaseline = "bottom";

  for (const target of targets) {
    if (!shouldShowNameplate(target, settings)) continue;

    projected.copy(target.worldPos).project(camera);
    if (projected.z < -1 || projected.z > 1) continue;

    const sx = Math.round((projected.x * 0.5 + 0.5) * width);
    const sy = Math.round((-projected.y * 0.5 + 0.5) * height);
    if (sx < -90 || sx > width + 90 || sy < -32 || sy > height + 32) continue;

    const isSelected = selectedId === target.id;
    // Exact Silkroad Online nameplate palette verified against Legion Ver 1.788 Donwhang Cave captures:
    // Self & party = crisp Silkroad green (#8cf279), Guild = warm Silkroad gold (#f2c652),
    // Monsters = pale white (#f0f0f0) / Unique gold (#ffe15c) / Selected coral (#ff9270).
    let nameColor = "#f0f4f8";
    if (target.kind === "own") nameColor = "#8cf279";
    else if (target.kind === "other") nameColor = target.isParty ? "#8cf279" : "#f0f4f8";
    else if (target.kind === "monster") nameColor = target.isUnique ? "#ffe15c" : isSelected ? "#ff9270" : "#efefef";
    else if (target.kind === "npc") nameColor = "#f5d76e";
    else if (target.kind === "teleport") nameColor = "#74f2e3";
    else if (target.kind === "drop") nameColor = target.isRare ? "#ffe066" : "#f5e29e";
    else if (target.kind === "pet") nameColor = "#a8f29b";

    const label = target.isStall ? `[Stall] ${target.name}` : target.name;

    ctx.font = isSelected
      ? "700 12px Tahoma, 'Segoe UI', system-ui, sans-serif"
      : "600 11.5px Tahoma, 'Segoe UI', system-ui, sans-serif";

    if (isSelected || target.isStall) {
      const textW = ctx.measureText(label).width;
      const padX = 5;
      const boxH = 16;
      ctx.fillStyle = isSelected ? "rgba(18, 34, 24, 0.72)" : "rgba(38, 28, 16, 0.78)";
      ctx.beginPath();
      ctx.roundRect(sx - textW / 2 - padX, sy - boxH, textW + padX * 2, boxH, 3);
      ctx.fill();
      ctx.strokeStyle = isSelected ? "#d8b461" : "#d9b061";
      ctx.lineWidth = 1;
      ctx.stroke();
    }

    drawSilkroadText(ctx, label, sx, sy - 2, nameColor);

    // Guild line toggles independently while preserving character name (3D-NAMES-GUILD-NAME)
    if (settings.show_guild_name && target.guild) {
      const guildLabel = target.guild;
      ctx.font = "600 11px Tahoma, 'Segoe UI', system-ui, sans-serif";
      drawSilkroadText(ctx, guildLabel, sx, sy - 16, "#f2c652");
    }
  }

  renderFloatingDamages(ctx, camera, width, height, damages, hitcountSprites);
}
