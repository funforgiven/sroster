import * as THREE from "three";
import type { World3dAssetManager } from "./asset-manager.ts";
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

export function sceneryGeometry(mesh: StaticSceneryMesh3d, preserveUprightBackface = false): THREE.BufferGeometry | null {
  const stride = 32; // Three position floats, three normal floats, and two UV floats.
  const vertices = decodeBase64(mesh.vertices, 65536 * stride);
  const faces = decodeBase64(mesh.indices, 131072 * 6);
  if (!vertices?.byteLength || !faces?.byteLength || vertices.byteLength % stride || faces.byteLength % 6) return null;

  const count = vertices.byteLength / stride;
  const positions = new Float32Array(count * 3);
  const normals = new Float32Array(count * 3);
  const uvs = new Float32Array(count * 2);
  let allNormalsUp = true;
  for (let i = 0; i < count; i++) {
    const at = i * stride;
    // Scene X and height agree with native axes. Scene Z points in the opposite direction.
    positions[i * 3] = vertices.getFloat32(at, true) * NATIVE_TO_WORLD;
    positions[i * 3 + 1] = vertices.getFloat32(at + 4, true) * NATIVE_TO_WORLD;
    positions[i * 3 + 2] = -vertices.getFloat32(at + 8, true) * NATIVE_TO_WORLD;
    normals[i * 3] = vertices.getFloat32(at + 12, true);
    const ny = vertices.getFloat32(at + 16, true);
    normals[i * 3 + 1] = ny;
    normals[i * 3 + 2] = -vertices.getFloat32(at + 20, true);
    if (ny < 0.85) allNormalsUp = false;
    uvs[i * 2] = vertices.getFloat32(at + 24, true);
    uvs[i * 2 + 1] = 1 - vertices.getFloat32(at + 28, true);
  }
  if (!positions.every(Number.isFinite) || !normals.every(Number.isFinite) || !uvs.every(Number.isFinite)) return null;

  const baseCount = faces.byteLength / 2;
  const duplicate = preserveUprightBackface && allNormalsUp;
  // Silkroad grass and flower cards set all vertex normals to (0, +1, 0) for D3D9 two-sided sky
  // lighting without normal-flipping. Duplicating reversed triangles keeps gl_FrontFacing true on
  // both sides so Three.js MeshStandardMaterial does not invert (0, +1, 0) into (0, -1, 0).
  const indices = new Uint16Array(duplicate ? baseCount * 2 : baseCount);
  for (let i = 0; i < baseCount; i += 3) {
    // Reflecting the third axis also reverses triangle winding.
    const a = faces.getUint16(i * 2, true);
    const b = faces.getUint16(i * 2 + 4, true);
    const c = faces.getUint16(i * 2 + 2, true);
    indices[i] = a;
    indices[i + 1] = b;
    indices[i + 2] = c;
    if (duplicate) {
      indices[baseCount + i] = a;
      indices[baseCount + i + 1] = c;
      indices[baseCount + i + 2] = b;
    }
  }
  if (indices.some((index) => index >= count)) return null;

  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  geometry.setAttribute("normal", new THREE.BufferAttribute(normals, 3));
  geometry.setAttribute("uv", new THREE.BufferAttribute(uvs, 2));
  geometry.setIndex(new THREE.BufferAttribute(indices, 1));
  if (duplicate) geometry.userData.duplicatedBackfaces = true;
  return geometry;
}

function boundedPng(value: unknown): value is string {
  if (typeof value !== "string" || !value.startsWith("iVBORw0KGgo") || value.length > 4 * Math.ceil((128 * 1024) / 3)) return false;
  const header = decodeBase64(value.slice(0, 32), 24);
  if (!header || header.byteLength !== 24 || header.getUint32(12) !== 0x49484452) return false;
  return [header.getUint32(16), header.getUint32(20)].every((edge) => edge > 0 && edge <= 1024);
}

export function addNativeScenery(
  group: THREE.Group,
  bundle: Region3dBundle,
  assetManager?: World3dAssetManager | null,
): THREE.Texture[] {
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
    const resourceIsParticle = resource.toLowerCase().includes("/particle/");
    for (const part of scenery.models[resource]) {
      if (!part || typeof part !== "object") continue;
      const doubleSided = part.double_sided ?? true;
      const geometry = sceneryGeometry(part, doubleSided);
      if (!geometry) continue;
      const duplicatedBackfaces = Boolean(geometry.userData.duplicatedBackfaces);
      let map: THREE.Texture | null = null;
      const key = part.texture;
      const png = key && Object.hasOwn(scenery.textures, key) ? scenery.textures[key] : null;
      if (key && boundedPng(png)) {
        map = textures.get(key) ?? loader.load(`data:image/png;base64,${png}`);
        map.colorSpace = THREE.SRGBColorSpace;
        map.wrapS = map.wrapT = THREE.RepeatWrapping;
        textures.set(key, map);
      }
      const isTranslucentParticle = resourceIsParticle || Boolean(key && key.toLowerCase().includes("/particle/"));
      const material = new THREE.MeshStandardMaterial({
        color: map
          ? 0xffffff
          : Array.isArray(part.diffuse) && part.diffuse.length === 3 && part.diffuse.every(Number.isFinite)
            ? new THREE.Color(part.diffuse[0], part.diffuse[1], part.diffuse[2])
            : 0xa6a6a6,
        map,
        transparent: isTranslucentParticle,
        depthWrite: !isTranslucentParticle,
        opacity: isTranslucentParticle ? 0.85 : 1,
        alphaTest: isTranslucentParticle ? 0 : map ? 0.45 : 0,
        roughness: isTranslucentParticle ? 0.35 : 0.9,
        emissive: isTranslucentParticle ? new THREE.Color(0x526b84) : new THREE.Color(0x000000),
        emissiveIntensity: isTranslucentParticle ? 0.45 : 0,
        side: duplicatedBackfaces ? THREE.FrontSide : doubleSided ? THREE.DoubleSide : THREE.FrontSide,
      });
      // Stream any outdoor scenery texture omitted from the 4 MiB region bundle inline cache.
      if (key && !map && assetManager && assetManager.source !== "procedural") {
        void assetManager.loadTexture(key, { srgb: true, repeat: true }).then((streamed) => {
          if (!streamed) return;
          material.map = streamed;
          material.color.setHex(0xffffff);
          material.alphaTest = isTranslucentParticle ? 0 : 0.45;
          material.needsUpdate = true;
        });
      }
      const instances = new THREE.InstancedMesh(geometry, material, transforms.length);
      transforms.forEach((transform, index) => instances.setMatrixAt(index, transform));
      instances.instanceMatrix.needsUpdate = true;
      instances.receiveShadow = !isTranslucentParticle;
      if (isTranslucentParticle) instances.renderOrder = 2;
      group.add(instances);
    }
  }
  return [...textures.values()];
}
