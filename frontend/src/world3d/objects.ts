import * as THREE from "three";
import { NATIVE_TO_WORLD, isCaveRegion, sectorOrigin } from "./coordinates";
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
  private portalsGroup = new THREE.Group();
  private foliageNodes: { mesh: THREE.Object3D; baseRotZ: number; phase: number }[] = [];
  private portalVisuals: PortalVisual[] = [];
  private builtKey = "";

  constructor(private readonly scene: THREE.Scene) {
    this.group.name = "world-objects";
    this.group.add(this.sceneryGroup, this.portalsGroup);
    scene.add(this.group);
  }

  sync(
    snapshot: Scene3dSnapshot,
    bundle: Region3dBundle | null,
    anchor: { x: number; y: number; z: number },
    terrain: TerrainSystem,
    settings: Viewer3dSettings,
  ) {
    const region = snapshot.character.region ?? 0;
    const sceneryKey = `${region}:${bundle ? bundle.objects?.length ?? 0 : "proc"}:${Math.round(anchor.x / 48)},${Math.round(anchor.y / 48)}`;
    if (this.builtKey !== sceneryKey) {
      this.builtKey = sceneryKey;
      this.rebuildScenery(region, bundle, anchor, terrain);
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
    this.clearGroup(this.sceneryGroup);
    this.foliageNodes = [];
    if (isCaveRegion(region)) return;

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
      const origin = sectorOrigin(bundle.region);
      for (const obj of bundle.objects.slice(0, 140)) {
        const wx = origin.x + obj.x * NATIVE_TO_WORLD;
        const wy = origin.y + obj.y * NATIVE_TO_WORLD;
        const sx = wx - anchor.x;
        const sz = -(wy - anchor.y);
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
    this.sceneryGroup.traverse((obj) => {
      if (obj instanceof THREE.Mesh) {
        obj.castShadow = cast;
      }
    });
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
    while (grp.children.length > 0) {
      const child = grp.children.pop()!;
      child.traverse((obj) => {
        if (obj instanceof THREE.Mesh) {
          obj.geometry.dispose();
          if (Array.isArray(obj.material)) obj.material.forEach((m) => m.dispose());
          else obj.material.dispose();
        }
      });
    }
  }

  dispose() {
    this.clearGroup(this.sceneryGroup);
    this.clearGroup(this.portalsGroup);
    this.scene.remove(this.group);
  }
}
