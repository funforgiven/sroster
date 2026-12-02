import * as THREE from "three";
import type { World3dAssetManager } from "./asset-manager";
import { buildPartGeometry } from "./bms-geometry";
import { NATIVE_TO_WORLD, cavePlacementToScene, type Vec3 } from "./coordinates";
import type {
  CaveFog3d,
  CaveLight3d,
  CaveRoom3d,
  ModelKit3d,
  Region3dBundle,
  Viewer3dSettings,
} from "./types";

const MAX_ACTIVE_LIGHTS = 8;

interface BuiltKitCacheEntry {
  parts: {
    geometry: THREE.BufferGeometry;
    material: THREE.MeshStandardMaterial;
    isFlame: boolean;
    baseEmissive: number;
  }[];
  textures: THREE.Texture[];
}

interface ActiveRoomVisual {
  room: CaveRoom3d;
  group: THREE.Group;
  colliderMeshes: THREE.Mesh[];
  flameNodes: { mesh: THREE.Mesh; baseScale: THREE.Vector3; phase: number }[];
  loaded: boolean;
}

function isFlameAsset(path: string): boolean {
  const low = path.toLowerCase();
  return low.includes("flame") || low.includes("glow") || low.includes("sunbeam") || low.includes("fire");
}

function isTranslucentDeco(path: string): boolean {
  const low = path.toLowerCase();
  return low.includes("cobweb") || low.includes("spider") || low.includes("water") || low.includes("beam");
}

export class CaveVisualRenderer {
  readonly group = new THREE.Group();

  private readonly roomsGroup = new THREE.Group();
  private readonly lightsGroup = new THREE.Group();
  private readonly kitCache = new Map<string, Promise<BuiltKitCacheEntry | null>>();
  private readonly builtKits: BuiltKitCacheEntry[] = [];
  private readonly roomVisuals = new Map<number, ActiveRoomVisual>();
  private readonly roomByIndex = new Map<number, CaveRoom3d>();
  private readonly pointLights: { light: THREE.PointLight; baseIntensity: number; phase: number }[] = [];
  private readonly camRay = new THREE.Raycaster();

  private visibleSet = new Set<number>();
  private activeRoomIndex: number | null = null;
  private activeFog: CaveFog3d | null = null;
  private disposed = false;

  constructor(
    private readonly bundle: Region3dBundle,
    private readonly anchor: Vec3,
    private readonly assets: World3dAssetManager,
  ) {
    this.group.name = "cave-visuals";
    this.group.add(this.roomsGroup, this.lightsGroup);

    for (const room of bundle.rooms ?? []) {
      this.roomByIndex.set(room.index, room);
    }

    for (let i = 0; i < MAX_ACTIVE_LIGHTS; i++) {
      const light = new THREE.PointLight(0xebb052, 0, 24, 1.5);
      light.visible = false;
      this.lightsGroup.add(light);
      this.pointLights.push({ light, baseIntensity: 0, phase: i * 1.73 });
    }
  }

  get currentFog(): CaveFog3d | null {
    return this.activeFog;
  }

  get hasActivePointLights(): boolean {
    return this.pointLights.some((p) => p.light.visible && p.baseIntensity > 0.05);
  }

  hasLoadedVisual(roomIndex: number): boolean {
    return this.roomVisuals.get(roomIndex)?.loaded === true;
  }

  getReadiness(): { ready: boolean; loaded: number; total: number } {
    if (this.visibleSet.size === 0) {
      return { ready: false, loaded: 0, total: 1 };
    }
    let loaded = 0;
    for (const idx of this.visibleSet) {
      if (this.roomVisuals.get(idx)?.loaded) loaded += 1;
    }
    const activeLoaded = this.activeRoomIndex != null && this.roomVisuals.get(this.activeRoomIndex)?.loaded === true;
    return {
      ready: activeLoaded && loaded >= Math.min(this.visibleSet.size, 3),
      loaded,
      total: this.visibleSet.size,
    };
  }

  /** Update visible rooms around the active room indices selected by CaveFloor. */
  syncVisibleRooms(
    standingRoomIndex: number | null,
    focusScenePos: THREE.Vector3,
    settings: Viewer3dSettings,
  ) {
    if (this.disposed) return;

    let room: CaveRoom3d | undefined;
    if (standingRoomIndex != null) {
      room = this.roomByIndex.get(standingRoomIndex);
    }
    if (!room) {
      // Fall back to nearest room center if CaveFloor didn't find a direct walk triangle hit.
      let bestDist = Infinity;
      for (const candidate of this.roomByIndex.values()) {
        const pt = cavePlacementToScene(this.bundle.region, candidate, this.anchor);
        const d = Math.hypot(pt.x - focusScenePos.x, pt.z - focusScenePos.z) + Math.abs(pt.y - focusScenePos.y) * 3;
        if (d < bestDist) {
          bestDist = d;
          room = candidate;
        }
      }
    }

    if (!room) return;
    this.activeRoomIndex = room.index;
    this.activeFog = room.fog ?? null;

    const nextVisible = new Set<number>([room.index, ...(room.connected ?? []), ...(room.visible ?? [])]);
    // Also include 1-hop connected rooms' direct connections when background sight range is high.
    if (settings.background_sight_range >= 4) {
      for (const cid of room.connected ?? []) {
        const adj = this.roomByIndex.get(cid);
        if (adj) {
          for (const nextCid of adj.connected ?? []) nextVisible.add(nextCid);
        }
      }
    }
    this.visibleSet = nextVisible;

    for (const idx of nextVisible) {
      const targetRoom = this.roomByIndex.get(idx);
      if (!targetRoom) continue;
      let vis = this.roomVisuals.get(idx);
      if (!vis) {
        vis = {
          room: targetRoom,
          group: new THREE.Group(),
          colliderMeshes: [],
          flameNodes: [],
          loaded: false,
        };
        vis.group.name = `cave-room-${idx}`;
        this.roomsGroup.add(vis.group);
        this.roomVisuals.set(idx, vis);
        void this.populateRoom(vis);
      }
      vis.group.visible = true;
    }

    for (const [idx, vis] of this.roomVisuals) {
      if (!nextVisible.has(idx)) {
        vis.group.visible = false;
      }
    }

    this.syncLights(focusScenePos, settings);
    this.applySettings(settings);
  }

  private async populateRoom(vis: ActiveRoomVisual) {
    const room = vis.room;
    const roomPos = cavePlacementToScene(this.bundle.region, room, this.anchor);
    if (![roomPos.x, roomPos.y, roomPos.z, room.yaw].every(Number.isFinite)) return;

    const kit = await this.getBuiltKit(room.asset);
    if (this.disposed) return;
    if (!kit) {
      vis.loaded = true;
      return;
    }

    const shell = new THREE.Group();
    shell.position.set(roomPos.x, roomPos.y, roomPos.z);
    shell.rotation.y = room.yaw;

    for (const part of kit.parts) {
      const mesh = new THREE.Mesh(part.geometry, part.material);
      mesh.receiveShadow = true;
      mesh.castShadow = false;
      shell.add(mesh);
      if (!part.isFlame) {
        vis.colliderMeshes.push(mesh);
      }
    }
    vis.group.add(shell);
    vis.loaded = true;

    // Load ALL native .dof visual decorations in this room (flames, cobwebs, lamps, sunbeams, doors).
    const decoTasks = (room.objects ?? []).map(async (obj, idx) => {
      if (!obj.asset) return;
      const decoKit = await this.getBuiltKit(obj.asset);
      if (this.disposed || !decoKit) return;
      const pos = cavePlacementToScene(this.bundle.region, obj, this.anchor);
      if (![pos.x, pos.y, pos.z].every(Number.isFinite)) return;

      const holder = new THREE.Group();
      holder.position.set(pos.x, pos.y, pos.z);
      const [rx, ry, rz] = obj.rotation;
      if ([rx, ry, rz].every(Number.isFinite)) {
        holder.rotation.set(-rx, ry, rz, "YXZ");
      }
      const [sx, sy, sz] = obj.scale;
      if ([sx, sy, sz].every((v) => Number.isFinite(v) && v > 0.01 && v < 50)) {
        holder.scale.set(sx, sz, sy);
      }
      const flame = isFlameAsset(obj.asset);
      for (const part of decoKit.parts) {
        const mesh = new THREE.Mesh(part.geometry, part.material);
        mesh.receiveShadow = !flame;
        holder.add(mesh);
        if (flame || part.isFlame) {
          vis.flameNodes.push({
            mesh,
            baseScale: mesh.scale.clone(),
            phase: idx * 1.37 + pos.x * 0.13,
          });
        }
      }
      vis.group.add(holder);
    });
    await Promise.all(decoTasks);
  }

  private getBuiltKit(resourcePath: string): Promise<BuiltKitCacheEntry | null> {
    const existing = this.kitCache.get(resourcePath);
    if (existing) return existing;

    const promise = (async (): Promise<BuiltKitCacheEntry | null> => {
      const kit: ModelKit3d | null = await this.assets.loadModelKit(resourcePath);
      if (this.disposed || !kit?.parts?.length) return null;

      const flameAsset = isFlameAsset(resourcePath);
      const translucentAsset = isTranslucentDeco(resourcePath);
      const parts: BuiltKitCacheEntry["parts"] = [];
      const textures: THREE.Texture[] = [];
      const pendingTextures: Promise<void>[] = [];

      for (const part of kit.parts) {
        const built = buildPartGeometry(part);
        if (!built) continue;

        const isFlame = flameAsset || Boolean(part.alpha_blend && (part.emissive?.some((v) => v > 0.25) || resourcePath.includes("glow")));
        const diffuseColor =
          Array.isArray(part.diffuse) && part.diffuse.length === 3 && part.diffuse.every(Number.isFinite)
            ? new THREE.Color(part.diffuse[0], part.diffuse[1], part.diffuse[2])
            : new THREE.Color(0xffffff);

        const material = new THREE.MeshStandardMaterial({
          color: part.texture ? 0xffffff : diffuseColor,
          roughness: isFlame ? 0.2 : 0.88,
          metalness: 0.04,
          envMapIntensity: 0.45,
          side: part.double_sided || isFlame || translucentAsset ? THREE.DoubleSide : THREE.FrontSide,
        });

        if (isFlame) {
          material.transparent = true;
          material.blending = THREE.AdditiveBlending;
          material.depthWrite = false;
          material.emissive = new THREE.Color(0xffb84d);
          material.emissiveIntensity = 1.25;
        } else if (part.alpha_blend || translucentAsset) {
          material.transparent = true;
          material.depthWrite = false;
          material.opacity = 0.88;
        } else if (part.alpha_test) {
          material.alphaTest = 0.45;
        }

        if (part.emissive && !isFlame) {
          material.emissive = new THREE.Color(part.emissive[0], part.emissive[1], part.emissive[2]);
          material.emissiveIntensity = 0.45;
        }

        if (part.texture) {
          pendingTextures.push(
            this.assets.loadTexture(part.texture, { srgb: true, repeat: true }).then((tex) => {
              if (!tex || this.disposed) return;
              material.map = tex;
              if (isFlame) {
                material.emissiveMap = tex;
              }
              material.needsUpdate = true;
              textures.push(tex);
            }),
          );
        }

        if (part.lightmap && built.geometry.hasAttribute("uv1") && !isFlame) {
          pendingTextures.push(
            this.assets.loadTexture(part.lightmap, { srgb: true, repeat: false }).then((lm) => {
              if (!lm || this.disposed) return;
              lm.channel = 1;
              material.lightMap = lm;
              material.lightMapIntensity = 1.35;
              material.needsUpdate = true;
              textures.push(lm);
            }),
          );
        }

        parts.push({
          geometry: built.geometry,
          material,
          isFlame,
          baseEmissive: material.emissiveIntensity,
        });
      }

      if (pendingTextures.length > 0) {
        await Promise.all(pendingTextures);
      }
      if (this.disposed || parts.length === 0) return null;
      const entry: BuiltKitCacheEntry = { parts, textures };
      this.builtKits.push(entry);
      return entry;
    })();

    this.kitCache.set(resourcePath, promise);
    return promise;
  }

  private syncLights(focusScenePos: THREE.Vector3, settings: Viewer3dSettings) {
    if (!settings.light_effect) {
      for (const slot of this.pointLights) {
        slot.light.visible = false;
        slot.baseIntensity = 0;
      }
      return;
    }

    const candidates: { light: CaveLight3d; pos: Vec3; distSq: number }[] = [];
    for (const idx of this.visibleSet) {
      const room = this.roomByIndex.get(idx);
      if (!room?.lights?.length) continue;
      for (const l of room.lights) {
        const pos = cavePlacementToScene(this.bundle.region, l, this.anchor);
        const dx = pos.x - focusScenePos.x;
        const dy = pos.y - focusScenePos.y;
        const dz = pos.z - focusScenePos.z;
        const distSq = dx * dx + dy * dy + dz * dz;
        if (distSq <= 45 * 45) {
          candidates.push({ light: l, pos, distSq });
        }
      }
    }
    candidates.sort((a, b) => a.distSq - b.distSq);

    for (let i = 0; i < this.pointLights.length; i++) {
      const slot = this.pointLights[i];
      const pick = candidates[i];
      if (!pick) {
        slot.light.visible = false;
        slot.baseIntensity = 0;
        continue;
      }
      const [r, g, b] = pick.light.diffuse;
      slot.light.color.setRGB(
        THREE.MathUtils.clamp(r, 0.15, 1),
        THREE.MathUtils.clamp(g, 0.15, 1),
        THREE.MathUtils.clamp(b, 0.1, 1),
      );
      slot.light.position.set(pick.pos.x, pick.pos.y, pick.pos.z);
      // Native Silkroad attenuation[1] (~0.0075 in native tenths => ~0.075 in meters) yields ~18-24m radius.
      const attLinear = pick.light.attenuation?.[1] ?? 0.0075;
      slot.light.distance = THREE.MathUtils.clamp(0.18 / Math.max(0.002, attLinear), 14, 34);
      slot.light.decay = 1.4;
      slot.baseIntensity = 18.0;
      slot.light.intensity = slot.baseIntensity;
      slot.light.visible = true;
    }
  }

  private applySettings(settings: Viewer3dSettings) {
    const minFilter = settings.texture_filtering ? THREE.LinearMipmapLinearFilter : THREE.NearestFilter;
    const magFilter = settings.texture_filtering ? THREE.LinearFilter : THREE.NearestFilter;
    for (const kit of this.builtKits) {
      for (const tex of kit.textures) {
        if (tex.minFilter !== minFilter || tex.magFilter !== magFilter) {
          tex.minFilter = minFilter;
          tex.magFilter = magFilter;
          tex.needsUpdate = true;
        }
      }
    }
  }

  /** Keep the cave camera cleanly inside the chamber walls and below ceiling beams. */
  clampCameraPosition(targetPos: THREE.Vector3, desiredCamPos: THREE.Vector3): THREE.Vector3 {
    if (this.activeRoomIndex == null) return desiredCamPos;
    const colliders: THREE.Mesh[] = [];
    for (const idx of this.visibleSet) {
      const vis = this.roomVisuals.get(idx);
      if (vis?.loaded && vis.group.visible) {
        colliders.push(...vis.colliderMeshes);
      }
    }
    if (colliders.length === 0) return desiredCamPos;

    // 1. Measure local ceiling height straight above the character so the upper frustum stays below roof arches.
    const clamped = desiredCamPos.clone();
    this.camRay.set(targetPos, new THREE.Vector3(0, 1, 0));
    this.camRay.near = 0.5;
    this.camRay.far = 30;
    const ceilHits = this.camRay.intersectObjects(colliders, false);
    const maxCamY = ceilHits.length > 0
      ? Math.max(targetPos.y + 1.8, ceilHits[0].point.y - 2.35)
      : targetPos.y + 7.2;
    if (clamped.y > maxCamY) {
      clamped.y = maxCamY;
    }

    // 2. Cast center + upper-frustum + side-margin rays from target toward camera so no beam clips across viewport.
    const dir = clamped.clone().sub(targetPos);
    const maxDist = dir.length();
    if (maxDist < 0.5) return clamped;
    dir.divideScalar(maxDist);
    const upOffset = new THREE.Vector3(0, 1.35, 0);
    const probes: [THREE.Vector3, THREE.Vector3][] = [
      [targetPos, clamped],
      [targetPos.clone().add(new THREE.Vector3(0, 0.85, 0)), clamped.clone().add(upOffset)],
    ];

    let safeRatio = 1.0;
    for (const [origin, dest] of probes) {
      const pDir = dest.clone().sub(origin);
      const pDist = pDir.length();
      if (pDist < 0.5) continue;
      pDir.divideScalar(pDist);
      this.camRay.set(origin, pDir);
      this.camRay.near = 0.4;
      this.camRay.far = pDist;
      const hits = this.camRay.intersectObjects(colliders, false);
      if (hits.length > 0 && hits[0].distance < pDist - 0.3) {
        const ratio = Math.max(0.18, (hits[0].distance - 0.85) / pDist);
        if (ratio < safeRatio) safeRatio = ratio;
      }
    }

    if (safeRatio < 1.0) {
      return targetPos.clone().addScaledVector(dir, Math.max(3.2, maxDist * safeRatio));
    }
    return clamped;
  }

  tick(elapsed: number, settings: Viewer3dSettings) {
    if (!settings.dynamic_animation) return;
    for (const slot of this.pointLights) {
      if (!slot.light.visible || slot.baseIntensity <= 0) continue;
      const flicker =
        0.92 +
        Math.sin(elapsed * 6.4 + slot.phase) * 0.05 +
        Math.sin(elapsed * 13.7 + slot.phase * 2.1) * 0.03;
      slot.light.intensity = slot.baseIntensity * flicker;
    }
    for (const vis of this.roomVisuals.values()) {
      if (!vis.group.visible) continue;
      for (const flame of vis.flameNodes) {
        const pulseY = 0.92 + Math.sin(elapsed * 8.2 + flame.phase) * 0.1;
        const pulseXZ = 0.96 + Math.cos(elapsed * 5.8 + flame.phase) * 0.05;
        flame.mesh.scale.set(
          flame.baseScale.x * pulseXZ,
          flame.baseScale.y * pulseY,
          flame.baseScale.z * pulseXZ,
        );
      }
    }
  }

  dispose() {
    this.disposed = true;
    this.group.removeFromParent();
    for (const kit of this.builtKits) {
      for (const part of kit.parts) {
        part.geometry.dispose();
        part.material.dispose();
      }
    }
    this.builtKits.length = 0;
    this.kitCache.clear();
    this.roomVisuals.clear();
    this.roomByIndex.clear();
  }
}

export { NATIVE_TO_WORLD };
