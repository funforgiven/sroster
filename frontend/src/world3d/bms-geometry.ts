import * as THREE from "three";
import { NATIVE_TO_WORLD } from "./coordinates.ts";
import { decodeBase64 } from "./scenery.ts";
import type {
  AnimationClip3d,
  ModelPart3d,
  Skeleton3d,
} from "./types.ts";

/** Convert a Joymax LH quaternion (x, y, z, w) into Three.js RH space under Z-negation. */
export function convertSilkroadQuaternion(
  qx: number,
  qy: number,
  qz: number,
  qw: number,
): [number, number, number, number] {
  const len = Math.hypot(qx, qy, qz, qw);
  if (!Number.isFinite(len) || len < 1e-8) return [0, 0, 0, 1];
  const inv = 1 / len;
  return [-qx * inv, -qy * inv, qz * inv, qw * inv];
}

/** Convert a Joymax LH native position into Three.js RH meters (1/10th scale, Z negated). */
export function convertSilkroadPosition(
  x: number,
  y: number,
  z: number,
): [number, number, number] {
  return [x * NATIVE_TO_WORLD, y * NATIVE_TO_WORLD, -z * NATIVE_TO_WORLD];
}

export interface BuiltSkeleton {
  skeleton: THREE.Skeleton;
  bones: THREE.Bone[];
  rootBones: THREE.Bone[];
  boneByName: Map<string, THREE.Bone>;
  boneIndexByName: Map<string, number>;
}

/** Assemble a Three.js Skeleton hierarchy from a decoded Silkroad JMXVBSK skeleton. */
export function buildSkeleton(skel: Skeleton3d): BuiltSkeleton | null {
  if (!skel?.bones?.length) return null;
  const bones: THREE.Bone[] = [];
  const boneByName = new Map<string, THREE.Bone>();
  const boneIndexByName = new Map<string, number>();

  for (let i = 0; i < skel.bones.length; i++) {
    const def = skel.bones[i];
    if (!def?.name || !Array.isArray(def.rotation) || !Array.isArray(def.position)) continue;
    const bone = new THREE.Bone();
    // Sanitize Joymax bone names like "[root]" so THREE.PropertyBinding parses animation tracks cleanly.
    const clean = THREE.PropertyBinding.sanitizeNodeName(def.name) || `bone_${i}`;
    bone.name = clean;
    const [tx, ty, tz] = convertSilkroadPosition(def.position[0], def.position[1], def.position[2]);
    const [qx, qy, qz, qw] = convertSilkroadQuaternion(
      def.rotation[0],
      def.rotation[1],
      def.rotation[2],
      def.rotation[3],
    );
    if ([tx, ty, tz, qx, qy, qz, qw].every(Number.isFinite)) {
      bone.position.set(tx, ty, tz);
      bone.quaternion.set(qx, qy, qz, qw);
    }
    boneIndexByName.set(def.name, bones.length);
    boneByName.set(def.name, bone);
    bones.push(bone);
  }
  if (bones.length === 0) return null;

  const rootBones: THREE.Bone[] = [];
  for (const def of skel.bones) {
    const bone = boneByName.get(def.name);
    if (!bone) continue;
    const parent = def.parent ? boneByName.get(def.parent) : undefined;
    if (parent && parent !== bone) {
      parent.add(bone);
    } else {
      rootBones.push(bone);
    }
  }

  for (const root of rootBones) {
    root.updateMatrixWorld(true);
  }
  const inverses = bones.map((bone) => bone.matrixWorld.clone().invert());
  const skeleton = new THREE.Skeleton(bones, inverses);
  return { skeleton, bones, rootBones, boneByName, boneIndexByName };
}

/** Build a BufferGeometry for a decoded BMS model part (static, lightmapped uv1, and/or skinned). */
export function buildPartGeometry(
  part: ModelPart3d,
  boneIndexByName?: Map<string, number>,
): { geometry: THREE.BufferGeometry; skinned: boolean } | null {
  const stride = 32;
  const vertices = decodeBase64(part.vertices, 65536 * stride);
  const faces = decodeBase64(part.indices, 131072 * 6);
  if (!vertices?.byteLength || !faces?.byteLength || vertices.byteLength % stride || faces.byteLength % 6) {
    return null;
  }

  const count = vertices.byteLength / stride;
  const positions = new Float32Array(count * 3);
  const normals = new Float32Array(count * 3);
  const uvs = new Float32Array(count * 2);

  for (let i = 0; i < count; i++) {
    const at = i * stride;
    positions[i * 3] = vertices.getFloat32(at, true) * NATIVE_TO_WORLD;
    positions[i * 3 + 1] = vertices.getFloat32(at + 4, true) * NATIVE_TO_WORLD;
    positions[i * 3 + 2] = -vertices.getFloat32(at + 8, true) * NATIVE_TO_WORLD;
    normals[i * 3] = vertices.getFloat32(at + 12, true);
    normals[i * 3 + 1] = vertices.getFloat32(at + 16, true);
    normals[i * 3 + 2] = -vertices.getFloat32(at + 20, true);
    uvs[i * 2] = vertices.getFloat32(at + 24, true);
    uvs[i * 2 + 1] = 1 - vertices.getFloat32(at + 28, true);
  }
  if (!positions.every(Number.isFinite) || !normals.every(Number.isFinite) || !uvs.every(Number.isFinite)) {
    return null;
  }

  const indices = new Uint16Array(faces.byteLength / 2);
  for (let i = 0; i < indices.length; i += 3) {
    indices[i] = faces.getUint16(i * 2, true);
    indices[i + 1] = faces.getUint16(i * 2 + 4, true);
    indices[i + 2] = faces.getUint16(i * 2 + 2, true);
  }
  if (indices.some((idx) => idx >= count)) return null;

  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  geometry.setAttribute("normal", new THREE.BufferAttribute(normals, 3));
  geometry.setAttribute("uv", new THREE.BufferAttribute(uvs, 2));
  geometry.setIndex(new THREE.BufferAttribute(indices, 1));

  // Three.js r152+ reads MeshStandardMaterial.lightMap from attribute "uv1" (channel 1).
  if (part.uv2) {
    const uv2Raw = decodeBase64(part.uv2, count * 8);
    if (uv2Raw && uv2Raw.byteLength === count * 8) {
      const uv1 = new Float32Array(count * 2);
      for (let i = 0; i < count; i++) {
        uv1[i * 2] = uv2Raw.getFloat32(i * 8, true);
        uv1[i * 2 + 1] = 1 - uv2Raw.getFloat32(i * 8 + 4, true);
      }
      if (uv1.every(Number.isFinite)) {
        geometry.setAttribute("uv1", new THREE.BufferAttribute(uv1, 2));
      }
    }
  }

  let skinned = false;
  if (part.skin && part.bones?.length && boneIndexByName && boneIndexByName.size > 0) {
    const skinRaw = decodeBase64(part.skin, count * 6);
    if (skinRaw && skinRaw.byteLength === count * 6) {
      const localToGlobal = part.bones.map((name) => boneIndexByName.get(name) ?? 0);
      const skinIndices = new Uint16Array(count * 4);
      const skinWeights = new Float32Array(count * 4);
      for (let i = 0; i < count; i++) {
        const at = i * 6;
        const b0 = skinRaw.getUint8(at);
        const w0Raw = skinRaw.getUint16(at + 1, true);
        const b1 = skinRaw.getUint8(at + 3);
        const w1Raw = skinRaw.getUint16(at + 4, true);

        const g0 = b0 < localToGlobal.length ? localToGlobal[b0] : 0;
        const g1 = b1 < localToGlobal.length ? localToGlobal[b1] : g0;
        let w0 = b0 === 255 ? 0 : w0Raw / 65535;
        let w1 = b1 === 255 ? 0 : w1Raw / 65535;
        const total = w0 + w1;
        if (total > 1e-5) {
          w0 /= total;
          w1 /= total;
        } else {
          w0 = 1;
          w1 = 0;
        }
        skinIndices[i * 4] = g0;
        skinIndices[i * 4 + 1] = g1;
        skinWeights[i * 4] = w0;
        skinWeights[i * 4 + 1] = w1;
      }
      geometry.setAttribute("skinIndex", new THREE.Uint16BufferAttribute(skinIndices, 4));
      geometry.setAttribute("skinWeight", new THREE.Float32BufferAttribute(skinWeights, 4));
      skinned = true;
    }
  }

  geometry.computeBoundingBox();
  geometry.computeBoundingSphere();
  return { geometry, skinned };
}

/** Convert a decoded JMXVBAN animation clip into a Three.js AnimationClip bound by bone name. */
export function buildAnimationClip(
  clip: AnimationClip3d,
  boneByName: Map<string, THREE.Bone>,
): THREE.AnimationClip | null {
  if (!clip?.times?.length || !clip.tracks?.length) return null;
  const timesSec = clip.times.map((ms) => ms / 1000);
  const keyCount = timesSec.length;
  const tracks: THREE.KeyframeTrack[] = [];

  for (const track of clip.tracks) {
    const bone = track.bone ? boneByName.get(track.bone) : undefined;
    if (!bone || track.count !== keyCount) continue;
    const raw = decodeBase64(track.keys, keyCount * 28);
    if (!raw || raw.byteLength !== keyCount * 28) continue;

    const quats = new Float32Array(keyCount * 4);
    const positions = new Float32Array(keyCount * 3);
    let ok = true;
    let prevQ: [number, number, number, number] | null = null;

    for (let k = 0; k < keyCount; k++) {
      const at = k * 28;
      const qx = raw.getFloat32(at, true);
      const qy = raw.getFloat32(at + 4, true);
      const qz = raw.getFloat32(at + 8, true);
      const qw = raw.getFloat32(at + 12, true);
      const tx = raw.getFloat32(at + 16, true);
      const ty = raw.getFloat32(at + 20, true);
      const tz = raw.getFloat32(at + 24, true);

      let [cx, cy, cz, cw] = convertSilkroadQuaternion(qx, qy, qz, qw);
      const [px, py, pz] = convertSilkroadPosition(tx, ty, tz);
      if (![cx, cy, cz, cw, px, py, pz].every(Number.isFinite)) {
        ok = false;
        break;
      }
      // Enforce shortest-arc quaternion hemisphere continuity across consecutive frames.
      if (prevQ && prevQ[0] * cx + prevQ[1] * cy + prevQ[2] * cz + prevQ[3] * cw < 0) {
        cx = -cx;
        cy = -cy;
        cz = -cz;
        cw = -cw;
      }
      prevQ = [cx, cy, cz, cw];
      quats[k * 4] = cx;
      quats[k * 4 + 1] = cy;
      quats[k * 4 + 2] = cz;
      quats[k * 4 + 3] = cw;
      positions[k * 3] = px;
      positions[k * 3 + 1] = py;
      positions[k * 3 + 2] = pz;
    }

    if (!ok) continue;
    tracks.push(new THREE.QuaternionKeyframeTrack(`${bone.name}.quaternion`, timesSec, quats));
    tracks.push(new THREE.VectorKeyframeTrack(`${bone.name}.position`, timesSec, positions));
  }

  if (tracks.length === 0) return null;
  const duration = Math.max(0.05, clip.duration_ms > 0 ? clip.duration_ms / 1000 : timesSec[keyCount - 1]);
  return new THREE.AnimationClip(clip.name || "anim", duration, tracks);
}
