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

function drawOutlinedText(
  ctx: CanvasRenderingContext2D,
  text: string,
  x: number,
  y: number,
  fillColor: string,
  strokeColor = "rgba(6, 9, 14, 0.94)",
) {
  ctx.lineJoin = "round";
  ctx.lineWidth = 3.2;
  ctx.strokeStyle = strokeColor;
  ctx.strokeText(text, x, y);
  ctx.fillStyle = fillColor;
  ctx.fillText(text, x, y);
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

    const sx = Math.round((projected.x * 0.5 + 0.5) * width);
    const sy = Math.round((-projected.y * 0.5 + 0.5) * height);
    if (sx < -90 || sx > width + 90 || sy < -32 || sy > height + 32) continue;

    const isSelected = selectedId === target.id;
    let nameColor = "#f6f8fc";
    if (target.kind === "own") nameColor = "#fff6cf";
    else if (target.kind === "other") nameColor = target.isParty ? "#9cd8ff" : "#f4f6fa";
    else if (target.kind === "monster") nameColor = target.isUnique ? "#ffd64f" : "#ff9b7a";
    else if (target.kind === "npc") nameColor = "#f5d76e";
    else if (target.kind === "teleport") nameColor = "#74f2e3";
    else if (target.kind === "drop") nameColor = target.isRare ? "#ffe066" : "#ead6b5";
    else if (target.kind === "pet") nameColor = "#b9f09c";

    const label =
      target.kind === "monster" && target.level
        ? `${target.name} (Lv ${target.level})`
        : target.isStall
          ? `[Stall] ${target.name}`
          : target.name;

    ctx.font = isSelected
      ? "700 12.5px 'Segoe UI', system-ui, -apple-system, sans-serif"
      : "600 11.5px 'Segoe UI', system-ui, -apple-system, sans-serif";

    if (isSelected || target.isStall) {
      const textW = ctx.measureText(label).width;
      const padX = 6;
      const boxH = 18;
      ctx.fillStyle = isSelected ? "rgba(18, 48, 38, 0.84)" : "rgba(38, 28, 16, 0.78)";
      ctx.beginPath();
      ctx.roundRect(sx - textW / 2 - padX, sy - boxH, textW + padX * 2, boxH, 4);
      ctx.fill();
      ctx.strokeStyle = isSelected ? "#5be2b3" : "#d9b061";
      ctx.lineWidth = 1.1;
      ctx.stroke();
    }

    drawOutlinedText(ctx, label, sx, sy - 3, nameColor);

    // Guild line toggles independently while preserving character name (3D-NAMES-GUILD-NAME)
    if (settings.show_guild_name && target.guild) {
      const guildLabel = `<${target.guild}>`;
      ctx.font = "600 10.5px 'Segoe UI', system-ui, -apple-system, sans-serif";
      drawOutlinedText(ctx, guildLabel, sx, sy - 18, "#d4e4f7");
    }
  }
}
