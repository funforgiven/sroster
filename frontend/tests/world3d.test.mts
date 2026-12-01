import assert from "node:assert/strict";
import { test } from "node:test";
import * as THREE from "three";
import { copyFor, localeNames, type Locale } from "../src/lib/locale.ts";
import { assetCategory, assetCopy } from "../src/world3d/asset-copy.ts";
import { regionAssetRequest } from "../src/world3d/asset-request.ts";
import {
  backgroundSightDistance,
  characterSightDistance,
  clampCameraOrbit,
  gameToScene,
  isCaveRegion,
  neighborRegions,
  pixelRatioForQuality,
  sampleRegionHeight,
  sceneToGame,
  sectorOrigin,
} from "../src/world3d/coordinates.ts";
import { shouldShowNameplate } from "../src/world3d/nameplates.ts";
import {
  applyGraphicQualityPreset,
  DEFAULT_VIEWER3D_SETTINGS,
  updateVideoDetail,
} from "../src/world3d/settings.ts";
import type { Region3dBundle } from "../src/world3d/types.ts";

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
