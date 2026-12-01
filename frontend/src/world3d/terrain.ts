import * as THREE from "three";
import {
  NATIVE_TO_WORLD,
  SECTOR_WORLD_UNITS,
  isCaveRegion,
  proceduralGroundHeight,
  sampleRegionHeight,
  sectorOrigin,
} from "./coordinates";
import type { Region3dBundle, Scene3dSnapshot, Viewer3dSettings } from "./types";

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
  private waterGroup = new THREE.Group();
  private waterUniforms = {
    uTime: { value: 0 },
    uDetail: { value: 1.0 },
    uReflect: { value: 0.0 },
  };
  private caveGroup = new THREE.Group();
  private campGroup = new THREE.Group();
  private activeRegion: number | null = null;
  private activeBundle: Region3dBundle | null = null;
  private activeTextureDetail: "low" | "middle" | "high" = "high";
  private anchor = { x: 0, y: 0, z: 0 };

  constructor(private readonly scene: THREE.Scene) {
    this.group.name = "terrain";
    this.group.add(this.waterGroup, this.caveGroup, this.campGroup);
    scene.add(this.group);
  }

  sampleSceneHeight(worldX: number, worldY: number): number {
    if (this.activeRegion !== null && isCaveRegion(this.activeRegion)) {
      return 0;
    }
    const worldH = sampleRegionHeight(this.activeBundle, worldX, worldY, this.anchor.z);
    return worldH - this.anchor.z;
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

      // Rich Silkroad biome vertex coloring (meadow grass, sandstone trails, highland rock)
      const roadFactor = Math.exp(-Math.pow((Math.sin(wx * 0.015) * 14 - (wy - this.anchor.y) * 0.35) / 7, 2));
      const slopeShade = THREE.MathUtils.clamp((h + 2.5) / 6.5, 0, 1);
      color.setHex(0x6e8554); // lush valley grass
      color.lerp(new THREE.Color(0x9a8966), slopeShade * 0.65); // highland earth/rock
      color.lerp(new THREE.Color(0xb89d72), roadFactor * 0.65); // caravan sandstone road
      if (bundle?.brightness && bundle.grid_size) {
        const g = bundle.grid_size;
        const gx = Math.min(g - 1, Math.max(0, Math.round(((wx - (origin?.x ?? 0)) / SECTOR_WORLD_UNITS) * (g - 1))));
        const gy = Math.min(g - 1, Math.max(0, Math.round(((wy - (origin?.y ?? 0)) / SECTOR_WORLD_UNITS) * (g - 1))));
        const lum = (bundle.brightness[gy * g + gx] ?? 220) / 255;
        color.multiplyScalar(0.55 + lum * 0.55);
      }
      colors[i * 3] = color.r;
      colors[i * 3 + 1] = color.g;
      colors[i * 3 + 2] = color.b;
    }

    geo.setAttribute("color", new THREE.BufferAttribute(colors, 3));
    geo.computeVertexNormals();

    this.groundTexture = createGroundDetailTexture(settings.texture_detail);
    this.groundMaterial = new THREE.MeshStandardMaterial({
      map: this.groundTexture,
      vertexColors: true,
      roughness: 0.92,
      metalness: 0.02,
    });
    this.groundMesh = new THREE.Mesh(geo, this.groundMaterial);
    this.groundMesh.position.set(offsetX, 0, offsetZ);
    this.groundMesh.receiveShadow = true;
    this.groundMesh.userData.pick = { kind: "ground" };
    this.group.add(this.groundMesh);
    this.walkables.push(this.groundMesh);

    // Build water planes from native .m blocks or a scenic Silkroad oasis pool
    const waterMat = new THREE.ShaderMaterial({
      transparent: true,
      uniforms: {
        uTime: this.waterUniforms.uTime,
        uDetail: this.waterUniforms.uDetail,
        uReflect: this.waterUniforms.uReflect,
        uDeepColor: { value: new THREE.Color(0x1b5c7a) },
        uShallowColor: { value: new THREE.Color(0x499ab8) },
      },
      vertexShader: `
        uniform float uTime;
        uniform float uDetail;
        varying vec2 vUv;
        varying float vWave;
        void main() {
          vUv = uv;
          vec3 p = position;
          float wave = sin(p.x * 0.45 + uTime * 1.9) * cos(p.z * 0.42 + uTime * 1.4) * 0.08 * uDetail;
          p.y += wave;
          vWave = wave;
          gl_Position = projectionMatrix * modelViewMatrix * vec4(p, 1.0);
        }
      `,
      fragmentShader: `
        uniform float uTime;
        uniform float uDetail;
        uniform float uReflect;
        uniform vec3 uDeepColor;
        uniform vec3 uShallowColor;
        varying vec2 vUv;
        varying float vWave;
        void main() {
          float ripple = sin(vUv.x * 36.0 + uTime * 2.2) * cos(vUv.y * 36.0 - uTime * 1.7) * 0.5 + 0.5;
          vec3 col = mix(uDeepColor, uShallowColor, 0.35 + ripple * 0.25 * uDetail);
          float spec = pow(clamp(ripple + vWave * 3.0, 0.0, 1.0), 6.0) * (0.18 + 0.52 * uReflect);
          col += vec3(0.75, 0.9, 1.0) * spec;
          gl_FragColor = vec4(col, 0.78);
        }
      `,
    });

    if (bundle?.water && bundle.water.length > 0 && origin) {
      const blockSize = SECTOR_WORLD_UNITS / 6;
      for (const wb of bundle.water) {
        const wGeo = new THREE.PlaneGeometry(blockSize, blockSize, 12, 12);
        wGeo.rotateX(-Math.PI / 2);
        const mesh = new THREE.Mesh(wGeo, waterMat);
        const wx = origin.x + (wb.bx + 0.5) * blockSize;
        const wy = origin.y + (wb.by + 0.5) * blockSize;
        mesh.position.set(wx - this.anchor.x, wb.height * NATIVE_TO_WORLD - this.anchor.z, -(wy - this.anchor.y));
        this.waterGroup.add(mesh);
      }
    } else if (!isCaveRegion(region)) {
      // Subtle scenic oasis water pond off to the flank of the valley so Water Detail / Reflection are visibly verifiable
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
    this.groundMesh.userData.pick = { kind: "ground" };
    this.group.add(this.groundMesh);
    this.walkables.push(this.groundMesh);

    const wallMat = new THREE.MeshStandardMaterial({
      color: 0x3b3440,
      roughness: 0.92,
      metalness: 0.06,
    });
    const torchGlowMat = new THREE.MeshBasicMaterial({ color: 0xffa642 });

    if (bundle?.rooms && bundle.rooms.length > 0) {
      for (const room of bundle.rooms.slice(0, 64)) {
        const rx = room.x * NATIVE_TO_WORLD - this.anchor.x;
        const ry = room.z * NATIVE_TO_WORLD - this.anchor.z;
        const rz = -(room.y * NATIVE_TO_WORLD - this.anchor.y);
        const slab = new THREE.Mesh(new THREE.BoxGeometry(18, 0.5, 18), this.groundMaterial);
        slab.position.set(rx, ry - 0.25, rz);
        slab.rotation.y = room.yaw;
        slab.receiveShadow = true;
        slab.userData.pick = { kind: "ground" };
        this.caveGroup.add(slab);
        this.walkables.push(slab);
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
    if (this.groundTexture) {
      const aniso = !settings.texture_filtering
        ? 1
        : settings.sharper_ground_textures
          ? Math.min(16, maxAnisotropy)
          : Math.min(4, maxAnisotropy);
      this.groundTexture.anisotropy = aniso;
      this.groundTexture.minFilter = settings.texture_filtering
        ? THREE.LinearMipmapLinearFilter
        : THREE.NearestFilter;
      this.groundTexture.magFilter = settings.texture_filtering
        ? THREE.LinearFilter
        : THREE.NearestFilter;
      this.groundTexture.needsUpdate = true;
    }
    this.waterUniforms.uDetail.value =
      settings.water_detail === "low" ? 0.35 : settings.water_detail === "middle" ? 1.0 : 1.8;
    this.waterUniforms.uReflect.value = settings.water_reflection ? 1.0 : 0.0;
  }

  tick(dt: number, settings: Viewer3dSettings) {
    if (settings.dynamic_animation) {
      this.waterUniforms.uTime.value += dt;
    }
  }

  private clearGeometry() {
    this.walkables.length = 0;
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
