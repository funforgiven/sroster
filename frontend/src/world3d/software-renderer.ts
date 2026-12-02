import * as THREE from "three";
import {
  backgroundSightDistance,
  characterSightDistance,
  gameToScene,
  isCaveRegion,
  NATIVE_TO_WORLD,
  placedObjectPosition,
  terrainPlaneAt,
} from "./coordinates";
import type { TerrainSystem } from "./terrain";
import type {
  Actor3d,
  Region3dBundle,
  Scene3dSnapshot,
  SelectedEntity3d,
  Teleport3d,
  Viewer3dSettings,
} from "./types";

interface ScreenHit {
  x: number;
  y: number;
  radius: number;
  depth: number;
  entity: SelectedEntity3d;
  teleport?: Teleport3d;
}

const tmpVec = new THREE.Vector3();

function projectToScreen(
  worldPos: THREE.Vector3,
  camera: THREE.PerspectiveCamera,
  width: number,
  height: number,
): { x: number; y: number; depth: number; visible: boolean } {
  tmpVec.copy(worldPos).project(camera);
  const visible = tmpVec.z >= -1 && tmpVec.z <= 1;
  return {
    x: (tmpVec.x * 0.5 + 0.5) * width,
    y: (-tmpVec.y * 0.5 + 0.5) * height,
    depth: tmpVec.z,
    visible,
  };
}

/**
 * Software 3D perspective fallback renderer used when the browser cannot create
 * a WebGL2 context (e.g. disabled GPU, remote desktop, or headless environments).
 * Shares the same Three.js PerspectiveCamera, terrain heightmap, and settings.
 */
export class Software3dFallback {
  private hits: ScreenHit[] = [];
  private walkMarker: { pos: THREE.Vector3; age: number } | null = null;

  triggerWalkMarker(pos: THREE.Vector3) {
    this.walkMarker = { pos: pos.clone(), age: 0 };
  }

  pickAt(clientX: number, clientY: number, rect: DOMRect): { entity: SelectedEntity3d; teleport?: Teleport3d } | null {
    const px = clientX - rect.left;
    const py = clientY - rect.top;
    let best: ScreenHit | null = null;
    for (const hit of this.hits) {
      const d = Math.hypot(px - hit.x, py - hit.y);
      if (d <= hit.radius && (!best || hit.depth < best.depth)) {
        best = hit;
      }
    }
    return best ? { entity: best.entity, teleport: best.teleport } : null;
  }

  intersectGround(
    clientX: number,
    clientY: number,
    rect: DOMRect,
    camera: THREE.PerspectiveCamera,
    anchor: { x: number; y: number; z: number },
    terrain: TerrainSystem,
  ): THREE.Vector3 | null {
    const ndcX = ((clientX - rect.left) / Math.max(1, rect.width)) * 2 - 1;
    const ndcY = -((clientY - rect.top) / Math.max(1, rect.height)) * 2 + 1;
    const raycaster = new THREE.Raycaster();
    raycaster.setFromCamera(new THREE.Vector2(ndcX, ndcY), camera);
    if (terrain.isCave) return raycaster.intersectObjects(terrain.walkables, false)[0]?.point ?? null;
    const groundPlane = new THREE.Plane(new THREE.Vector3(0, 1, 0), 0);
    const hit = new THREE.Vector3();
    if (!raycaster.ray.intersectPlane(groundPlane, hit)) return null;
    hit.y = terrain.sampleSceneHeight(anchor.x + hit.x, anchor.y - hit.z);
    return hit;
  }

  render(
    canvas: HTMLCanvasElement,
    camera: THREE.PerspectiveCamera,
    snapshot: Scene3dSnapshot | null,
    regionBundle: Region3dBundle | null,
    anchor: { x: number; y: number; z: number },
    terrain: TerrainSystem,
    settings: Viewer3dSettings,
    elapsed: number,
    dt: number,
  ) {
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const width = Math.max(1, canvas.clientWidth);
    const height = Math.max(1, canvas.clientHeight);
    const targetW = Math.round(width * dpr);
    const targetH = Math.round(height * dpr);
    if (canvas.width !== targetW || canvas.height !== targetH) {
      canvas.width = targetW;
      canvas.height = targetH;
    }

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    this.hits = [];

    const isCave = isCaveRegion(snapshot?.character.region ?? 0);
    const worldTime = snapshot?.world_time_seconds ?? 36000;
    const dayPhase = settings.light_follows_clock ? ((worldTime % 86400) / 86400) : 0.44;
    const sunHeight = Math.sin((dayPhase - 0.25) * Math.PI * 2);
    const daylight = isCave ? 0.15 : Math.max(0.18, Math.min(1, sunHeight * 0.7 + 0.65));

    // 1. Sky backdrop
    const skyGrad = ctx.createLinearGradient(0, 0, 0, height);
    if (isCave) {
      skyGrad.addColorStop(0, "#0b0d14");
      skyGrad.addColorStop(0.55, "#171c26");
      skyGrad.addColorStop(1, "#1e222a");
    } else if (daylight < 0.35) {
      skyGrad.addColorStop(0, "#0b1429");
      skyGrad.addColorStop(0.5, "#1a2a4a");
      skyGrad.addColorStop(1, "#2a3954");
    } else if (daylight < 0.62) {
      skyGrad.addColorStop(0, "#2f4e84");
      skyGrad.addColorStop(0.5, "#c57c5e");
      skyGrad.addColorStop(1, "#e2be96");
    } else {
      skyGrad.addColorStop(0, "#2b6cb0");
      skyGrad.addColorStop(0.5, "#74aee0");
      skyGrad.addColorStop(1, settings.mist_in_valleys ? "#d8e5ee" : "#b8d6e8");
    }
    ctx.fillStyle = skyGrad;
    ctx.fillRect(0, 0, width, height);

    // Sun & optional lens flare
    if (!isCave && daylight > 0.35) {
      const sunAngle = (dayPhase - 0.25) * Math.PI * 2;
      const sunPos = new THREE.Vector3(
        camera.position.x + Math.cos(sunAngle) * 240,
        camera.position.y + Math.max(40, Math.sin(sunAngle) * 200),
        camera.position.z - 160,
      );
      const sp = projectToScreen(sunPos, camera, width, height);
      if (sp.visible && sp.x > -100 && sp.x < width + 100 && sp.y > -100 && sp.y < height) {
        const sunR = ctx.createRadialGradient(sp.x, sp.y, 4, sp.x, sp.y, settings.lens_flare ? 78 : 34);
        sunR.addColorStop(0, "rgba(255, 252, 226, 0.96)");
        sunR.addColorStop(0.35, "rgba(255, 224, 150, 0.45)");
        sunR.addColorStop(1, "rgba(255, 210, 120, 0)");
        ctx.fillStyle = sunR;
        ctx.beginPath();
        ctx.arc(sp.x, sp.y, settings.lens_flare ? 78 : 34, 0, Math.PI * 2);
        ctx.fill();
        if (settings.lens_flare) {
          const cx = width * 0.5;
          const cy = height * 0.5;
          for (const t of [0.35, 0.65, 1.25]) {
            const fx = sp.x + (cx - sp.x) * t;
            const fy = sp.y + (cy - sp.y) * t;
            ctx.fillStyle = "rgba(180, 235, 255, 0.16)";
            ctx.beginPath();
            ctx.arc(fx, fy, 14 * (1.4 - t * 0.4), 0, Math.PI * 2);
            ctx.fill();
          }
        }
      }
    }

    if (!snapshot) return;

    const sightDist = Math.min(130, backgroundSightDistance(settings.background_sight_range) * 0.55);
    const charSight = characterSightDistance(settings.character_sight_range);

    // 2. 3D Terrain Grid Mesh
    const step = settings.texture_detail === "low" ? 10 : settings.texture_detail === "middle" ? 7 : 5.5;
    const halfSpan = Math.min(84, sightDist);
    const cols = Math.max(8, Math.floor((halfSpan * 2) / step));
    const gridPts: ({ x: number; y: number; depth: number; visible: boolean; h: number; wx: number; wy: number } | null)[][] = [];

    for (let j = 0; j <= cols; j++) {
      const row: ({ x: number; y: number; depth: number; visible: boolean; h: number; wx: number; wy: number } | null)[] = [];
      const sz = -halfSpan + j * step;
      for (let i = 0; i <= cols; i++) {
        const sx = -halfSpan + i * step;
        const wx = anchor.x + sx;
        const wy = anchor.y - sz;
        const h = terrain.sampleSceneHeight(wx, wy);
        const p = projectToScreen(new THREE.Vector3(sx, h, sz), camera, width, height);
        row.push({ ...p, h, wx, wy });
      }
      gridPts.push(row);
    }

    // Painter-sort terrain quads back-to-front
    interface Quad {
      depth: number;
      pts: [number, number][];
      fill: string;
      stroke: string;
    }
    const quads: Quad[] = [];
    for (let j = 0; j < cols; j++) {
      for (let i = 0; i < cols; i++) {
        const a = gridPts[j][i];
        const b = gridPts[j][i + 1];
        const c = gridPts[j + 1][i + 1];
        const d = gridPts[j + 1][i];
        if (!a || !b || !c || !d || (!a.visible && !b.visible && !c.visible && !d.visible)) continue;
        const depth = (a.depth + b.depth + c.depth + d.depth) * 0.25;
        if (depth < -1 || depth > 1) continue;
        const avgH = (a.h + b.h + c.h + d.h) * 0.25;
        const slope = Math.abs(b.h - a.h) + Math.abs(d.h - a.h);
        const distFade = Math.min(1, Math.max(0, (depth - 0.85) / 0.14));
        const fogMix = settings.mist_in_valleys ? Math.min(0.75, distFade * 0.85 + Math.max(0, -avgH * 0.08)) : distFade * 0.55;

        let r: number;
        let g: number;
        let bl: number;
        const wx = (a.wx + c.wx) / 2;
        const wy = (a.wy + c.wy) / 2;
        const plane = terrainPlaneAt(regionBundle, wx, wy);
        const surface = terrain.sampleSurfaceColor(wx, wy);
        if (isCave) {
          r = 56 + avgH * 2;
          g = 62 + avgH * 2;
          bl = 74 + avgH * 2;
        } else if (plane?.water_type === 0 ? avgH + anchor.z <= plane.height * NATIVE_TO_WORLD : !regionBundle && avgH < -0.9) {
          // Water basin / shore
          const wave = Math.sin(elapsed * 2.2 + a.wx * 0.25) * (settings.water_detail === "high" ? 10 : 4);
          r = (settings.water_reflection ? 48 : 34) + wave;
          g = (settings.water_reflection ? 118 : 96) + wave;
          bl = (settings.water_reflection ? 168 : 138) + wave;
        } else if (plane?.water_type === 1 && avgH + anchor.z <= plane.height * NATIVE_TO_WORLD + 0.05) {
          [r, g, bl] = [179, 210, 222];
        } else if (surface) {
          [r, g, bl] = surface;
        } else if (regionBundle?.area === "outdoor") {
          [r, g, bl] = [159, 159, 159];
        } else if (slope > 1.2 || avgH > 3.2) {
          // Rocky ridge
          r = 128 + avgH * 3;
          g = 122 + avgH * 2;
          bl = 104 + avgH * 2;
        } else {
          // Silkroad meadow / steppe
          r = 98 + (avgH * 5) - slope * 6;
          g = 136 + (avgH * 4) - slope * 8;
          bl = 78 + (avgH * 2);
        }
        const shade = daylight * (settings.light_effect ? 1.05 : 0.88);
        const fogR = isCave ? 20 : 184;
        const fogG = isCave ? 24 : 210;
        const fogB = isCave ? 32 : 226;
        const fr = Math.round(r * shade * (1 - fogMix) + fogR * fogMix);
        const fg = Math.round(g * shade * (1 - fogMix) + fogG * fogMix);
        const fb = Math.round(bl * shade * (1 - fogMix) + fogB * fogMix);

        quads.push({
          depth,
          pts: [
            [a.x, a.y],
            [b.x, b.y],
            [c.x, c.y],
            [d.x, d.y],
          ],
          fill: `rgb(${Math.max(0, Math.min(255, fr))}, ${Math.max(0, Math.min(255, fg))}, ${Math.max(0, Math.min(255, fb))})`,
          stroke: settings.sharper_ground_textures ? "rgba(255,255,255,0.06)" : "rgba(0,0,0,0.05)",
        });
      }
    }
    quads.sort((a, b) => b.depth - a.depth);
    for (const q of quads) {
      ctx.beginPath();
      ctx.moveTo(q.pts[0][0], q.pts[0][1]);
      ctx.lineTo(q.pts[1][0], q.pts[1][1]);
      ctx.lineTo(q.pts[2][0], q.pts[2][1]);
      ctx.lineTo(q.pts[3][0], q.pts[3][1]);
      ctx.closePath();
      ctx.fillStyle = q.fill;
      ctx.fill();
      ctx.strokeStyle = q.stroke;
      ctx.lineWidth = 0.6;
      ctx.stroke();
    }

    // 3. Camp training radius circle
    if (snapshot.camp && snapshot.camp.radius > 0) {
      const segs = 48;
      ctx.beginPath();
      let started = false;
      for (let i = 0; i <= segs; i++) {
        const ang = (i / segs) * Math.PI * 2;
        const wx = snapshot.camp.x + Math.cos(ang) * snapshot.camp.radius;
        const wy = snapshot.camp.y + Math.sin(ang) * snapshot.camp.radius;
        const h = terrain.sampleSceneHeight(wx, wy) + 0.15;
        const sp = gameToScene({ x: wx, y: wy, z: anchor.z + h }, anchor);
        const p = projectToScreen(new THREE.Vector3(sp.x, h, sp.z), camera, width, height);
        if (!p.visible) continue;
        if (!started) {
          ctx.moveTo(p.x, p.y);
          started = true;
        } else {
          ctx.lineTo(p.x, p.y);
        }
      }
      ctx.strokeStyle = "rgba(85, 220, 165, 0.58)";
      ctx.lineWidth = 2;
      ctx.stroke();
    }

    // 4. Collect depth-sorted 3D drawables (scenery, portals, actors, monsters, NPCs, pets, drops)
    const drawables: { depth: number; draw: () => void }[] = [];

    // Placed scenery from regionBundle
    if (regionBundle?.objects && regionBundle.area === "outdoor") {
      for (const obj of regionBundle.objects.slice(0, 60)) {
        const sp = placedObjectPosition(obj, regionBundle.region, anchor);
        const dist = Math.hypot(sp.x + anchor.x - snapshot.character.x, anchor.y - sp.z - snapshot.character.y);
        if (dist > sightDist) continue;
        const base = projectToScreen(new THREE.Vector3(sp.x, sp.y, sp.z), camera, width, height);
        const top = projectToScreen(new THREE.Vector3(sp.x, sp.y + (obj.structure ? 7 : 5.5), sp.z), camera, width, height);
        if (!base.visible) continue;
        const scale = Math.max(8, Math.abs(base.y - top.y));
        const sway = settings.dynamic_animation && !obj.structure ? Math.sin(elapsed * 2 + obj.uid) * 3 : 0;
        const isRock = (obj.resource ?? "").toLowerCase().includes("rock");
        drawables.push({
          depth: base.depth,
          draw: () => {
            if (obj.structure) {
              // Temple archway
              ctx.fillStyle = "#b5a68e";
              ctx.fillRect(base.x - scale * 0.45, top.y, scale * 0.16, scale);
              ctx.fillRect(base.x + scale * 0.29, top.y, scale * 0.16, scale);
              ctx.fillStyle = "#8a5a3a";
              ctx.fillRect(base.x - scale * 0.6, top.y - scale * 0.18, scale * 1.2, scale * 0.24);
            } else if (isRock) {
              ctx.fillStyle = "#7a7d80";
              ctx.beginPath();
              ctx.ellipse(base.x, base.y - scale * 0.2, scale * 0.42, scale * 0.26, 0, 0, Math.PI * 2);
              ctx.fill();
            } else {
              // Tree trunk + foliage canopy
              ctx.fillStyle = "#5c4028";
              ctx.fillRect(base.x - scale * 0.08, base.y - scale * 0.48, scale * 0.16, scale * 0.48);
              ctx.fillStyle = "#2d6a3e";
              ctx.beginPath();
              ctx.moveTo(base.x + sway, top.y);
              ctx.lineTo(base.x - scale * 0.36, base.y - scale * 0.36);
              ctx.lineTo(base.x + scale * 0.36, base.y - scale * 0.36);
              ctx.closePath();
              ctx.fill();
            }
          },
        });
      }
    }

    // Usable Teleport Portals
    for (const tp of snapshot.teleports) {
      const h = terrain.sampleSceneHeight(tp.x, tp.y);
      const sp = gameToScene({ x: tp.x, y: tp.y, z: anchor.z + h }, anchor);
      const base = projectToScreen(new THREE.Vector3(sp.x, h, sp.z), camera, width, height);
      const top = projectToScreen(new THREE.Vector3(sp.x, h + 4.4, sp.z), camera, width, height);
      if (!base.visible) continue;
      const scale = Math.max(14, Math.abs(base.y - top.y));
      const pulse = 1 + Math.sin(elapsed * 3.5) * 0.08;
      this.hits.push({
        x: base.x,
        y: (base.y + top.y) * 0.5,
        radius: Math.max(20, scale * 0.6),
        depth: base.depth,
        teleport: tp,
        entity: {
          id: `tp:${tp.source_id}`,
          kind: "teleport",
          name: tp.name,
          teleport: tp,
        },
      });
      drawables.push({
        depth: base.depth,
        draw: () => {
          const cy = (base.y + top.y) * 0.5;
          const grad = ctx.createRadialGradient(base.x, cy, 2, base.x, cy, scale * 0.55 * pulse);
          grad.addColorStop(0, "rgba(150, 255, 245, 0.92)");
          grad.addColorStop(0.55, "rgba(45, 212, 191, 0.5)");
          grad.addColorStop(1, "rgba(45, 212, 191, 0)");
          ctx.fillStyle = grad;
          ctx.beginPath();
          ctx.ellipse(base.x, cy, scale * 0.42 * pulse, scale * 0.55 * pulse, 0, 0, Math.PI * 2);
          ctx.fill();
          ctx.strokeStyle = "#6ef5e8";
          ctx.lineWidth = 2.5;
          ctx.beginPath();
          ctx.ellipse(base.x, cy, scale * 0.34, scale * 0.48, 0, 0, Math.PI * 2);
          ctx.stroke();
        },
      });
    }

    const pushHumanoid = (
      actor: Actor3d,
      id: string,
      kind: SelectedEntity3d["kind"],
      bodyColor: string,
      hasBuffs: boolean,
    ) => {
      const dist = Math.hypot(actor.x - snapshot.character.x, actor.y - snapshot.character.y);
      if (kind !== "character" && dist > charSight) return;
      const h = terrain.sampleSceneHeight(actor.x, actor.y, actor.z);
      const sp = gameToScene({ x: actor.x, y: actor.y, z: anchor.z + h }, anchor);
      const base = projectToScreen(new THREE.Vector3(sp.x, h, sp.z), camera, width, height);
      const head = projectToScreen(new THREE.Vector3(sp.x, h + 2.2, sp.z), camera, width, height);
      if (!base.visible) return;
      const scale = Math.max(12, Math.abs(base.y - head.y));
      const realEquip = actor.appearance !== "approximate" && Array.isArray(actor.equipment) && actor.equipment.length > 0;
      const plus = realEquip
        ? Math.max(0, ...actor.equipment!.map((e) => e.plus ?? 0))
        : 0;
      const isRare = realEquip && actor.equipment!.some((e) => e.rare);

      this.hits.push({
        x: base.x,
        y: (base.y + head.y) * 0.5,
        radius: Math.max(16, scale * 0.55),
        depth: base.depth,
        entity: {
          id,
          kind,
          name: actor.name,
          level: actor.level,
          hp: actor.hp,
          hp_max: actor.hp_max,
          appearance: actor.appearance,
          stall: actor.stall,
          guild: actor.guild,
        },
      });

      drawables.push({
        depth: base.depth,
        draw: () => {
          // Ground shadow
          if (settings.shadow_detail !== "nothing") {
            ctx.fillStyle = settings.shadow_detail === "detail" ? "rgba(0,0,0,0.42)" : "rgba(0,0,0,0.28)";
            ctx.beginPath();
            ctx.ellipse(base.x, base.y + 1, scale * 0.34, scale * 0.14, 0, 0, Math.PI * 2);
            ctx.fill();
          }
          // Buff aura ring (hidden when hide_buff_effects is On)
          if (hasBuffs && !settings.hide_buff_effects) {
            const auraR = scale * (0.48 + Math.sin(elapsed * 4) * 0.06);
            ctx.strokeStyle = "rgba(110, 245, 195, 0.78)";
            ctx.lineWidth = 2;
            ctx.beginPath();
            ctx.ellipse(base.x, base.y - 1, auraR, auraR * 0.38, 0, 0, Math.PI * 2);
            ctx.stroke();
          }
          // Torso & legs
          ctx.fillStyle = bodyColor;
          ctx.fillRect(base.x - scale * 0.2, base.y - scale * 0.72, scale * 0.4, scale * 0.48);
          ctx.fillStyle = "#2b323d";
          ctx.fillRect(base.x - scale * 0.18, base.y - scale * 0.24, scale * 0.14, scale * 0.24);
          ctx.fillRect(base.x + scale * 0.04, base.y - scale * 0.24, scale * 0.14, scale * 0.24);
          // Head
          ctx.fillStyle = "#e8c4a0";
          ctx.beginPath();
          ctx.arc(base.x, base.y - scale * 0.85, scale * 0.15, 0, Math.PI * 2);
          ctx.fill();
          // Weapon + optional rare/+N glow (suppressed by hide_weapon_effects)
          ctx.strokeStyle = !settings.hide_weapon_effects && (plus >= 7 || isRare) ? "#ffd859" : "#d0d8e2";
          ctx.lineWidth = !settings.hide_weapon_effects && (plus >= 7 || isRare) ? 3 : 2;
          ctx.beginPath();
          ctx.moveTo(base.x + scale * 0.22, base.y - scale * 0.55);
          ctx.lineTo(base.x + scale * 0.46, base.y - scale * 0.92);
          ctx.stroke();
        },
      });
    };

    pushHumanoid(snapshot.character, "self", "character", "#258565", (snapshot.character.buffs?.length ?? 0) > 0);
    for (const member of snapshot.party) {
      pushHumanoid(member, `party:${member.name}`, "party", "#3573c4", (member.buffs?.length ?? 0) > 0);
    }
    for (const player of snapshot.players) {
      const color =
        settings.display_friendly_enemy === "dress"
          ? player.hostility === "enemy"
            ? "#c4423b"
            : "#5476a8"
          : "#7a8596";
      pushHumanoid(player, `player:${player.name}`, "player", color, (player.buffs?.length ?? 0) > 0);
    }

    // Monsters
    for (const mob of snapshot.monsters) {
      const dist = Math.hypot(mob.x - snapshot.character.x, mob.y - snapshot.character.y);
      if (dist > charSight) continue;
      const h = terrain.sampleSceneHeight(mob.x, mob.y, mob.z);
      const sp = gameToScene({ x: mob.x, y: mob.y, z: anchor.z + h }, anchor);
      const isUnique = mob.kind === "unique";
      const heightUnits = isUnique ? 3.4 : mob.kind === "champion" ? 2.5 : 1.9;
      const base = projectToScreen(new THREE.Vector3(sp.x, h, sp.z), camera, width, height);
      const top = projectToScreen(new THREE.Vector3(sp.x, h + heightUnits, sp.z), camera, width, height);
      if (!base.visible) continue;
      const scale = Math.max(12, Math.abs(base.y - top.y));
      this.hits.push({
        x: base.x,
        y: (base.y + top.y) * 0.5,
        radius: Math.max(18, scale * 0.58),
        depth: base.depth,
        entity: {
          id: `mob:${mob.uid ?? mob.name}`,
          kind: "monster",
          name: mob.name,
          level: mob.level,
          hp: mob.hp,
          hp_max: mob.hp_max,
          monster_rank: mob.kind,
        },
      });
      drawables.push({
        depth: base.depth,
        draw: () => {
          if (settings.shadow_detail !== "nothing") {
            ctx.fillStyle = "rgba(0,0,0,0.34)";
            ctx.beginPath();
            ctx.ellipse(base.x, base.y + 1, scale * 0.4, scale * 0.16, 0, 0, Math.PI * 2);
            ctx.fill();
          }
          ctx.fillStyle = isUnique ? "#c93b2b" : "#9c5234";
          ctx.beginPath();
          ctx.ellipse(base.x, base.y - scale * 0.45, scale * 0.34, scale * 0.42, 0, 0, Math.PI * 2);
          ctx.fill();
          if (isUnique) {
            ctx.strokeStyle = "#ffd859";
            ctx.lineWidth = 2;
            ctx.stroke();
          }
        },
      });
    }

    // Non-interactive NPCs & Stalls
    for (const npc of snapshot.npcs) {
      const dist = Math.hypot(npc.x - snapshot.character.x, npc.y - snapshot.character.y);
      if (dist > charSight) continue;
      const h = terrain.sampleSceneHeight(npc.x, npc.y, npc.z);
      const sp = gameToScene({ x: npc.x, y: npc.y, z: anchor.z + h }, anchor);
      const base = projectToScreen(new THREE.Vector3(sp.x, h, sp.z), camera, width, height);
      const top = projectToScreen(new THREE.Vector3(sp.x, h + 2.2, sp.z), camera, width, height);
      if (!base.visible) continue;
      const scale = Math.max(12, Math.abs(base.y - top.y));
      this.hits.push({
        x: base.x,
        y: (base.y + top.y) * 0.5,
        radius: Math.max(16, scale * 0.55),
        depth: base.depth,
        entity: {
          id: `npc:${npc.uid ?? npc.name}`,
          kind: "npc",
          name: npc.name,
          stall: Boolean(npc.stall),
        },
      });
      drawables.push({
        depth: base.depth,
        draw: () => {
          if (npc.stall) {
            ctx.fillStyle = "#b57c3a";
            ctx.fillRect(base.x - scale * 0.45, base.y - scale * 0.5, scale * 0.9, scale * 0.5);
            ctx.fillStyle = "#d95b43";
            ctx.fillRect(base.x - scale * 0.52, base.y - scale * 0.92, scale * 1.04, scale * 0.22);
          } else {
            ctx.fillStyle = "#cfa23a";
            ctx.fillRect(base.x - scale * 0.2, base.y - scale * 0.72, scale * 0.4, scale * 0.72);
            ctx.fillStyle = "#e8c4a0";
            ctx.beginPath();
            ctx.arc(base.x, base.y - scale * 0.85, scale * 0.14, 0, Math.PI * 2);
            ctx.fill();
          }
        },
      });
    }

    // Pets & Ground drops
    for (const pet of snapshot.pets) {
      const h = terrain.sampleSceneHeight(pet.x, pet.y, pet.z);
      const sp = gameToScene({ x: pet.x, y: pet.y, z: anchor.z + h }, anchor);
      const base = projectToScreen(new THREE.Vector3(sp.x, h, sp.z), camera, width, height);
      if (!base.visible) continue;
      drawables.push({
        depth: base.depth,
        draw: () => {
          ctx.fillStyle = "#dce6f2";
          ctx.beginPath();
          ctx.ellipse(base.x, base.y - 6, 8, 5, 0, 0, Math.PI * 2);
          ctx.fill();
        },
      });
    }
    for (const drop of snapshot.drops) {
      const h = terrain.sampleSceneHeight(drop.x, drop.y);
      const sp = gameToScene({ x: drop.x, y: drop.y, z: anchor.z + h }, anchor);
      const base = projectToScreen(new THREE.Vector3(sp.x, h + 0.3, sp.z), camera, width, height);
      if (!base.visible) continue;
      drawables.push({
        depth: base.depth,
        draw: () => {
          ctx.fillStyle = drop.blue || (drop.plus ?? 0) > 0 ? "#ffd859" : "#d4a66a";
          ctx.beginPath();
          ctx.moveTo(base.x, base.y - 6);
          ctx.lineTo(base.x + 5, base.y);
          ctx.lineTo(base.x, base.y + 6);
          ctx.lineTo(base.x - 5, base.y);
          ctx.closePath();
          ctx.fill();
        },
      });
    }

    drawables.sort((a, b) => b.depth - a.depth);
    for (const item of drawables) {
      item.draw();
    }

    // 5. Skill Effects (`effect_quality` & `!hide_skill_effects`)
    if (settings.effect_quality !== "off" && !settings.hide_skill_effects) {
      for (const eff of snapshot.effects) {
        if (eff.target_x == null || eff.target_y == null) continue;
        const sh = terrain.sampleSceneHeight(eff.source_x, eff.source_y) + 1.3;
        const th = terrain.sampleSceneHeight(eff.target_x, eff.target_y) + 1.3;
        const s3 = gameToScene({ x: eff.source_x, y: eff.source_y, z: anchor.z + sh }, anchor);
        const t3 = gameToScene({ x: eff.target_x, y: eff.target_y, z: anchor.z + th }, anchor);
        const p1 = projectToScreen(new THREE.Vector3(s3.x, sh, s3.z), camera, width, height);
        const p2 = projectToScreen(new THREE.Vector3(t3.x, th, t3.z), camera, width, height);
        if (!p1.visible || !p2.visible) continue;
        const pulse = 0.5 + 0.5 * Math.sin(elapsed * 6);
        if (settings.effect_quality === "all") {
          ctx.strokeStyle = `rgba(255, 165, 65, ${0.45 + pulse * 0.4})`;
          ctx.lineWidth = 2.5;
          ctx.beginPath();
          ctx.moveTo(p1.x, p1.y);
          ctx.lineTo(p2.x, p2.y);
          ctx.stroke();
        }
        ctx.fillStyle = `rgba(255, 196, 84, ${0.5 + pulse * 0.4})`;
        ctx.beginPath();
        ctx.arc(p2.x, p2.y, 10 + pulse * 8, 0, Math.PI * 2);
        ctx.fill();
      }
    }

    // 6. Click-to-walk pulsing ground marker
    if (this.walkMarker) {
      this.walkMarker.age += dt;
      if (this.walkMarker.age > 1.8) {
        this.walkMarker = null;
      } else {
        const wp = projectToScreen(this.walkMarker.pos, camera, width, height);
        if (wp.visible) {
          const r = 10 + this.walkMarker.age * 16;
          const alpha = Math.max(0, 1 - this.walkMarker.age / 1.8);
          ctx.strokeStyle = `rgba(110, 245, 195, ${alpha.toFixed(2)})`;
          ctx.lineWidth = 2.5;
          ctx.beginPath();
          ctx.ellipse(wp.x, wp.y, r, r * 0.45, 0, 0, Math.PI * 2);
          ctx.stroke();
        }
      }
    }
  }
}
