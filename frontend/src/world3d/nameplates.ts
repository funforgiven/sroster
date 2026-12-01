import * as THREE from "three";
import type { NameplateTarget } from "./actors";
import type { Viewer3dSettings } from "./types";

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

export function renderNameplates(
  canvas: HTMLCanvasElement,
  camera: THREE.Camera,
  targets: NameplateTarget[],
  settings: Viewer3dSettings,
  selectedId: string | null,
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

    const sx = (projected.x * 0.5 + 0.5) * width;
    const sy = (-projected.y * 0.5 + 0.5) * height;
    if (sx < -80 || sx > width + 80 || sy < -30 || sy > height + 30) continue;

    const isSelected = selectedId === target.id;
    let nameColor = "#f8fafc";
    if (target.kind === "own") nameColor = "#7ef5cb";
    else if (target.kind === "other") nameColor = target.isParty ? "#8fd3ff" : "#f1f5f9";
    else if (target.kind === "monster") nameColor = target.isUnique ? "#ffd859" : "#ff9b7a";
    else if (target.kind === "npc") nameColor = "#f7d774";
    else if (target.kind === "teleport") nameColor = "#6ef5e8";
    else if (target.kind === "drop") nameColor = target.isRare ? "#ffe066" : "#e2c8a0";
    else if (target.kind === "pet") nameColor = "#c8f0a8";

    const label =
      target.kind === "monster" && target.level
        ? `${target.name} (Lv ${target.level})`
        : target.isStall
          ? `[Stall] ${target.name}`
          : target.name;

    ctx.font = isSelected ? "700 12.5px system-ui, -apple-system, sans-serif" : "600 11.5px system-ui, -apple-system, sans-serif";
    const textW = ctx.measureText(label).width;
    const padX = 6;
    const boxH = 18;

    ctx.fillStyle = isSelected ? "rgba(16, 48, 38, 0.86)" : "rgba(10, 14, 20, 0.62)";
    ctx.beginPath();
    ctx.roundRect(sx - textW / 2 - padX, sy - boxH, textW + padX * 2, boxH, 4);
    ctx.fill();
    if (isSelected) {
      ctx.strokeStyle = "#48e3ae";
      ctx.lineWidth = 1.2;
      ctx.stroke();
    }

    ctx.fillStyle = nameColor;
    ctx.fillText(label, sx, sy - 3);

    // Guild line toggles independently while preserving character name (3D-NAMES-GUILD-NAME)
    if (settings.show_guild_name && target.guild) {
      const guildLabel = `<${target.guild}>`;
      ctx.font = "600 10.5px system-ui, -apple-system, sans-serif";
      const gw = ctx.measureText(guildLabel).width;
      ctx.fillStyle = "rgba(10, 14, 20, 0.55)";
      ctx.beginPath();
      ctx.roundRect(sx - gw / 2 - 5, sy - boxH - 16, gw + 10, 15, 3);
      ctx.fill();
      ctx.fillStyle = "#c9d6e8";
      ctx.fillText(guildLabel, sx, sy - boxH - 3);
    }
  }
}
