import * as THREE from "three";
import type { World3dAssetManager } from "./asset-manager";
import { isCaveRegion, placedObjectPosition, sectorOrigin, type Vec3 } from "./coordinates";
import { addNativeScenery } from "./scenery";
import type { TerrainSystem } from "./terrain";
import type { Region3dBundle, Scene3dSnapshot, Teleport3d, Viewer3dSettings } from "./types";

interface PortalVisual {
  group: THREE.Group;
  vortex: THREE.Mesh;
  ring: THREE.Mesh;
  teleport: Teleport3d;
}

export class WorldObjectsSystem {
  readonly group = new THREE.Group();
  readonly interactivePortals: THREE.Object3D[] = [];

  private sceneryGroup = new THREE.Group();
  private neighborSceneryGroup = new THREE.Group();
  private neighborScenery = new Map<number, { group: THREE.Group; bundle: Region3dBundle; textures: THREE.Texture[] }>();
  private portalsGroup = new THREE.Group();
  private foliageNodes: { mesh: THREE.Object3D; baseRotZ: number; phase: number }[] = [];
  private portalVisuals: PortalVisual[] = [];
  private builtRegion: number | null = null;
  private builtBundle: Region3dBundle | null = null;
  private builtAnchor: Vec3 | null = null;
  private sceneryTextures: THREE.Texture[] = [];
  private assetManager: World3dAssetManager | null = null;

  constructor(private readonly scene: THREE.Scene) {
    this.group.name = "world-objects";
    this.group.add(this.sceneryGroup, this.neighborSceneryGroup, this.portalsGroup);
    scene.add(this.group);
  }

  setAssetManager(manager: World3dAssetManager | null) {
    if (this.assetManager === manager) return;
    this.assetManager = manager;
    this.builtBundle = null;
  }

  updateNeighborRegions(bundles: Map<number, Region3dBundle>, anchor: Vec3, settings: Viewer3dSettings) {
    if (this.builtRegion !== null && isCaveRegion(this.builtRegion)) {
      this.clearNeighborScenery();
      return;
    }
    const activeSet = new Set<number>();
    for (const [regId, bundle] of bundles) {
      if (regId === this.builtRegion || bundle.area !== "outdoor" || !bundle.scenery) continue;
      activeSet.add(regId);
      const existing = this.neighborScenery.get(regId);
      if (existing && existing.bundle === bundle) {
        const origin = sectorOrigin(bundle.region);
        existing.group.position.set(origin.x - anchor.x, -anchor.z, anchor.y - origin.y);
        continue;
      }
      if (existing) {
        this.disposeNeighborEntry(existing);
        this.neighborScenery.delete(regId);
      }
      const grp = new THREE.Group();
      const textures = addNativeScenery(grp, bundle, this.assetManager);
      const origin = sectorOrigin(bundle.region);
      grp.position.set(origin.x - anchor.x, -anchor.z, anchor.y - origin.y);
      this.neighborSceneryGroup.add(grp);
      this.neighborScenery.set(regId, { group: grp, bundle, textures });
    }
    for (const [regId, entry] of this.neighborScenery) {
      if (!activeSet.has(regId)) {
        this.disposeNeighborEntry(entry);
        this.neighborScenery.delete(regId);
      }
    }
    this.applyShadows(settings);
  }

  private disposeNeighborEntry(entry: { group: THREE.Group; textures: THREE.Texture[] }) {
    this.neighborSceneryGroup.remove(entry.group);
    this.clearGroup(entry.group);
    entry.textures.forEach((t) => t.dispose());
  }

  private clearNeighborScenery() {
    for (const entry of this.neighborScenery.values()) {
      this.disposeNeighborEntry(entry);
    }
    this.neighborScenery.clear();
  }

  sync(
    snapshot: Scene3dSnapshot,
    bundle: Region3dBundle | null,
    anchor: { x: number; y: number; z: number },
    terrain: TerrainSystem,
    settings: Viewer3dSettings,
  ) {
    const region = snapshot.character.region ?? 0;
    if (this.builtRegion !== region || this.builtBundle !== bundle || (!bundle?.scenery && this.builtAnchor !== anchor)) {
      this.builtRegion = region;
      this.builtBundle = bundle;
      this.builtAnchor = anchor;
      this.rebuildScenery(region, bundle, anchor, terrain);
    }
    if (bundle?.scenery) {
      const origin = sectorOrigin(bundle.region);
      this.sceneryGroup.position.set(origin.x - anchor.x, -anchor.z, anchor.y - origin.y);
      const filter = settings.texture_filtering;
      for (const texture of this.sceneryTextures) {
        const min = filter ? THREE.LinearMipmapLinearFilter : THREE.NearestFilter;
        const mag = filter ? THREE.LinearFilter : THREE.NearestFilter;
        if (texture.minFilter !== min || texture.magFilter !== mag) {
          texture.minFilter = min;
          texture.magFilter = mag;
          texture.needsUpdate = true;
        }
      }
    }

    this.syncPortals(snapshot.teleports, anchor, terrain);
    this.applyShadows(settings);
  }

  private rebuildScenery(
    region: number,
    bundle: Region3dBundle | null,
    anchor: { x: number; y: number; z: number },
    terrain: TerrainSystem,
  ) {
    this.clearScenery();
    this.foliageNodes = [];
    if (isCaveRegion(region)) return;
    if (bundle?.scenery) {
      this.sceneryTextures = addNativeScenery(this.sceneryGroup, bundle, this.assetManager);
      return;
    }
    if (bundle && !bundle.objects?.length) return;

    const trunkMat = new THREE.MeshStandardMaterial({ color: 0x5c4028, roughness: 0.92 });
    const leafMat = new THREE.MeshStandardMaterial({ color: 0x3b6e3c, roughness: 0.85 });
    const rockMat = new THREE.MeshStandardMaterial({ color: 0x7b7368, roughness: 0.94 });
    const stoneMat = new THREE.MeshStandardMaterial({ color: 0x9c8b70, roughness: 0.88 });

    const placeTree = (sx: number, sz: number, scale: number, phase: number) => {
      const y = terrain.sampleSceneHeight(anchor.x + sx, anchor.y - sz);
      const tree = new THREE.Group();
      tree.position.set(sx, y, sz);

      const trunk = new THREE.Mesh(new THREE.CylinderGeometry(0.24 * scale, 0.38 * scale, 3.2 * scale, 6), trunkMat);
      trunk.position.y = 1.6 * scale;
      trunk.castShadow = true;
      trunk.receiveShadow = true;
      tree.add(trunk);

      const crownA = new THREE.Mesh(new THREE.DodecahedronGeometry(1.7 * scale, 0), leafMat);
      crownA.position.y = 3.7 * scale;
      crownA.castShadow = true;
      tree.add(crownA);

      const crownB = new THREE.Mesh(new THREE.DodecahedronGeometry(1.25 * scale, 0), leafMat);
      crownB.position.set(0.65 * scale, 4.5 * scale, 0.3 * scale);
      crownB.castShadow = true;
      tree.add(crownB);

      this.sceneryGroup.add(tree);
      this.foliageNodes.push({ mesh: tree, baseRotZ: 0, phase });
    };

    const placeRock = (sx: number, sz: number, scale: number, yaw: number) => {
      const y = terrain.sampleSceneHeight(anchor.x + sx, anchor.y - sz);
      const rock = new THREE.Mesh(new THREE.DodecahedronGeometry(1.1 * scale, 0), rockMat);
      rock.scale.set(1.25, 0.72, 1.0);
      rock.position.set(sx, y + 0.45 * scale, sz);
      rock.rotation.set(0.2, yaw, 0.15);
      rock.castShadow = true;
      rock.receiveShadow = true;
      this.sceneryGroup.add(rock);
    };

    const placeStructure = (sx: number, sz: number, yaw: number) => {
      const y = terrain.sampleSceneHeight(anchor.x + sx, anchor.y - sz);
      const arch = new THREE.Group();
      arch.position.set(sx, y, sz);
      arch.rotation.y = yaw;
      const colGeo = new THREE.BoxGeometry(0.95, 5.4, 0.95);
      const left = new THREE.Mesh(colGeo, stoneMat);
      left.position.set(-2.2, 2.7, 0);
      left.castShadow = true;
      left.receiveShadow = true;
      const right = new THREE.Mesh(colGeo, stoneMat);
      right.position.set(2.2, 2.7, 0);
      right.castShadow = true;
      right.receiveShadow = true;
      const lintel = new THREE.Mesh(new THREE.BoxGeometry(6.2, 0.9, 1.25), stoneMat);
      lintel.position.set(0, 5.7, 0);
      lintel.castShadow = true;
      arch.add(left, right, lintel);
      this.sceneryGroup.add(arch);
    };

    if (bundle?.objects && bundle.objects.length > 0) {
      for (const obj of bundle.objects.slice(0, 140)) {
        const { x: sx, z: sz } = placedObjectPosition(obj, bundle.region, anchor);
        if (Math.hypot(sx, sz) > 130) continue;
        const res = (obj.resource ?? "").toLowerCase();
        if (res.includes("tree") || res.includes("wood") || res.includes("plant") || res.includes("nature")) {
          placeTree(sx, sz, obj.large ? 1.35 : 1.0, obj.asset_id * 0.37);
        } else if (obj.structure || res.includes("gate") || res.includes("bldg") || res.includes("house") || res.includes("altar")) {
          placeStructure(sx, sz, obj.yaw);
        } else {
          placeRock(sx, sz, obj.large ? 1.5 : 0.95, obj.yaw);
        }
      }
    } else {
      // Deterministic Silkroad valley landmarks around the perimeter (trees, boulders, ancient stone archway)
      let seed = (region * 2654435761) >>> 0;
      const rand = () => {
        seed = (seed * 1664525 + 1013904223) >>> 0;
        return seed / 4294967296;
      };
      for (let i = 0; i < 36; i++) {
        const angle = (i / 36) * Math.PI * 2 + (rand() - 0.5) * 0.16;
        const dist = 22 + rand() * 68;
        const sx = Math.cos(angle) * dist;
        const sz = Math.sin(angle) * dist;
        if (i % 7 === 0) {
          placeRock(sx, sz, 0.9 + rand() * 0.9, rand() * Math.PI * 2);
        } else {
          placeTree(sx, sz, 0.85 + rand() * 0.55, rand() * Math.PI * 2);
        }
      }
      placeStructure(-24, -18, 0.45);
    }
  }

  private syncPortals(
    teleports: Teleport3d[],
    anchor: { x: number; y: number; z: number },
    terrain: TerrainSystem,
  ) {
    this.clearGroup(this.portalsGroup);
    this.interactivePortals.length = 0;
    this.portalVisuals = [];

    const stoneMat = new THREE.MeshStandardMaterial({ color: 0x627082, roughness: 0.65, metalness: 0.25 });
    const ringMat = new THREE.MeshStandardMaterial({
      color: 0x38d8c5,
      emissive: 0x1aa89c,
      emissiveIntensity: 0.85,
      roughness: 0.25,
      metalness: 0.6,
    });
    const vortexMat = new THREE.MeshBasicMaterial({
      color: 0x6ef0e5,
      transparent: true,
      opacity: 0.48,
      side: THREE.DoubleSide,
      blending: THREE.AdditiveBlending,
      depthWrite: false,
    });

    for (const tp of teleports) {
      const sx = tp.x - anchor.x;
      const sz = -(tp.y - anchor.y);
      const sy = typeof tp.z === "number" ? tp.z - anchor.z : terrain.sampleSceneHeight(tp.x, tp.y);

      const portal = new THREE.Group();
      portal.position.set(sx, sy, sz);

      const base = new THREE.Mesh(new THREE.CylinderGeometry(2.1, 2.4, 0.35, 16), stoneMat);
      base.position.y = 0.18;
      base.receiveShadow = true;
      portal.add(base);

      const torus = new THREE.Mesh(new THREE.TorusGeometry(1.75, 0.18, 12, 28), ringMat);
      torus.position.y = 2.3;
      portal.add(torus);

      const vortex = new THREE.Mesh(new THREE.CircleGeometry(1.58, 24), vortexMat);
      vortex.position.y = 2.3;
      portal.add(vortex);

      // Invisible generous click hitbox tagged for raycasting
      const hitbox = new THREE.Mesh(
        new THREE.CylinderGeometry(2.2, 2.2, 4.4, 12),
        new THREE.MeshBasicMaterial({ visible: false }),
      );
      hitbox.position.y = 2.2;
      hitbox.userData.pick = { kind: "teleport", teleport: tp };
      portal.add(hitbox);

      this.portalsGroup.add(portal);
      this.interactivePortals.push(hitbox);
      this.portalVisuals.push({ group: portal, vortex, ring: torus, teleport: tp });
    }
  }

  private applyShadows(settings: Viewer3dSettings) {
    const cast = settings.shadow_detail === "detail";
    for (const grp of [this.sceneryGroup, this.neighborSceneryGroup]) {
      grp.traverse((obj) => {
        if (obj instanceof THREE.Mesh) {
          obj.castShadow = cast;
        }
      });
    }
  }

  tick(elapsed: number, settings: Viewer3dSettings) {
    if (!settings.dynamic_animation) return;
    for (const node of this.foliageNodes) {
      node.mesh.rotation.z = node.baseRotZ + Math.sin(elapsed * 1.15 + node.phase) * 0.025;
    }
    for (const p of this.portalVisuals) {
      p.vortex.rotation.z = elapsed * 1.4;
      const pulse = 0.94 + Math.sin(elapsed * 2.8) * 0.06;
      p.ring.scale.set(pulse, pulse, 1);
    }
  }

  private clearGroup(grp: THREE.Group) {
    const geometries = new Set<THREE.BufferGeometry>();
    const materials = new Set<THREE.Material>();
    grp.traverse((obj) => {
      if (!(obj instanceof THREE.Mesh)) return;
      geometries.add(obj.geometry);
      if (Array.isArray(obj.material)) obj.material.forEach((material) => materials.add(material));
      else materials.add(obj.material);
      if (obj instanceof THREE.InstancedMesh) obj.dispose();
    });
    grp.clear();
    geometries.forEach((geometry) => geometry.dispose());
    materials.forEach((material) => material.dispose());
  }

  private clearScenery() {
    this.clearGroup(this.sceneryGroup);
    this.sceneryTextures.forEach((texture) => texture.dispose());
    this.sceneryTextures = [];
    this.sceneryGroup.position.set(0, 0, 0);
  }

  dispose() {
    this.clearScenery();
    this.clearNeighborScenery();
    this.clearGroup(this.portalsGroup);
    this.scene.remove(this.group);
  }
}
