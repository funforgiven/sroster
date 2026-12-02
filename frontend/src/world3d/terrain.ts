import * as THREE from "three";
import type { World3dAssetManager } from "./asset-manager";
import { CaveFloor } from "./cave-floor";
import { CaveVisualRenderer } from "./cave-renderer";
import {
  NATIVE_TO_WORLD,
  SECTOR_WORLD_UNITS,
  cavePlacementToScene,
  isCaveRegion,
  proceduralGroundHeight,
  sampleRegionHeight,
  sectorOrigin,
  terrainPlaneAt,
} from "./coordinates";
import { terrainSurfaceUrl } from "./terrain-surface";
import type { CaveFog3d, Region3dBundle, Scene3dSnapshot, Viewer3dSettings } from "./types";

function createGroundDetailTexture(detail: "low" | "middle" | "high"): THREE.CanvasTexture {
  const size = detail === "low" ? 128 : detail === "middle" ? 256 : 512;
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext("2d")!;
  ctx.fillStyle = "#b8a98a";
  ctx.fillRect(0, 0, size, size);

  // Subtle Silkroad desert/meadow soil grain & stone pebbles
  let seed = 1337;
  const rand = () => {
    seed = (seed * 16807) % 2147483647;
    return (seed - 1) / 2147483646;
  };
  const specks = detail === "low" ? 450 : detail === "middle" ? 1400 : 3200;
  for (let i = 0; i < specks; i++) {
    const x = rand() * size;
    const y = rand() * size;
    const r = 1 + rand() * (detail === "high" ? 3.5 : 2.5);
    const shade = 150 + Math.floor(rand() * 58);
    const tint = rand() > 0.5 ? `rgba(${shade},${shade - 6},${shade - 18},0.22)` : `rgba(${shade - 15},${shade - 2},${shade - 26},0.18)`;
    ctx.fillStyle = tint;
    ctx.fillRect(x, y, r, r);
  }
  const tex = new THREE.CanvasTexture(canvas);
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.repeat.set(22, 22);
  tex.colorSpace = THREE.SRGBColorSpace;
  return tex;
}

function createCaveStoneTexture(detail: "low" | "middle" | "high"): THREE.CanvasTexture {
  const size = detail === "low" ? 128 : 256;
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext("2d")!;
  ctx.fillStyle = "#48414b";
  ctx.fillRect(0, 0, size, size);
  const step = size / 4;
  ctx.strokeStyle = "rgba(22, 18, 24, 0.5)";
  ctx.lineWidth = 2;
  for (let y = 0; y < size; y += step) {
    for (let x = 0; x < size; x += step) {
      const offset = (y / step) % 2 === 0 ? 0 : step / 2;
      ctx.fillStyle = `rgba(${68 + ((x + y) % 18)}, ${62 + ((x * 2) % 16)}, ${72 + (y % 18)}, 0.45)`;
      ctx.fillRect((x + offset) % size, y, step - 2, step - 2);
      ctx.strokeRect((x + offset) % size, y, step, step);
    }
  }
  const tex = new THREE.CanvasTexture(canvas);
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.repeat.set(16, 16);
  tex.colorSpace = THREE.SRGBColorSpace;
  return tex;
}

export class TerrainSystem {
  readonly group = new THREE.Group();
  readonly walkables: THREE.Object3D[] = [];

  private groundMesh: THREE.Mesh | null = null;
  private groundMaterial: THREE.MeshStandardMaterial | null = null;
  private groundTexture: THREE.CanvasTexture | null = null;
  private surfaceColors: ImageData | null = null;
  private textureFiltering = true;
  private textureAnisotropy = 1;
  private neighborGroup = new THREE.Group();
  private neighborMeshes = new Map<number, { mesh: THREE.Mesh; texture: THREE.Texture | null; bundle: Region3dBundle }>();
  private waterGroup = new THREE.Group();
  private waterUniforms = {
    uTime: { value: 0 },
    uDetail: { value: 1.0 },
    uReflect: { value: 0.0 },
    uWaterMap: { value: null as THREE.Texture | null },
    uHasWaterMap: { value: 0.0 },
  };
  private caveGroup = new THREE.Group();
  private caveFloor: CaveFloor | null = null;
  private caveHeight: { character: number; region: number; worldZ: number } | null = null;
  private caveVisuals: CaveVisualRenderer | null = null;
  private assetManager: World3dAssetManager | null = null;
  private campGroup = new THREE.Group();
  private activeRegion: number | null = null;
  private activeBundle: Region3dBundle | null = null;
  private neighborBundles = new Map<number, Region3dBundle>();
  private activeTextureDetail: "low" | "middle" | "high" = "high";
  private anchor = { x: 0, y: 0, z: 0 };

  constructor(private readonly scene: THREE.Scene) {
    this.group.name = "terrain";
    this.group.add(this.neighborGroup, this.waterGroup, this.caveGroup, this.campGroup);
    scene.add(this.group);
  }

  setAssetManager(manager: World3dAssetManager | null) {
    if (this.assetManager === manager) return;
    this.assetManager = manager;
    this.waterUniforms.uWaterMap.value = null;
    this.waterUniforms.uHasWaterMap.value = 0.0;
    if (manager && manager.source !== "procedural") {
      void manager.loadDefaults().then((defs) => {
        const waterKey = defs?.ui?.sky?.water ?? "water/water101.ddj";
        if (this.assetManager !== manager) return;
        void manager.loadTexture(waterKey, { srgb: true, repeat: true }).then((tex) => {
          if (!tex || this.assetManager !== manager) return;
          this.waterUniforms.uWaterMap.value = tex;
          this.waterUniforms.uHasWaterMap.value = 1.0;
        });
      });
    }
    if (this.activeBundle?.area === "cave" && this.activeRegion !== null) {
      this.caveVisuals?.dispose();
      this.caveVisuals = null;
      if (manager && this.activeBundle.visual_rooms && this.activeBundle.rooms?.length) {
        this.caveVisuals = new CaveVisualRenderer(this.activeBundle, this.anchor, manager);
        this.caveGroup.add(this.caveVisuals.group);
      }
    }
  }

  get caveFog(): CaveFog3d | null {
    return this.caveVisuals?.currentFog ?? null;
  }

  get hasCaveLights(): boolean {
    return this.caveVisuals?.hasActivePointLights ?? false;
  }

  getReadiness(): { ready: boolean; loaded: number; total: number } {
    if (!this.assetManager || this.assetManager.source === "procedural") {
      return { ready: true, loaded: 1, total: 1 };
    }
    if (!this.activeBundle) {
      return { ready: false, loaded: 0, total: 1 };
    }
    if (this.isCave) {
      if (this.caveVisuals) {
        return this.caveVisuals.getReadiness();
      }
      return { ready: false, loaded: 0, total: 1 };
    }
    return { ready: Boolean(this.groundMesh), loaded: this.groundMesh ? 1 : 0, total: 1 };
  }

  clampCameraPosition(targetPos: THREE.Vector3, desiredCamPos: THREE.Vector3): THREE.Vector3 {
    if (this.caveVisuals) {
      return this.caveVisuals.clampCameraPosition(targetPos, desiredCamPos);
    }
    return desiredCamPos;
  }

  updateNeighborRegions(bundles: Map<number, Region3dBundle>, settings: Viewer3dSettings) {
    this.neighborBundles = bundles;
    if (this.isCave || this.activeRegion === null) return;
    this.syncNeighborMeshes(settings);
  }

  sampleSceneHeight(worldX: number, worldY: number, reportedZ?: number | null): number {
    if (this.isCave) {
      const z = typeof reportedZ === "number" && Number.isFinite(reportedZ) ? reportedZ : undefined;
      return this.caveFloor?.heightAt(worldX, worldY, z)
        ?? ((z ?? this.caveHeight?.worldZ ?? this.anchor.z) - this.anchor.z);
    }
    const bundle = this.findOutdoorBundleAt(worldX, worldY) ?? this.activeBundle;
    let worldH = sampleRegionHeight(bundle, worldX, worldY, this.anchor.z);
    const plane = terrainPlaneAt(bundle, worldX, worldY);
    if (plane?.water_type === 1) worldH = Math.max(worldH, plane.height * NATIVE_TO_WORLD);
    return worldH - this.anchor.z;
  }

  private findOutdoorBundleAt(worldX: number, worldY: number): Region3dBundle | null {
    if (this.activeBundle?.area === "outdoor") {
      const o = sectorOrigin(this.activeBundle.region);
      if (worldX >= o.x && worldX < o.x + SECTOR_WORLD_UNITS && worldY >= o.y && worldY < o.y + SECTOR_WORLD_UNITS) {
        return this.activeBundle;
      }
    }
    for (const bundle of this.neighborBundles.values()) {
      if (bundle.area !== "outdoor") continue;
      const o = sectorOrigin(bundle.region);
      if (worldX >= o.x && worldX < o.x + SECTOR_WORLD_UNITS && worldY >= o.y && worldY < o.y + SECTOR_WORLD_UNITS) {
        return bundle;
      }
    }
    return null;
  }

  get isCave() {
    return this.activeRegion !== null && isCaveRegion(this.activeRegion);
  }

  sampleSurfaceColor(worldX: number, worldY: number): [number, number, number] | null {
    const colors = this.surfaceColors;
    if (!colors || this.activeBundle?.area !== "outdoor") return null;
    const origin = sectorOrigin(this.activeBundle.region);
    const u = (worldX - origin.x) / SECTOR_WORLD_UNITS;
    const v = (worldY - origin.y) / SECTOR_WORLD_UNITS;
    if (u < 0 || v < 0 || u >= 1 || v >= 1) return null;
    const at = (Math.floor(v * colors.height) * colors.width + Math.floor(u * colors.width)) * 4;
    return [colors.data[at], colors.data[at + 1], colors.data[at + 2]];
  }

  sync(
    snapshot: Scene3dSnapshot,
    bundle: Region3dBundle | null,
    anchor: { x: number; y: number; z: number },
    settings: Viewer3dSettings,
    maxAnisotropy: number,
  ) {
    const region = snapshot.character.region ?? 0;
    const needsRebuild =
      this.activeRegion !== region ||
      this.activeBundle !== bundle ||
      this.activeTextureDetail !== settings.texture_detail ||
      Math.hypot(anchor.x - this.anchor.x, anchor.y - this.anchor.y) > 48;

    if (needsRebuild) {
      this.anchor = { ...anchor };
      this.activeRegion = region;
      this.activeBundle = bundle;
      this.activeTextureDetail = settings.texture_detail;
      this.rebuild(region, bundle, settings);
    }

    if (this.isCave) {
      this.walkables.length = 0;
      const { id, x, y, z } = snapshot.character;
      const sameCharacter = this.caveHeight?.character === id && this.caveHeight.region === region;
      const worldZ = typeof z === "number" && Number.isFinite(z) ? z
        : sameCharacter ? this.caveHeight?.worldZ ?? null : null;
      this.caveHeight = worldZ === null ? null : { character: id, region, worldZ };
      if (this.groundMesh) this.groundMesh.position.y = (worldZ ?? this.anchor.z) - this.anchor.z;
      if (this.caveFloor) {
        this.walkables.push(...this.caveFloor.select(x, y, worldZ));
        const standingIdx = this.caveFloor.standingRoomIndex;
        if (this.caveVisuals) {
          const focusPos = new THREE.Vector3(
            (x ?? this.anchor.x) - this.anchor.x,
            this.sampleSceneHeight(x ?? this.anchor.x, y ?? this.anchor.y, worldZ),
            -((y ?? this.anchor.y) - this.anchor.y),
          );
          this.caveVisuals.syncVisibleRooms(standingIdx, focusPos, settings);
          // Never show placeholder wireframe floor when native cave assets are active.
          const isNative = Boolean(this.assetManager && this.assetManager.source !== "procedural");
          const hideFallback = isNative || (standingIdx != null && this.caveVisuals.hasLoadedVisual(standingIdx));
          this.caveFloor.setFallbackVisible(!hideFallback);
        } else if (this.assetManager && this.assetManager.source !== "procedural") {
          this.caveFloor.setFallbackVisible(false);
        }
      }
    } else {
      this.caveHeight = null;
      this.syncNeighborMeshes(settings);
    }

    this.applyTextureSettings(settings, maxAnisotropy);
    this.updateCampRing(snapshot);
  }

  private rebuild(region: number, bundle: Region3dBundle | null, settings: Viewer3dSettings) {
    this.clearGeometry();

    if (isCaveRegion(region)) {
      this.buildCave(bundle, settings);
    } else {
      this.buildOutdoor(region, bundle, settings);
    }
  }

  private buildOutdoor(region: number, bundle: Region3dBundle | null, settings: Viewer3dSettings) {
    const size = bundle?.area === "outdoor" ? SECTOR_WORLD_UNITS : 240;
    const segments = bundle?.area === "outdoor" && bundle.grid_size ? Math.min(96, bundle.grid_size - 1) : 72;
    const geo = new THREE.PlaneGeometry(size, size, segments, segments);
    geo.rotateX(-Math.PI / 2);

    const origin = bundle?.area === "outdoor" ? sectorOrigin(bundle.region) : null;
    const centerX = origin ? origin.x + SECTOR_WORLD_UNITS / 2 : this.anchor.x;
    const centerY = origin ? origin.y + SECTOR_WORLD_UNITS / 2 : this.anchor.y;
    const offsetX = centerX - this.anchor.x;
    const offsetZ = -(centerY - this.anchor.y);

    const pos = geo.attributes.position as THREE.BufferAttribute;
    const colors = new Float32Array(pos.count * 3);
    const color = new THREE.Color();

    for (let i = 0; i < pos.count; i++) {
      const lx = pos.getX(i);
      const lz = pos.getZ(i);
      const wx = this.anchor.x + offsetX + lx;
      const wy = this.anchor.y - (offsetZ + lz);
      const h = sampleRegionHeight(bundle, wx, wy, this.anchor.z) - this.anchor.z;
      pos.setY(i, h);

      color.setHex(0x9f9f9f);
      if (!origin) {
        const road = Math.sin(wx * 0.015) * 14 - (wy - this.anchor.y) * 0.35;
        const roadFactor = Math.exp(-Math.pow(road / 7, 2));
        const slopeShade = THREE.MathUtils.clamp((h + 2.5) / 6.5, 0, 1);
        color.setHex(0x6e8554);
        color.lerp(new THREE.Color(0x9a8966), slopeShade * 0.65);
        color.lerp(new THREE.Color(0xb89d72), roadFactor * 0.65);
      }
      colors[i * 3] = color.r;
      colors[i * 3 + 1] = color.g;
      colors[i * 3 + 2] = color.b;
    }

    geo.setAttribute("color", new THREE.BufferAttribute(colors, 3));
    geo.computeVertexNormals();

    this.groundTexture = origin ? null : createGroundDetailTexture(settings.texture_detail);
    const groundMaterial = new THREE.MeshStandardMaterial({
      map: this.groundTexture,
      vertexColors: true,
      roughness: 0.92,
      metalness: 0.02,
    });
    this.groundMaterial = groundMaterial;
    this.groundMesh = new THREE.Mesh(geo, groundMaterial);
    this.groundMesh.position.set(offsetX, 0, offsetZ);
    this.groundMesh.receiveShadow = true;
    this.groundMesh.userData.pick = { kind: "ground" };
    this.group.add(this.groundMesh);
    this.walkables.push(this.groundMesh);

    const surface = bundle?.terrain?.surface;
    const surfaceUrl = origin && surface ? terrainSurfaceUrl(surface) : null;
    if (surface && surfaceUrl) {
      const image = new Image();
      const limit = settings.texture_detail === "low" ? 384 : settings.texture_detail === "middle" ? 768 : 1536;
      image.onload = () => {
        if (this.groundMaterial !== groundMaterial || image.naturalWidth !== surface.edge || image.naturalHeight !== surface.edge) return;
        const canvas = document.createElement("canvas");
        canvas.width = canvas.height = Math.min(limit, surface.edge);
        const ctx = canvas.getContext("2d");
        if (!ctx) return;
        ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
        const texture = new THREE.CanvasTexture(canvas);
        // The baked image's top row is local y=0. The plane's UVs already increase with world y.
        texture.flipY = false;
        texture.colorSpace = THREE.SRGBColorSpace;
        this.groundTexture = texture;
        this.applyGroundFiltering();
        groundMaterial.map = texture;
        groundMaterial.vertexColors = false;
        groundMaterial.needsUpdate = true;

        const sample = document.createElement("canvas");
        sample.width = sample.height = 96;
        const sampleCtx = sample.getContext("2d", { willReadFrequently: true });
        if (sampleCtx) {
          sampleCtx.drawImage(image, 0, 0, 96, 96);
          this.surfaceColors = sampleCtx.getImageData(0, 0, 96, 96);
        }
      };
      image.src = surfaceUrl;
    }

    const planes = origin ? bundle?.water?.filter((plane) =>
      (plane.water_type === 0 || plane.water_type === 1) && Number.isFinite(plane.height)) ?? [] : [];
    if (origin && planes.length === 0) return;
    const waterMat = (!origin || planes.some((plane) => plane.water_type === 0)) ? new THREE.ShaderMaterial({
      transparent: true,
      uniforms: {
        uTime: this.waterUniforms.uTime,
        uDetail: this.waterUniforms.uDetail,
        uReflect: this.waterUniforms.uReflect,
        uWaterMap: this.waterUniforms.uWaterMap,
        uHasWaterMap: this.waterUniforms.uHasWaterMap,
        uDeepColor: { value: new THREE.Color(0x1b5c7a) },
        uShallowColor: { value: new THREE.Color(0x499ab8) },
      },
      vertexShader: `
        uniform float uTime;
        uniform float uDetail;
        varying vec2 vUv;
        varying float vWave;
        varying vec3 vWorldPos;
        void main() {
          vUv = uv;
          vec3 p = position;
          float wave = sin(p.x * 0.45 + uTime * 1.9) * cos(p.z * 0.42 + uTime * 1.4) * 0.02 * uDetail;
          p.y += wave;
          vWave = wave;
          vec4 wp = modelMatrix * vec4(p, 1.0);
          vWorldPos = wp.xyz;
          gl_Position = projectionMatrix * viewMatrix * wp;
        }
      `,
      fragmentShader: `
        uniform float uTime;
        uniform float uDetail;
        uniform float uReflect;
        uniform sampler2D uWaterMap;
        uniform float uHasWaterMap;
        uniform vec3 uDeepColor;
        uniform vec3 uShallowColor;
        varying vec2 vUv;
        varying float vWave;
        varying vec3 vWorldPos;
        void main() {
          vec2 uvA = vUv * 4.0 + vec2(uTime * 0.035, uTime * 0.022);
          vec2 uvB = vUv * 6.0 + vec2(-uTime * 0.025, uTime * 0.03);
          float ripple = sin(vUv.x * 36.0 + uTime * 2.2) * cos(vUv.y * 36.0 - uTime * 1.7) * 0.5 + 0.5;
          vec3 baseCol = mix(uDeepColor, uShallowColor, 0.35 + ripple * 0.25 * uDetail);
          if (uHasWaterMap > 0.5) {
            vec3 texA = texture2D(uWaterMap, uvA).rgb;
            vec3 texB = texture2D(uWaterMap, uvB).rgb;
            vec3 texMix = mix(texA, texB, 0.45);
            baseCol = mix(baseCol, texMix * vec3(0.75, 0.92, 1.05), 0.65);
          }
          vec3 viewDir = normalize(cameraPosition - vWorldPos);
          float fresnel = pow(1.0 - max(viewDir.y, 0.0), 3.0) * (0.2 + 0.55 * uReflect);
          float spec = pow(clamp(ripple + vWave * 3.0, 0.0, 1.0), 6.0) * (0.18 + 0.52 * uReflect);
          vec3 col = mix(baseCol, vec3(0.68, 0.85, 0.98), clamp(fresnel, 0.0, 0.65)) + vec3(0.78, 0.92, 1.0) * spec;
          gl_FragColor = vec4(col, 0.82);
        }
      `,
    }) : null;
    const iceMat = planes.some((plane) => plane.water_type === 1)
      ? new THREE.MeshStandardMaterial({ color: 0xb3d2de, roughness: 0.38 }) : null;

    if (origin) {
      const blockSize = SECTOR_WORLD_UNITS / 6;
      for (const wb of planes) {
        const ice = wb.water_type === 1;
        const material = ice ? iceMat : waterMat;
        if (!material) continue;
        const segments = ice ? 1 : 12;
        const wGeo = new THREE.PlaneGeometry(blockSize, blockSize, segments, segments);
        wGeo.rotateX(-Math.PI / 2);
        const mesh = new THREE.Mesh(wGeo, material);
        const wx = origin.x + (wb.bx + 0.5) * blockSize;
        const wy = origin.y + (wb.by + 0.5) * blockSize;
        mesh.position.set(wx - this.anchor.x, wb.height * NATIVE_TO_WORLD - this.anchor.z - (ice ? 0 : 0.04), -(wy - this.anchor.y));
        this.waterGroup.add(mesh);
        if (ice) {
          mesh.receiveShadow = true;
          mesh.userData.pick = { kind: "ground" };
          this.walkables.push(mesh);
        }
      }
    } else if (waterMat && !isCaveRegion(region)) {
      const pondGeo = new THREE.CircleGeometry(14, 28);
      pondGeo.rotateX(-Math.PI / 2);
      const pond = new THREE.Mesh(pondGeo, waterMat);
      const pondX = 32;
      const pondZ = -26;
      const pondH = proceduralGroundHeight(this.anchor.x + pondX, this.anchor.y - pondZ, this.anchor.z) - this.anchor.z - 0.12;
      pond.position.set(pondX, pondH, pondZ);
      this.waterGroup.add(pond);
    }
  }

  private buildCave(bundle: Region3dBundle | null, settings: Viewer3dSettings) {
    if (bundle?.walk_meshes) {
      this.caveFloor = new CaveFloor(bundle, this.anchor);
      this.caveGroup.add(this.caveFloor.group);
      if (this.assetManager && bundle.visual_rooms && bundle.rooms?.length) {
        this.caveVisuals = new CaveVisualRenderer(bundle, this.anchor, this.assetManager);
        this.caveGroup.add(this.caveVisuals.group);
      }
      return;
    }

    this.groundTexture = createCaveStoneTexture(settings.texture_detail);
    this.groundMaterial = new THREE.MeshStandardMaterial({
      map: this.groundTexture,
      roughness: 0.88,
      metalness: 0.08,
    });
    const floorGeo = new THREE.PlaneGeometry(180, 180, 16, 16);
    floorGeo.rotateX(-Math.PI / 2);
    this.groundMesh = new THREE.Mesh(floorGeo, this.groundMaterial);
    this.groundMesh.receiveShadow = true;
    this.group.add(this.groundMesh);

    const wallMat = new THREE.MeshStandardMaterial({
      color: 0x3b3440,
      roughness: 0.92,
      metalness: 0.06,
    });
    const torchGlowMat = new THREE.MeshBasicMaterial({ color: 0xffa642 });

    if (bundle?.rooms && bundle.rooms.length > 0) {
      for (const room of bundle.rooms.slice(0, 64)) {
        const pos = cavePlacementToScene(bundle.region, room, this.anchor);
        const slab = new THREE.Mesh(new THREE.BoxGeometry(18, 0.5, 18), this.groundMaterial);
        slab.position.set(pos.x, pos.y - 0.25, pos.z);
        slab.rotation.y = room.yaw;
        slab.receiveShadow = true;
        this.caveGroup.add(slab);
      }
    } else {
      // Stylized Silkroad dungeon chamber pillars & warm brazier torches
      const pillarGeo = new THREE.CylinderGeometry(1.15, 1.45, 13, 8);
      const brazierGeo = new THREE.SphereGeometry(0.45, 10, 8);
      for (let i = 0; i < 8; i++) {
        const angle = (i / 8) * Math.PI * 2;
        const radius = 26;
        const px = Math.cos(angle) * radius;
        const pz = Math.sin(angle) * radius;
        const pillar = new THREE.Mesh(pillarGeo, wallMat);
        pillar.position.set(px, 6.5, pz);
        pillar.castShadow = true;
        pillar.receiveShadow = true;
        this.caveGroup.add(pillar);

        const flame = new THREE.Mesh(brazierGeo, torchGlowMat);
        flame.position.set(px * 0.88, 4.2, pz * 0.88);
        this.caveGroup.add(flame);
      }
    }
  }

  private updateCampRing(snapshot: Scene3dSnapshot) {
    while (this.campGroup.children.length > 0) {
      const child = this.campGroup.children.pop()!;
      if (child instanceof THREE.Mesh) {
        child.geometry.dispose();
        (child.material as THREE.Material).dispose();
      }
    }
    const camp = snapshot.camp;
    if (!camp || camp.radius <= 0) return;
    const cx = camp.x - this.anchor.x;
    const cz = -(camp.y - this.anchor.y);
    const cy = this.sampleSceneHeight(camp.x, camp.y) + 0.14;
    const ringGeo = new THREE.RingGeometry(Math.max(0.5, camp.radius - 0.32), camp.radius, 64);
    ringGeo.rotateX(-Math.PI / 2);
    const ringMat = new THREE.MeshBasicMaterial({
      color: 0x35c98e,
      transparent: true,
      opacity: 0.35,
      side: THREE.DoubleSide,
      depthWrite: false,
    });
    const ring = new THREE.Mesh(ringGeo, ringMat);
    ring.position.set(cx, cy, cz);
    this.campGroup.add(ring);
  }

  private applyTextureSettings(settings: Viewer3dSettings, maxAnisotropy: number) {
    this.textureFiltering = settings.texture_filtering;
    this.textureAnisotropy = this.textureFiltering
      ? Math.min(settings.sharper_ground_textures ? 16 : 4, maxAnisotropy) : 1;
    this.applyGroundFiltering();
    this.waterUniforms.uDetail.value =
      settings.water_detail === "low" ? 0.35 : settings.water_detail === "middle" ? 1.0 : 1.8;
    this.waterUniforms.uReflect.value = settings.water_reflection ? 1.0 : 0.0;
  }

  private applyGroundFiltering() {
    const texture = this.groundTexture;
    if (!texture) return;
    const min = this.textureFiltering ? THREE.LinearMipmapLinearFilter : THREE.NearestFilter;
    const mag = this.textureFiltering ? THREE.LinearFilter : THREE.NearestFilter;
    if (texture.anisotropy !== this.textureAnisotropy || texture.minFilter !== min || texture.magFilter !== mag) {
      texture.anisotropy = this.textureAnisotropy;
      texture.minFilter = min;
      texture.magFilter = mag;
      texture.needsUpdate = true;
    }
  }

  private syncNeighborMeshes(settings: Viewer3dSettings) {
    const activeSet = new Set<number>();
    for (const [regId, bundle] of this.neighborBundles) {
      if (regId === this.activeRegion || bundle.area !== "outdoor") continue;
      activeSet.add(regId);
      const existing = this.neighborMeshes.get(regId);
      if (existing && existing.bundle === bundle) continue;
      if (existing) {
        this.neighborGroup.remove(existing.mesh);
        existing.mesh.geometry.dispose();
        (existing.mesh.material as THREE.Material).dispose();
        existing.texture?.dispose();
        this.neighborMeshes.delete(regId);
      }
      const segments = bundle.grid_size ? Math.min(96, bundle.grid_size - 1) : 64;
      const geo = new THREE.PlaneGeometry(SECTOR_WORLD_UNITS, SECTOR_WORLD_UNITS, segments, segments);
      geo.rotateX(-Math.PI / 2);
      const origin = sectorOrigin(bundle.region);
      const offsetX = origin.x + SECTOR_WORLD_UNITS / 2 - this.anchor.x;
      const offsetZ = -(origin.y + SECTOR_WORLD_UNITS / 2 - this.anchor.y);
      const pos = geo.attributes.position as THREE.BufferAttribute;
      for (let i = 0; i < pos.count; i++) {
        const wx = this.anchor.x + offsetX + pos.getX(i);
        const wy = this.anchor.y - (offsetZ + pos.getZ(i));
        pos.setY(i, sampleRegionHeight(bundle, wx, wy, this.anchor.z) - this.anchor.z);
      }
      geo.computeVertexNormals();
      const mat = new THREE.MeshStandardMaterial({ color: 0x9f9f9f, roughness: 0.92, metalness: 0.02 });
      const mesh = new THREE.Mesh(geo, mat);
      mesh.position.set(offsetX, 0, offsetZ);
      mesh.receiveShadow = true;
      mesh.userData.pick = { kind: "ground" };
      this.neighborGroup.add(mesh);
      const record = { mesh, texture: null as THREE.Texture | null, bundle };
      this.neighborMeshes.set(regId, record);

      const surface = bundle.terrain?.surface;
      const surfaceUrl = surface ? terrainSurfaceUrl(surface) : null;
      if (surface && surfaceUrl) {
        const img = new Image();
        const limit = settings.texture_detail === "low" ? 256 : settings.texture_detail === "middle" ? 512 : 1024;
        img.onload = () => {
          if (this.neighborMeshes.get(regId) !== record || img.naturalWidth !== surface.edge) return;
          const canvas = document.createElement("canvas");
          canvas.width = canvas.height = Math.min(limit, surface.edge);
          const ctx = canvas.getContext("2d");
          if (!ctx) return;
          ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
          const tex = new THREE.CanvasTexture(canvas);
          tex.flipY = false;
          tex.colorSpace = THREE.SRGBColorSpace;
          tex.anisotropy = this.textureAnisotropy;
          record.texture = tex;
          mat.color.setHex(0xffffff);
          mat.map = tex;
          mat.needsUpdate = true;
        };
        img.src = surfaceUrl;
      }
    }
    for (const [regId, entry] of this.neighborMeshes) {
      if (!activeSet.has(regId)) {
        this.neighborGroup.remove(entry.mesh);
        entry.mesh.geometry.dispose();
        (entry.mesh.material as THREE.Material).dispose();
        entry.texture?.dispose();
        this.neighborMeshes.delete(regId);
      }
    }
  }

  tick(dt: number, elapsed: number, settings: Viewer3dSettings) {
    if (settings.dynamic_animation) {
      this.waterUniforms.uTime.value += dt;
    }
    if (this.caveVisuals) {
      this.caveVisuals.tick(elapsed, settings);
      if (this.caveFloor) {
        const idx = this.caveFloor.standingRoomIndex;
        if (idx != null && this.caveVisuals.hasLoadedVisual(idx)) {
          this.caveFloor.setFallbackVisible(false);
        }
      }
    }
  }

  private clearGeometry() {
    this.walkables.length = 0;
    this.caveVisuals?.dispose();
    this.caveVisuals = null;
    this.caveFloor?.dispose();
    this.caveFloor = null;
    for (const entry of this.neighborMeshes.values()) {
      this.neighborGroup.remove(entry.mesh);
      entry.mesh.geometry.dispose();
      (entry.mesh.material as THREE.Material).dispose();
      entry.texture?.dispose();
    }
    this.neighborMeshes.clear();
    this.surfaceColors = null;
    if (this.groundMesh) {
      this.group.remove(this.groundMesh);
      this.groundMesh.geometry.dispose();
      this.groundMesh = null;
    }
    if (this.groundMaterial) {
      this.groundMaterial.dispose();
      this.groundMaterial = null;
    }
    if (this.groundTexture) {
      this.groundTexture.dispose();
      this.groundTexture = null;
    }
    const disposeGroup = (grp: THREE.Group) => {
      while (grp.children.length > 0) {
        const child = grp.children.pop()!;
        if (child instanceof THREE.Mesh) {
          child.geometry.dispose();
          (child.material as THREE.Material).dispose();
        }
      }
    };
    disposeGroup(this.waterGroup);
    disposeGroup(this.caveGroup);
  }

  dispose() {
    this.clearGeometry();
    while (this.campGroup.children.length > 0) {
      const child = this.campGroup.children.pop()!;
      if (child instanceof THREE.Mesh) {
        child.geometry.dispose();
        (child.material as THREE.Material).dispose();
      }
    }
    this.scene.remove(this.group);
  }
}
