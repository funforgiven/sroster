import * as THREE from "three";
import { NATIVE_TO_WORLD, placedObjectPosition, sectorOrigin } from "./coordinates.ts";
import type { Region3dBundle, StaticSceneryMesh3d } from "./types";

export function decodeBase64(value: string, maxBytes: number): DataView | null {
  if (typeof value !== "string" || value.length > 4 * Math.ceil(maxBytes / 3)) return null;
  try {
    const decoded = atob(value);
    if (decoded.length > maxBytes) return null;
    const bytes = Uint8Array.from(decoded, (character) => character.charCodeAt(0));
    return new DataView(bytes.buffer);
  } catch {
    return null;
  }
}

export function sceneryGeometry(mesh: StaticSceneryMesh3d): THREE.BufferGeometry | null {
  const stride = 32; // Three position floats, three normal floats, and two UV floats.
  const vertices = decodeBase64(mesh.vertices, 65536 * stride);
  const faces = decodeBase64(mesh.indices, 131072 * 6);
  if (!vertices?.byteLength || !faces?.byteLength || vertices.byteLength % stride || faces.byteLength % 6) return null;

  const count = vertices.byteLength / stride;
  const positions = new Float32Array(count * 3);
  const normals = new Float32Array(count * 3);
  const uvs = new Float32Array(count * 2);
  for (let i = 0; i < count; i++) {
    const at = i * stride;
    // Scene X and height agree with native axes. Scene Z points in the opposite direction.
    positions[i * 3] = vertices.getFloat32(at, true) * NATIVE_TO_WORLD;
    positions[i * 3 + 1] = vertices.getFloat32(at + 4, true) * NATIVE_TO_WORLD;
    positions[i * 3 + 2] = -vertices.getFloat32(at + 8, true) * NATIVE_TO_WORLD;
    normals[i * 3] = vertices.getFloat32(at + 12, true);
    normals[i * 3 + 1] = vertices.getFloat32(at + 16, true);
    normals[i * 3 + 2] = -vertices.getFloat32(at + 20, true);
    uvs[i * 2] = vertices.getFloat32(at + 24, true);
    uvs[i * 2 + 1] = 1 - vertices.getFloat32(at + 28, true);
  }
  if (!positions.every(Number.isFinite) || !normals.every(Number.isFinite) || !uvs.every(Number.isFinite)) return null;

  const indices = new Uint16Array(faces.byteLength / 2);
  for (let i = 0; i < indices.length; i += 3) {
    // Reflecting the third axis also reverses triangle winding.
    indices[i] = faces.getUint16(i * 2, true);
    indices[i + 1] = faces.getUint16(i * 2 + 4, true);
    indices[i + 2] = faces.getUint16(i * 2 + 2, true);
  }
  if (indices.some((index) => index >= count)) return null;

  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  geometry.setAttribute("normal", new THREE.BufferAttribute(normals, 3));
  geometry.setAttribute("uv", new THREE.BufferAttribute(uvs, 2));
  geometry.setIndex(new THREE.BufferAttribute(indices, 1));
  return geometry;
}

function boundedPng(value: unknown): value is string {
  if (typeof value !== "string" || !value.startsWith("iVBORw0KGgo") || value.length > 4 * Math.ceil((128 * 1024) / 3)) return false;
  const header = decodeBase64(value.slice(0, 32), 24);
  if (!header || header.byteLength !== 24 || header.getUint32(12) !== 0x49484452) return false;
  return [header.getUint32(16), header.getUint32(20)].every((edge) => edge > 0 && edge <= 1024);
}

export function addNativeScenery(group: THREE.Group, bundle: Region3dBundle): THREE.Texture[] {
  const scenery = bundle.scenery;
  if (!scenery?.models || !scenery.textures) return [];
  const textures = new Map<string, THREE.Texture>();
  const loader = new THREE.TextureLoader();
  const placements = new Map<string, THREE.Matrix4[]>();
  const anchor = { ...sectorOrigin(bundle.region), z: 0 };
  for (const object of bundle.objects ?? []) {
    const resource = object.resource;
    if (!resource || !Object.hasOwn(scenery.models, resource) || !Array.isArray(scenery.models[resource])) continue;
    const point = placedObjectPosition(object, bundle.region, anchor);
    if (![point.x, point.y, point.z, object.yaw].every(Number.isFinite)) continue;
    const transforms = placements.get(resource) ?? [];
    transforms.push(new THREE.Matrix4().makeRotationY(object.yaw).setPosition(point.x, point.y, point.z));
    placements.set(resource, transforms);
  }

  for (const [resource, transforms] of placements) {
    for (const part of scenery.models[resource]) {
      if (!part || typeof part !== "object") continue;
      const geometry = sceneryGeometry(part);
      if (!geometry) continue;
      let map: THREE.Texture | null = null;
      const key = part.texture;
      const png = key && Object.hasOwn(scenery.textures, key) ? scenery.textures[key] : null;
      if (key && boundedPng(png)) {
        map = textures.get(key) ?? loader.load(`data:image/png;base64,${png}`);
        map.colorSpace = THREE.SRGBColorSpace;
        map.wrapS = map.wrapT = THREE.RepeatWrapping;
        textures.set(key, map);
      }
      const alphaBlend = Boolean(part.alpha_blend);
      const doubleSided = part.double_sided ?? true;
      const material = new THREE.MeshStandardMaterial({
        color: map
          ? 0xffffff
          : Array.isArray(part.diffuse) && part.diffuse.length === 3 && part.diffuse.every(Number.isFinite)
            ? new THREE.Color(part.diffuse[0], part.diffuse[1], part.diffuse[2])
            : 0xa6a6a6,
        map,
        transparent: alphaBlend,
        depthWrite: !alphaBlend,
        alphaTest: !alphaBlend && (part.alpha_test || map) ? 0.45 : 0,
        roughness: 0.9,
        side: doubleSided ? THREE.DoubleSide : THREE.FrontSide,
      });
      const instances = new THREE.InstancedMesh(geometry, material, transforms.length);
      transforms.forEach((transform, index) => instances.setMatrixAt(index, transform));
      instances.instanceMatrix.needsUpdate = true;
      instances.receiveShadow = true;
      group.add(instances);
    }
  }
  return [...textures.values()];
}
