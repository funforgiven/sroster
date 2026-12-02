import * as THREE from "three";
import { NATIVE_TO_WORLD, cavePlacementToScene, type Vec3 } from "./coordinates.ts";
import { decodeBase64 } from "./scenery.ts";
import type { CaveRoom3d, CaveWalkMesh3d, Region3dBundle } from "./types";

// Allow for the character's reported Z to differ slightly from the supporting triangle.
const STANDING_RANGE = 4;
// On Donwhang's lowest floor phBot can report roughly nine units below the
// mesh. Qualify that recovery on the lowest native floor only.
const LOWEST_FLOOR_RECOVERY = 12;

function floorGeometry(mesh: CaveWalkMesh3d): THREE.BufferGeometry | null {
  const vertices = decodeBase64(mesh.vertices, 65536 * 12);
  const faces = decodeBase64(mesh.indices, 65535 * 6);
  if (!vertices?.byteLength || !faces?.byteLength || vertices.byteLength % 12 || faces.byteLength % 6) return null;

  const positions = new Float32Array(vertices.byteLength / 4);
  for (let i = 0; i < positions.length; i += 3) {
    positions[i] = vertices.getFloat32(i * 4, true) * NATIVE_TO_WORLD;
    positions[i + 1] = vertices.getFloat32(i * 4 + 8, true) * NATIVE_TO_WORLD;
    positions[i + 2] = -vertices.getFloat32(i * 4 + 4, true) * NATIVE_TO_WORLD;
  }
  const indices = new Uint16Array(faces.byteLength / 2);
  for (let i = 0; i < indices.length; i++) indices[i] = faces.getUint16(i * 2, true);
  if (!positions.every(Number.isFinite) || indices.some((index) => index >= positions.length / 3)) return null;

  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  geometry.setIndex(new THREE.BufferAttribute(indices, 1));
  geometry.computeVertexNormals();
  geometry.computeBoundingBox();
  return geometry;
}

interface RoomFloor {
  room: CaveRoom3d;
  mesh: THREE.Mesh;
}

export class CaveFloor {
  readonly group = new THREE.Group();
  private readonly geometries = new Map<string, THREE.BufferGeometry>();
  private readonly floors = new Map<number, RoomFloor>();
  private readonly material = new THREE.MeshStandardMaterial({ color: 0x50495b, roughness: 0.94, side: THREE.DoubleSide });
  private readonly ray = new THREE.Raycaster(undefined, new THREE.Vector3(0, -1, 0));
  private readonly lowestFloor: number;
  private active: THREE.Mesh[] = [];
  private standingY: number | null = null;
  private _standingRoomIndex: number | null = null;
  private readonly anchor: Vec3;

  get standingRoomIndex(): number | null {
    return this._standingRoomIndex;
  }

  /** Hide grey fallback triangles once native textured room meshes load while keeping raycast picking intact. */
  setFallbackVisible(visible: boolean) {
    const transparent = !visible;
    if (this.material.colorWrite === visible && this.material.transparent === transparent) return;
    this.material.colorWrite = visible;
    this.material.depthWrite = visible;
    this.material.transparent = transparent;
    this.material.opacity = visible ? 1 : 0;
    this.material.needsUpdate = true;
  }

  constructor(bundle: Region3dBundle, anchor: Vec3) {
    this.anchor = anchor;
    const rooms = bundle.rooms ?? [];
    this.lowestFloor = rooms.reduce((lowest, room) => Math.min(lowest, room.floor), Infinity);
    const walkMeshes = bundle.walk_meshes;
    if (!walkMeshes) return;
    const unavailable = new Set<string>();
    for (const room of rooms) {
      if (!Object.hasOwn(walkMeshes, room.asset) || unavailable.has(room.asset)) continue;
      const point = cavePlacementToScene(bundle.region, room, anchor);
      if (![point.x, point.y, point.z, room.yaw].every(Number.isFinite)) continue;
      const geometry = this.geometries.get(room.asset) ?? floorGeometry(walkMeshes[room.asset]);
      if (!geometry) {
        unavailable.add(room.asset);
        continue;
      }
      this.geometries.set(room.asset, geometry);
      const mesh = new THREE.Mesh(geometry, this.material);
      mesh.position.set(point.x, point.y, point.z);
      mesh.rotation.y = room.yaw;
      mesh.userData.roomIndex = room.index;
      mesh.receiveShadow = true;
      this.group.add(mesh);
      this.floors.set(room.index, { room, mesh });
    }
    this.group.updateMatrixWorld(true);
  }

  select(x: number | null, y: number | null, z: number | null | undefined): THREE.Mesh[] {
    this.active = [];
    this.standingY = null;
    this._standingRoomIndex = null;
    if (x == null || y == null || z == null || ![x, y, z].every(Number.isFinite)) return this.active;
    const hit = this.supportAt(x, y, z - this.anchor.z, [...this.floors.values()].map(({ mesh }) => mesh));
    const floor = hit && this.floors.get(hit.object.userData.roomIndex);
    if (!hit || !floor) return this.active;
    this._standingRoomIndex = floor.room.index;
    this.standingY = hit.point.y;
    this.active = [floor.mesh];
    for (const index of new Set(floor.room.connected)) {
      const adjacent = this.floors.get(index);
      if (adjacent && adjacent !== floor) this.active.push(adjacent.mesh);
    }
    const visible = new Set([floor.room.index, ...floor.room.connected, ...(floor.room.visible ?? [])]);
    for (const [index, candidate] of this.floors) candidate.mesh.visible = visible.has(index);
    return this.active;
  }

  heightAt(x: number, y: number, worldZ?: number | null): number | undefined {
    const sceneY = typeof worldZ === "number" && Number.isFinite(worldZ)
      ? worldZ - this.anchor.z : this.standingY;
    if (sceneY == null) return undefined;
    return this.supportAt(x, y, sceneY, this.active)?.point.y;
  }

  private supportAt(x: number, y: number, sceneY: number, meshes: THREE.Mesh[]) {
    this.ray.ray.origin.set(x - this.anchor.x, sceneY + LOWEST_FLOOR_RECOVERY, this.anchor.y - y);
    const hits = this.ray.intersectObjects(meshes, false);
    const nearest = hits.reduce<THREE.Intersection | undefined>((best, hit) =>
      !best || Math.abs(hit.point.y - sceneY) < Math.abs(best.point.y - sceneY) ? hit : best,
    undefined);
    if (nearest && Math.abs(nearest.point.y - sceneY) <= STANDING_RANGE) return nearest;

    // Rays are ordered from top to bottom. A gap above a lower surface is
    // not evidence that the actor belongs on the next storey.
    const lowest = hits.at(-1);
    if (lowest && lowest.point.y > sceneY
      && this.floors.get(lowest.object.userData.roomIndex)?.room.floor === this.lowestFloor) {
      return lowest;
    }
    return undefined;
  }

  dispose() {
    this.group.removeFromParent();
    this.group.clear();
    this.active = [];
    this.floors.clear();
    this.geometries.forEach((geometry) => geometry.dispose());
    this.geometries.clear();
    this.material.dispose();
  }
}
