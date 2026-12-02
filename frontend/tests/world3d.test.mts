import assert from "node:assert/strict";
import { test } from "node:test";
import * as THREE from "three";
import { copyFor, localeNames, type Locale } from "../src/lib/locale.ts";
import { assetCategory, assetCopy } from "../src/world3d/asset-copy.ts";
import { encodeAssetKeyPath } from "../src/world3d/asset-manager.ts";
import { regionAssetRequest } from "../src/world3d/asset-request.ts";
import { buildAnimationClip, buildPartGeometry, buildSkeleton } from "../src/world3d/bms-geometry.ts";
import { CaveFloor } from "../src/world3d/cave-floor.ts";
import {
  backgroundSightDistance,
  cavePlacementToScene,
  characterSightDistance,
  clampCameraOrbit,
  gameToScene,
  isCaveRegion,
  neighborRegions,
  pixelRatioForQuality,
  sampleRegionHeight,
  sceneToGame,
  sectorOrigin,
  terrainPlaneAt,
} from "../src/world3d/coordinates.ts";
import { shouldShowNameplate } from "../src/world3d/nameplates.ts";
import { addNativeScenery, sceneryGeometry } from "../src/world3d/scenery.ts";
import { terrainSurfaceUrl } from "../src/world3d/terrain-surface.ts";
import {
  applyGraphicQualityPreset,
  DEFAULT_VIEWER3D_SETTINGS,
  updateVideoDetail,
} from "../src/world3d/settings.ts";
import type { CaveRoom3d, Region3dBundle } from "../src/world3d/types.ts";

test("cave room positions use the phBot cave origin and keep native elevation", () => {
  const point = cavePlacementToScene(0x8102, { x: 50, y: 70, z: 25 }, { x: -24192, y: 192, z: 1 });
  assert.deepEqual(point, { x: 5, y: 1.5, z: -7 });
});

test("cave walking selects the observed floor and its connected rooms at overlapping XY", () => {
  const asset = "res/cave-room.bsr";
  const room = (index: number, x: number, z: number, connected: number[]): CaveRoom3d => ({
    index, asset, x, y: 0, z, yaw: 0, room: index, floor: index === 1 ? 1 : 0, connected, visible: index === 0 ? [3] : [], objects: [],
  });
  const positions = [0, 0, 0, 30, 0, 0, 0, 30, 0, 30, 30, 0];
  const vertices = Buffer.alloc(positions.length * 4);
  positions.forEach((value, index) => vertices.writeFloatLE(value, index * 4));
  const indices = Buffer.from([0, 0, 1, 0, 2, 0, 1, 0, 3, 0, 2, 0]);
  const bundle: Region3dBundle = {
    format: "sroster-world3d-region", version: 1, area: "cave", region: 0x8001,
    rooms: [room(0, 0, 70, [2]), room(1, 0, 170, []), room(2, 30, 72, [0]), room(3, 60, 72, [])],
    walk_meshes: { [asset]: { vertices: vertices.toString("base64"), indices: indices.toString("base64") } },
  };
  const anchor = { x: -24384, y: 0, z: 7 };
  const floor = new CaveFloor(bundle, anchor);
  const selected = floor.select(anchor.x + 1, 1, 7);
  assert.deepEqual(selected.map((mesh) => mesh.userData.roomIndex), [0, 2]);
  assert.equal(floor.group.children.find((mesh) => mesh.userData.roomIndex === 1)?.visible, false);
  assert.equal(floor.group.children.find((mesh) => mesh.userData.roomIndex === 3)?.visible, true);
  assert.equal(selected[0].geometry, selected[1].geometry);
  assert.ok(Math.abs(floor.heightAt(anchor.x + 4, 1)! - 0.2) < 1e-6);
  assert.equal(floor.heightAt(anchor.x + 7, 1), undefined);

  // The observed basement report can sit well below its native walk mesh.
  assert.deepEqual(floor.select(anchor.x + 1, 1, -2.44).map((mesh) => mesh.userData.roomIndex), [0, 2]);
  assert.equal(floor.heightAt(anchor.x + 1, 1, -2.44), 0);
  assert.ok(Math.abs(floor.heightAt(anchor.x + 4, 1)! - 0.2) < 1e-6);
  assert.deepEqual(floor.select(anchor.x + 1, 1, -6), []);
  assert.deepEqual(floor.select(anchor.x + 1, 1, 12), []);

  assert.deepEqual(floor.select(anchor.x + 1, 1, 17).map((mesh) => mesh.userData.roomIndex), [1]);
  // A room on an upper storey cannot qualify through the basement exception.
  assert.equal(floor.heightAt(anchor.x + 1, 1, 9), undefined);
  assert.equal(floor.heightAt(anchor.x + 1, 1, 17), 10);
  assert.deepEqual(floor.select(anchor.x + 1, 1, null), []);
  floor.dispose();
});

test("terrain image metadata matches the bounded JPEG frame before loading", () => {
  const jpeg = Buffer.from("ffd8ffc0000b080010001001011100ffd9", "hex").toString("base64");
  const surface = { jpeg, edge: 16, tile_count: 2, missing_tile_count: 0, baked_light: true };
  assert.equal(terrainSurfaceUrl(surface), `data:image/jpeg;base64,${jpeg}`);
  assert.equal(terrainSurfaceUrl({ ...surface, edge: 1537 }), null);
  assert.equal(terrainSurfaceUrl({ ...surface, edge: 17 }), null);
  assert.equal(terrainSurfaceUrl({ ...surface, jpeg: jpeg.slice(0, 8) }), null);
});

test("terrain planes use the native sector block, preserve water zero, and ignore legacy dry markers", () => {
  const region = 0x61a8;
  const origin = sectorOrigin(region);
  const bundle: Region3dBundle = {
    format: "sroster-world3d-region", version: 1, area: "outdoor", region,
    water: [
      { bx: 1, by: 2, water_type: 0, wave_type: 2, height: 15 },
      { bx: 2, by: 2, water_type: 1, wave_type: 0, height: 18 },
      { bx: 0, by: 0, water_type: 255, wave_type: 0, height: 0 },
    ],
  };
  assert.equal(terrainPlaneAt(bundle, origin.x + 32, origin.y + 64)?.water_type, 0);
  assert.equal(terrainPlaneAt(bundle, origin.x + 64, origin.y + 64)?.water_type, 1);
  assert.equal(terrainPlaneAt(bundle, origin.x, origin.y), undefined);
  assert.equal(terrainPlaneAt(bundle, origin.x + 192, origin.y + 64), undefined);
});

function sceneryTriangle() {
  const vertexFields = [
    0, 0, 0, 0, 0, 1, 0, 1,
    20, 0, 0, 0, 0, 1, 1, 1,
    0, 10, 5, 0, 0, 1, 0, 0,
  ];
  const vertices = Buffer.alloc(vertexFields.length * 4);
  vertexFields.forEach((value, index) => vertices.writeFloatLE(value, index * 4));
  const indices = Buffer.from([0, 0, 1, 0, 2, 0]);
  return { vertices: vertices.toString("base64"), indices: indices.toString("base64") };
}

test("native scenery geometry preserves heights and UVs across scene axis reflection", () => {
  const part = sceneryTriangle();
  const geometry = sceneryGeometry(part);
  assert.ok(geometry);
  assert.deepEqual(Array.from(geometry.getAttribute("position").array, (n) => n || 0), [0, 0, 0, 2, 0, 0, 0, 1, -0.5]);
  assert.equal(geometry.getAttribute("normal").getZ(0), -1);
  assert.deepEqual(Array.from(geometry.getAttribute("uv").array), [0, 0, 1, 0, 0, 1]);
  assert.deepEqual(Array.from(geometry.getIndex()!.array), [0, 2, 1]);
  assert.equal(sceneryGeometry({ ...part, indices: Buffer.from([0, 0, 3, 0, 2, 0]).toString("base64") }), null);
  geometry.dispose();

  // Upright foliage cards (normal = 0, +1, 0) duplicate reversed triangles so both faces stay FrontSide.
  const uprightFields = [
    0, 0, 0, 0, 1, 0, 0, 1,
    10, 0, 0, 0, 1, 0, 1, 1,
    0, 10, 0, 0, 1, 0, 0, 0,
  ];
  const uprightBuf = Buffer.alloc(uprightFields.length * 4);
  uprightFields.forEach((value, index) => uprightBuf.writeFloatLE(value, index * 4));
  const uprightGeom = sceneryGeometry(
    { vertices: uprightBuf.toString("base64"), indices: Buffer.from([0, 0, 1, 0, 2, 0]).toString("base64") },
    true,
  );
  assert.ok(uprightGeom);
  assert.equal(uprightGeom.userData.duplicatedBackfaces, true);
  assert.deepEqual(Array.from(uprightGeom.getIndex()!.array), [0, 2, 1, 0, 1, 2]);
  uprightGeom.dispose();
});

test("scenery instances use the owned sector, native height and yaw for each placement", () => {
  const region = 0x4a3a;
  const resource = "res/sample.bsr";
  const object = { asset_id: 9, uid: 8, x: 50, y: 70, z: 25, yaw: Math.PI / 2, large: true, structure: true, resource };
  const bundle: Region3dBundle = {
    format: "sroster-world3d-region", version: 1, area: "outdoor", region,
    objects: [object, { ...object, region: region + 1 }, { ...object, resource: "res/unavailable.bsr" }],
    scenery: { models: { [resource]: [sceneryTriangle()] }, textures: {} },
  };
  const group = new THREE.Group();
  assert.deepEqual(addNativeScenery(group, bundle), []);
  assert.equal(group.children.length, 1);
  const instances = group.children[0];
  assert.ok(instances instanceof THREE.InstancedMesh);
  assert.equal(instances.count, 2);
  const transform = new THREE.Matrix4();
  instances.getMatrixAt(1, transform);
  assert.deepEqual(new THREE.Vector3().setFromMatrixPosition(transform).toArray(), [197, 2.5, -7]);
  const rotated = new THREE.Vector3(2, 0, 0).applyMatrix4(transform);
  assert.ok(rotated.distanceTo(new THREE.Vector3(197, 2.5, -9)) < 1e-6);
  instances.dispose();
  instances.geometry.dispose();
  assert.ok(instances.material instanceof THREE.Material);
  instances.material.dispose();
});

test("cold region demand and explicit retry use the asset queue protocol", () => {
  const initial = { region: 25038, assets: [{ kind: "region", key: "region-0x61ce" }], retry: false };
  assert.deepEqual(regionAssetRequest(25038, false), initial);
  assert.deepEqual(regionAssetRequest(25038, true), { ...initial, retry: true });
  assert.equal(regionAssetRequest(1, false).assets[0].key, "region-0x0001");
});

test("3D asset recovery and progress use the selected dashboard language", () => {
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const text = copyFor(assetCopy, locale);
    assert.ok(text("missing").trim());
    assert.ok(text("retry").trim());
    assert.equal(text("progress", { ready: "1", total: "2", percent: "50%" }), "1 / 2 (50%)");
  }
  assert.equal(copyFor(assetCopy, "tr")(assetCategory("textures")), "Dokular");
  assert.equal(assetCategory("future_asset_type"), "resources");
});

test("gameToScene and sceneToGame round-trip coordinates accurately around an anchor", () => {
  const anchor = { x: 6428.5, y: 1086.25, z: 12.0 };
  const target = { x: 6450.75, y: 1120.5, z: 18.4 };
  const scene = gameToScene(target, anchor);
  assert.ok(Math.abs(scene.x - 22.25) < 1e-6);
  assert.ok(Math.abs(scene.y - 6.4) < 1e-6);
  assert.ok(Math.abs(scene.z - -34.25) < 1e-6);
  const back = sceneToGame(scene, anchor);
  assert.deepEqual(back, target);
});

test("sampleRegionHeight performs bilinear interpolation on native outdoor height grids", () => {
  const region = (98 << 8) | 168; // sector x=168, y=98
  const origin = sectorOrigin(region);
  const bundle: Region3dBundle = {
    format: "sroster-world3d-region",
    version: 1,
    area: "outdoor",
    region,
    grid_size: 2,
    heights: [0, 100, 200, 300], // native units (x0.1 world = 0, 10, 20, 30)
  };
  assert.equal(sampleRegionHeight(bundle, origin.x, origin.y, 0), 0);
  assert.equal(sampleRegionHeight(bundle, origin.x + 192, origin.y, 0), 10);
  assert.equal(sampleRegionHeight(bundle, origin.x, origin.y + 192, 0), 20);
  assert.equal(sampleRegionHeight(bundle, origin.x + 192, origin.y + 192, 0), 30);
  // Center midpoint (u=0.5, v=0.5) => average = 15
  assert.equal(sampleRegionHeight(bundle, origin.x + 96, origin.y + 96, 0), 15);
});

test("neighborRegions and sight distances scale across cave and outdoor regions", () => {
  assert.equal(isCaveRegion(32769), true);
  assert.equal(isCaveRegion(25000), false);
  assert.deepEqual(neighborRegions(32769, 5), [32769]);
  assert.equal(neighborRegions(25000, 1).length, 1);
  assert.equal(neighborRegions(25000, 3).length, 9);
  assert.ok(backgroundSightDistance(5) > backgroundSightDistance(1));
  assert.ok(characterSightDistance(5) > characterSightDistance(1));
  const clamped = clampCameraOrbit(4.0, 2.0);
  assert.equal(clamped.pitch, 1.38);
  assert.equal(clamped.distance, 6);
  assert.ok(pixelRatioForQuality("high", 2) > pixelRatioForQuality("low", 2));
});

test("graphic quality presets populate video details and manual detail edits switch to user_control", () => {
  const high = applyGraphicQualityPreset(DEFAULT_VIEWER3D_SETTINGS, "high");
  assert.equal(high.graphic_quality, "high");
  assert.equal(high.shadow_detail, "detail");
  assert.equal(high.bloom_effect, true);
  assert.equal(high.water_reflection, true);
  assert.equal(high.background_sight_range, 5);

  const lsb = applyGraphicQualityPreset(high, "large_scale_battle");
  assert.equal(lsb.graphic_quality, "large_scale_battle");
  assert.equal(lsb.shadow_detail, "circle");
  assert.equal(lsb.effect_quality, "hit");
  assert.equal(lsb.bloom_effect, false);

  const custom = updateVideoDetail(lsb, "lens_flare", true);
  assert.equal(custom.graphic_quality, "user_control");
  assert.equal(custom.lens_flare, true);
});

test("nameplate visibility switches act independently per entity category", () => {
  const pos = new THREE.Vector3(0, 2, 0);
  const base = DEFAULT_VIEWER3D_SETTINGS;
  const own = { id: "self", kind: "own" as const, name: "Blade", worldPos: pos };
  const other = { id: "p1", kind: "other" as const, name: "Bard", worldPos: pos };
  const monster = { id: "m1", kind: "monster" as const, name: "Mangyang", worldPos: pos };
  const npc = { id: "n1", kind: "npc" as const, name: "Grocery", worldPos: pos };

  assert.equal(shouldShowNameplate(own, { ...base, show_own_name: false }), false);
  assert.equal(shouldShowNameplate(other, { ...base, show_own_name: false }), true);
  assert.equal(shouldShowNameplate(other, { ...base, show_other_name: false }), false);
  assert.equal(shouldShowNameplate(monster, { ...base, show_monster_name: false }), false);
  assert.equal(shouldShowNameplate(npc, { ...base, show_npc_name: false }), false);
  assert.equal(shouldShowNameplate(own, { ...base, show_guild_name: false }), true);
});

test("native Silkroad skeleton, skinned lightmapped BMS part, and BAN animation clip convert cleanly", () => {
  const skel = buildSkeleton({
    bones: [
      { name: "[root]", parent: null, rotation: [0, Math.SQRT1_2, 0, Math.SQRT1_2], position: [0, 10, 0] },
      { name: "Bip01 Head", parent: "[root]", rotation: [0, 0, 0, 1], position: [0, 6, 0] },
    ],
  });
  assert.ok(skel);
  assert.equal(skel.bones.length, 2);
  assert.equal(skel.rootBones.length, 1);
  assert.equal(skel.bones[0].name, "root");
  const headWorld = new THREE.Vector3().setFromMatrixPosition(skel.boneByName.get("Bip01 Head")!.matrixWorld);
  assert.ok(Math.abs(headWorld.y - 1.6) < 1e-4);

  // 3 vertices (32B each), 1 face (6B), uv2 (3 * 8B), skin (3 * 6B)
  const vbuf = Buffer.alloc(3 * 32);
  [[0, 0, 0], [10, 0, 0], [0, 10, 5]].forEach(([x, y, z], i) => {
    const off = i * 32;
    vbuf.writeFloatLE(x, off);
    vbuf.writeFloatLE(y, off + 4);
    vbuf.writeFloatLE(z, off + 8);
    vbuf.writeFloatLE(0, off + 12);
    vbuf.writeFloatLE(0, off + 16);
    vbuf.writeFloatLE(1, off + 20);
    vbuf.writeFloatLE(i * 0.5, off + 24);
    vbuf.writeFloatLE(0.25, off + 28);
  });
  const ibuf = Buffer.from([0, 0, 1, 0, 2, 0]);
  const uv2buf = Buffer.alloc(3 * 8);
  for (let i = 0; i < 3; i++) {
    uv2buf.writeFloatLE(0.2 * i, i * 8);
    uv2buf.writeFloatLE(0.75, i * 8 + 4);
  }
  const sbuf = Buffer.alloc(3 * 6);
  for (let i = 0; i < 3; i++) {
    sbuf.writeUInt8(0, i * 6);
    sbuf.writeUInt16LE(49152, i * 6 + 1);
    sbuf.writeUInt8(1, i * 6 + 3);
    sbuf.writeUInt16LE(16383, i * 6 + 4);
  }
  const built = buildPartGeometry(
    {
      vertices: vbuf.toString("base64"),
      indices: ibuf.toString("base64"),
      uv2: uv2buf.toString("base64"),
      bones: ["[root]", "Bip01 Head"],
      skin: sbuf.toString("base64"),
    },
    skel.boneIndexByName,
  );
  assert.ok(built);
  assert.equal(built.skinned, true);
  assert.ok(built.geometry.getAttribute("uv1"));
  assert.ok(Math.abs(built.geometry.getAttribute("uv1").getY(0) - 0.25) < 1e-5);
  assert.ok(Math.abs(built.geometry.getAttribute("position").getZ(2) - -0.5) < 1e-5);
  assert.deepEqual(Array.from(built.geometry.getIndex()!.array), [0, 2, 1]);
  const sw = built.geometry.getAttribute("skinWeight");
  assert.ok(Math.abs(sw.getX(0) + sw.getY(0) - 1) < 1e-5);

  const kbuf = Buffer.alloc(2 * 28);
  // Frame 0: identity, Frame 1: negated quaternion (tests shortest-arc continuity!)
  kbuf.writeFloatLE(1, 12);
  kbuf.writeFloatLE(10, 20);
  kbuf.writeFloatLE(-1, 28 + 12);
  kbuf.writeFloatLE(12, 28 + 20);
  const clip = buildAnimationClip(
    {
      format: "sroster-world3d-anim",
      version: 1,
      name: "idle",
      duration_ms: 1000,
      fps: 30,
      times: [0, 1000],
      tracks: [{ bone: "[root]", count: 2, keys: kbuf.toString("base64") }],
    },
    skel.boneByName,
  );
  assert.ok(clip);
  assert.equal(clip.duration, 1);
  assert.equal(clip.tracks.length, 2);
  assert.equal(clip.tracks[0].name, "root.quaternion");
  // Shortest-arc check: frame 1 quaternion W flipped from -1 to +1
  assert.ok(clip.tracks[0].values[7] > 0.99);

  // Asset key path encoding preserves slashes while encoding interior spaces (Donwhang Cave Floor 4)
  assert.equal(
    encodeAssetKeyPath("prim/mtrl/dun/floor_4/stone_room404_wall_corner .ddj"),
    "prim/mtrl/dun/floor_4/stone_room404_wall_corner%20.ddj",
  );
});
