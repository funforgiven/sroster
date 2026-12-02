import * as THREE from "three";
import type { World3dAssetManager } from "./asset-manager";
import { backgroundSightDistance } from "./coordinates";
import type { CaveFog3d, Viewer3dSettings } from "./types";

function createSoftDiscTexture(innerColor: string, midColor: string, size = 128): THREE.CanvasTexture {
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext("2d")!;
  const half = size / 2;
  const grad = ctx.createRadialGradient(half, half, 0, half, half, half);
  grad.addColorStop(0, innerColor);
  grad.addColorStop(0.35, midColor);
  grad.addColorStop(1, "rgba(0,0,0,0)");
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, size, size);
  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  return tex;
}

function createCloudTexture(): THREE.CanvasTexture {
  const canvas = document.createElement("canvas");
  canvas.width = 512;
  canvas.height = 512;
  const ctx = canvas.getContext("2d")!;
  ctx.clearRect(0, 0, 512, 512);
  for (let i = 0; i < 42; i++) {
    const x = ((i * 137.5) % 512);
    const y = ((i * 211.3) % 512);
    const r = 34 + (i % 5) * 18;
    const g = ctx.createRadialGradient(x, y, 2, x, y, r);
    g.addColorStop(0, "rgba(255,255,255,0.22)");
    g.addColorStop(0.55, "rgba(255,255,255,0.09)");
    g.addColorStop(1, "rgba(255,255,255,0)");
    ctx.fillStyle = g;
    ctx.beginPath();
    ctx.arc(x, y, r, 0, Math.PI * 2);
    ctx.fill();
  }
  const tex = new THREE.CanvasTexture(canvas);
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.repeat.set(3, 2);
  tex.colorSpace = THREE.SRGBColorSpace;
  return tex;
}

export class AtmosphereSystem {
  readonly group = new THREE.Group();
  readonly sunLight: THREE.DirectionalLight;
  readonly rimLight: THREE.DirectionalLight;
  readonly caveHeroFill: THREE.PointLight;
  readonly hemiLight: THREE.HemisphereLight;
  readonly ambientLight: THREE.AmbientLight;
  readonly sunDirection = new THREE.Vector3(0.55, 0.72, -0.42).normalize();

  private readonly skyMaterial: THREE.ShaderMaterial;
  private readonly skyMesh: THREE.Mesh;
  private readonly cloudMesh: THREE.Mesh;
  private readonly cloudTexture: THREE.CanvasTexture;
  private nativeCloudTexture: THREE.Texture | null = null;
  private assetManager: World3dAssetManager | null = null;
  private readonly stars: THREE.Points;
  private readonly sunSprite: THREE.Sprite;
  private readonly moonSprite: THREE.Sprite;
  private readonly flareSprites: { sprite: THREE.Sprite; offset: number; scale: number }[] = [];
  private readonly flareTextures: THREE.Texture[] = [];
  private readonly valleyMistMesh: THREE.Mesh;
  private readonly valleyMistMat: THREE.MeshBasicMaterial;
  private caveEnvTarget: THREE.WebGLRenderTarget | null = null;
  private outdoorEnvTarget: THREE.WebGLRenderTarget | null = null;
  private appliedEnvMode: "cave" | "outdoor" | null = null;
  private isCave = false;

  constructor(private readonly scene: THREE.Scene) {
    this.group.name = "atmosphere";
    scene.add(this.group);

    this.hemiLight = new THREE.HemisphereLight(0xcfe8ff, 0x6b5c49, 0.95);
    scene.add(this.hemiLight);

    this.ambientLight = new THREE.AmbientLight(0xdbe8f8, 0.35);
    scene.add(this.ambientLight);

    this.sunLight = new THREE.DirectionalLight(0xfff4df, 1.55);
    this.sunLight.position.set(55, 78, -42);
    this.sunLight.shadow.mapSize.set(2048, 2048);
    this.sunLight.shadow.camera.near = 5;
    this.sunLight.shadow.camera.far = 220;
    const d = 58;
    this.sunLight.shadow.camera.left = -d;
    this.sunLight.shadow.camera.right = d;
    this.sunLight.shadow.camera.top = d;
    this.sunLight.shadow.camera.bottom = -d;
    this.sunLight.shadow.bias = -0.0005;
    scene.add(this.sunLight);
    scene.add(this.sunLight.target);

    this.rimLight = new THREE.DirectionalLight(0x9dc7ff, 0.0);
    this.rimLight.position.set(-40, 28, 36);
    scene.add(this.rimLight);

    // Subtle warm local character fill in large dark cave chambers so Degree-12 armor & faces
    // stay readable away from perimeter wall torches, matching the Silkroad client's dynamic light.
    this.caveHeroFill = new THREE.PointLight(0xffe7c2, 0, 24, 1.15);
    this.caveHeroFill.visible = false;
    scene.add(this.caveHeroFill);

    this.skyMaterial = new THREE.ShaderMaterial({
      side: THREE.BackSide,
      depthWrite: false,
      fog: false,
      uniforms: {
        uTopColor: { value: new THREE.Color(0x2d6cb5) },
        uHorizonColor: { value: new THREE.Color(0xbce0f7) },
        uGroundColor: { value: new THREE.Color(0x8899a6) },
        uSunDir: { value: this.sunDirection.clone() },
        uSunGlow: { value: 1.0 },
      },
      vertexShader: `
        varying vec3 vWorldDir;
        void main() {
          vWorldDir = normalize(position);
          gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
        }
      `,
      fragmentShader: `
        uniform vec3 uTopColor;
        uniform vec3 uHorizonColor;
        uniform vec3 uGroundColor;
        uniform vec3 uSunDir;
        uniform float uSunGlow;
        varying vec3 vWorldDir;
        void main() {
          vec3 dir = normalize(vWorldDir);
          float h = dir.y;
          vec3 sky = h >= 0.0
            ? mix(uHorizonColor, uTopColor, pow(clamp(h, 0.0, 1.0), 0.58))
            : mix(uHorizonColor, uGroundColor, clamp(-h * 3.0, 0.0, 1.0));
          float sunDot = max(dot(dir, normalize(uSunDir)), 0.0);
          sky += vec3(1.0, 0.91, 0.72) * pow(sunDot, 24.0) * 0.45 * uSunGlow;
          sky += vec3(1.0, 0.96, 0.85) * pow(sunDot, 220.0) * 0.9 * uSunGlow;
          gl_FragColor = vec4(sky, 1.0);
        }
      `,
    });
    this.skyMesh = new THREE.Mesh(new THREE.SphereGeometry(520, 28, 18), this.skyMaterial);
    this.group.add(this.skyMesh);

    this.cloudTexture = createCloudTexture();
    const cloudMat = new THREE.MeshBasicMaterial({
      map: this.cloudTexture,
      transparent: true,
      opacity: 0.7,
      depthWrite: false,
      side: THREE.BackSide,
      fog: false,
    });
    this.cloudMesh = new THREE.Mesh(
      new THREE.SphereGeometry(470, 24, 14, 0, Math.PI * 2, 0, Math.PI * 0.52),
      cloudMat,
    );
    this.group.add(this.cloudMesh);

    // Night starfield
    const starCount = 420;
    const starPos = new Float32Array(starCount * 3);
    for (let i = 0; i < starCount; i++) {
      const theta = ((i * 2.399963) % (Math.PI * 2));
      const phi = Math.acos(0.12 + ((i * 0.6180339) % 1) * 0.86);
      const r = 485;
      starPos[i * 3] = r * Math.sin(phi) * Math.cos(theta);
      starPos[i * 3 + 1] = r * Math.cos(phi);
      starPos[i * 3 + 2] = r * Math.sin(phi) * Math.sin(theta);
    }
    const starGeo = new THREE.BufferGeometry();
    starGeo.setAttribute("position", new THREE.BufferAttribute(starPos, 3));
    const starMat = new THREE.PointsMaterial({
      color: 0xeaf4ff,
      size: 2.2,
      transparent: true,
      opacity: 0,
      fog: false,
      depthWrite: false,
    });
    this.stars = new THREE.Points(starGeo, starMat);
    this.group.add(this.stars);

    const sunTex = createSoftDiscTexture("rgba(255,252,232,1)", "rgba(255,220,140,0.45)", 128);
    const moonTex = createSoftDiscTexture("rgba(235,244,255,0.95)", "rgba(165,196,245,0.3)", 128);
    this.flareTextures.push(sunTex, moonTex);

    this.sunSprite = new THREE.Sprite(
      new THREE.SpriteMaterial({ map: sunTex, transparent: true, blending: THREE.AdditiveBlending, depthWrite: false, fog: false }),
    );
    this.sunSprite.scale.set(42, 42, 1);
    this.group.add(this.sunSprite);

    this.moonSprite = new THREE.Sprite(
      new THREE.SpriteMaterial({ map: moonTex, transparent: true, blending: THREE.AdditiveBlending, depthWrite: false, fog: false }),
    );
    this.moonSprite.scale.set(24, 24, 1);
    this.group.add(this.moonSprite);

    const flareSpecs = [
      { inner: "rgba(255,235,175,0.65)", mid: "rgba(255,195,110,0.18)", offset: 0.32, scale: 18 },
      { inner: "rgba(180,230,255,0.45)", mid: "rgba(110,190,255,0.12)", offset: 0.62, scale: 12 },
      { inner: "rgba(255,215,155,0.35)", mid: "rgba(255,170,95,0.10)", offset: 0.88, scale: 22 },
    ];
    for (const spec of flareSpecs) {
      const tex = createSoftDiscTexture(spec.inner, spec.mid, 96);
      this.flareTextures.push(tex);
      const sprite = new THREE.Sprite(
        new THREE.SpriteMaterial({
          map: tex,
          transparent: true,
          opacity: 0,
          blending: THREE.AdditiveBlending,
          depthTest: false,
          depthWrite: false,
          fog: false,
        }),
      );
      sprite.scale.set(spec.scale, spec.scale, 1);
      this.group.add(sprite);
      this.flareSprites.push({ sprite, offset: spec.offset, scale: spec.scale });
    }

    // Subtle valley mist plane that hugs low terrain when "Mist in the valleys" is enabled
    this.valleyMistMat = new THREE.MeshBasicMaterial({
      color: 0xcfe2f2,
      transparent: true,
      opacity: 0,
      depthWrite: false,
    });
    this.valleyMistMesh = new THREE.Mesh(new THREE.PlaneGeometry(680, 680), this.valleyMistMat);
    this.valleyMistMesh.rotation.x = -Math.PI / 2;
    this.valleyMistMesh.position.y = -1.2;
    this.group.add(this.valleyMistMesh);
  }

  /** Generate procedural IBL environment maps so Degree-12 metallic armor gleams golden instead of dark. */
  ensureEnvironment(renderer: THREE.WebGLRenderer | null, isCave: boolean) {
    if (!renderer) return;
    const mode = isCave ? "cave" : "outdoor";
    if (this.appliedEnvMode === mode) return;
    if (!this.caveEnvTarget || !this.outdoorEnvTarget) {
      const pmrem = new THREE.PMREMGenerator(renderer);
      pmrem.compileEquirectangularShader();

      // Warm torchlit bronze-amber cave dome so golden armor reflects rich warm highlights
      const caveEnv = new THREE.Scene();
      const caveDome = new THREE.Mesh(
        new THREE.SphereGeometry(24, 16, 12),
        new THREE.MeshBasicMaterial({ color: 0x6b533b, side: THREE.BackSide }),
      );
      caveEnv.add(caveDome);
      const torchGeo = new THREE.SphereGeometry(3.2, 8, 8);
      const torchPositions: [number, number, number, number][] = [
        [10, 6, 8, 0xffd28a],
        [-10, 7, 7, 0xffc675],
        [7, 5, -10, 0xffe0a8],
        [-8, 6, -9, 0xe8b574],
        [0, 14, 0, 0xc9a882],
      ];
      for (const [x, y, z, hex] of torchPositions) {
        const m = new THREE.Mesh(torchGeo, new THREE.MeshBasicMaterial({ color: hex }));
        m.position.set(x, y, z);
        caveEnv.add(m);
      }
      this.caveEnvTarget = pmrem.fromScene(caveEnv, 0.04);

      // Daylight Silkroad outdoor sky + warm sun + sandy horizon bounce
      const outEnv = new THREE.Scene();
      const outDome = new THREE.Mesh(
        new THREE.SphereGeometry(24, 16, 12),
        new THREE.MeshBasicMaterial({ color: 0x9ec4e8, side: THREE.BackSide }),
      );
      outEnv.add(outDome);
      const groundDisc = new THREE.Mesh(
        new THREE.CircleGeometry(22, 16),
        new THREE.MeshBasicMaterial({ color: 0xb09874, side: THREE.DoubleSide }),
      );
      groundDisc.rotation.x = -Math.PI / 2;
      groundDisc.position.y = -8;
      outEnv.add(groundDisc);
      const sunBall = new THREE.Mesh(
        new THREE.SphereGeometry(4.5, 10, 10),
        new THREE.MeshBasicMaterial({ color: 0xfff5d8 }),
      );
      sunBall.position.set(12, 14, -9);
      outEnv.add(sunBall);
      this.outdoorEnvTarget = pmrem.fromScene(outEnv, 0.03);

      caveDome.geometry.dispose();
      (caveDome.material as THREE.Material).dispose();
      torchGeo.dispose();
      outDome.geometry.dispose();
      (outDome.material as THREE.Material).dispose();
      groundDisc.geometry.dispose();
      (groundDisc.material as THREE.Material).dispose();
      sunBall.geometry.dispose();
      (sunBall.material as THREE.Material).dispose();
      pmrem.dispose();
    }
    this.scene.environment = isCave ? this.caveEnvTarget.texture : this.outdoorEnvTarget.texture;
    this.appliedEnvMode = mode;
  }

  setAssetManager(manager: World3dAssetManager | null) {
    if (this.assetManager === manager) return;
    this.assetManager = manager;
    this.nativeCloudTexture = null;
    const cloudMat = this.cloudMesh.material as THREE.MeshBasicMaterial;
    cloudMat.map = this.cloudTexture;
    cloudMat.needsUpdate = true;
    if (!manager || manager.source === "procedural") return;
    void manager.loadDefaults().then((defs) => {
      if (this.assetManager !== manager) return;
      const sky = defs?.ui?.sky;
      if (sky?.cloud) {
        void manager.loadTexture(sky.cloud, { srgb: true, repeat: true }).then((tex) => {
          if (!tex || this.assetManager !== manager) return;
          tex.repeat.set(3, 2);
          this.nativeCloudTexture = tex;
          cloudMat.map = tex;
          cloudMat.needsUpdate = true;
        });
      }
      if (sky?.glow) {
        void manager.loadTexture(sky.glow, { srgb: true, repeat: false }).then((tex) => {
          if (!tex || this.assetManager !== manager) return;
          const sm = this.sunSprite.material as THREE.SpriteMaterial;
          sm.map = tex;
          sm.needsUpdate = true;
        });
      }
      if (sky?.moon) {
        void manager.loadTexture(sky.moon, { srgb: true, repeat: false }).then((tex) => {
          if (!tex || this.assetManager !== manager) return;
          const mm = this.moonSprite.material as THREE.SpriteMaterial;
          mm.map = tex;
          mm.needsUpdate = true;
        });
      }
    });
  }

  update(
    camera: THREE.Camera,
    focusCenter: THREE.Vector3,
    settings: Viewer3dSettings,
    worldTimeSeconds: number,
    isCave: boolean,
    dt: number,
    caveFog?: CaveFog3d | null,
    hasCaveLights?: boolean,
  ) {
    this.isCave = isCave;
    this.group.position.set(focusCenter.x, 0, focusCenter.z);

    // Day/night solar cycle: fixed warm late-morning when light_follows_clock is Off,
    // full Silkroad 24-hour sun/moon arc when On.
    const dayFraction = settings.light_follows_clock ? ((worldTimeSeconds % 86400) / 86400) : 0.42;
    const sunAngle = (dayFraction - 0.25) * Math.PI * 2;
    const sunElevation = Math.sin(sunAngle);
    const sunAzimuth = Math.cos(sunAngle);

    this.sunDirection.set(sunAzimuth * 0.78, Math.max(-0.35, sunElevation), -0.52).normalize();
    const dayFactor = THREE.MathUtils.clamp((sunElevation + 0.14) / 0.46, 0, 1);
    const twilight = Math.max(0, 1 - Math.abs(sunElevation) * 4.5);

    if (isCave) {
      this.skyMesh.visible = false;
      this.cloudMesh.visible = false;
      this.stars.visible = false;
      this.sunSprite.visible = false;
      this.moonSprite.visible = false;
      for (const f of this.flareSprites) f.sprite.visible = false;

      const fogColor = caveFog?.color
        ? new THREE.Color(caveFog.color[0] * 0.85, caveFog.color[1] * 0.85, caveFog.color[2] * 0.85)
        : new THREE.Color(0x161210);
      this.scene.background = fogColor;
      const sight = backgroundSightDistance(settings.background_sight_range);
      if (caveFog && caveFog.far > 20) {
        const near = Math.max(4, Math.min(sight * 0.25, Math.max(0, caveFog.near) * 0.1));
        const far = Math.min(sight * 1.15, Math.max(near + 24, caveFog.far * 0.1));
        this.scene.fog = new THREE.Fog(fogColor.getHex(), near, far);
      } else {
        this.scene.fog = new THREE.FogExp2(
          fogColor.getHex(),
          settings.mist_in_valleys ? 1.8 / sight : 1.05 / sight,
        );
      }
      const litByTorches = Boolean(hasCaveLights && settings.light_effect);
      this.sunLight.color.setHex(0xffcb88);
      this.sunLight.intensity = litByTorches ? 0.56 : settings.light_effect ? 0.78 : 0.62;
      this.sunLight.position.set(focusCenter.x + 12, focusCenter.y + 34, focusCenter.z + 10);
      this.sunLight.target.position.copy(focusCenter);
      this.hemiLight.color.setHex(litByTorches ? 0x8f7352 : 0x6f5944);
      this.hemiLight.groundColor.setHex(0x231a13);
      this.hemiLight.intensity = litByTorches ? 0.52 : settings.light_effect ? 0.64 : 0.85;
      this.ambientLight.intensity = litByTorches ? 0.26 : settings.light_effect ? 0.30 : 0.65;
      this.rimLight.intensity = settings.finer_character_lighting ? 0.75 : 0.3;
      this.caveHeroFill.visible = settings.light_effect;
      this.caveHeroFill.intensity = settings.light_effect ? (litByTorches ? 2.45 : 2.05) : 0;
      this.caveHeroFill.position.set(focusCenter.x, focusCenter.y + 3.6, focusCenter.z);
      this.valleyMistMat.opacity = settings.mist_in_valleys ? 0.14 : 0;
      this.valleyMistMat.color.copy(fogColor);
      this.valleyMistMesh.position.y = focusCenter.y - 0.8;
    } else {
      this.caveHeroFill.visible = false;
      this.caveHeroFill.intensity = 0;
      this.skyMesh.visible = true;
      this.cloudMesh.visible = true;
      this.stars.visible = dayFactor < 0.7;

      const topDay = new THREE.Color(0x2b6bb8);
      const topNight = new THREE.Color(0x091326);
      const horizonDay = new THREE.Color(0xb9dff7);
      const horizonTwilight = new THREE.Color(0xe69766);
      const horizonNight = new THREE.Color(0x16243d);

      const topColor = topNight.clone().lerp(topDay, dayFactor);
      const horizonColor = horizonNight.clone().lerp(horizonDay, dayFactor).lerp(horizonTwilight, twilight * 0.65);

      this.skyMaterial.uniforms.uTopColor.value.copy(topColor);
      this.skyMaterial.uniforms.uHorizonColor.value.copy(horizonColor);
      this.skyMaterial.uniforms.uGroundColor.value.copy(horizonColor).multiplyScalar(0.72);
      this.skyMaterial.uniforms.uSunDir.value.copy(this.sunDirection);
      this.skyMaterial.uniforms.uSunGlow.value = settings.light_effect ? dayFactor : 0.25;

      this.scene.background = horizonColor;
      const sight = backgroundSightDistance(settings.background_sight_range);
      if (settings.mist_in_valleys) {
        this.scene.fog = new THREE.FogExp2(horizonColor.getHex(), 1.55 / sight);
        this.valleyMistMat.color.copy(horizonColor);
        this.valleyMistMat.opacity = 0.22 * (0.5 + 0.5 * dayFactor);
        this.valleyMistMesh.position.y = focusCenter.y - 1.5;
      } else {
        this.scene.fog = new THREE.Fog(horizonColor.getHex(), sight * 0.42, sight * 1.15);
        this.valleyMistMat.opacity = 0;
      }

      if (settings.dynamic_animation) {
        const activeCloud = this.nativeCloudTexture ?? this.cloudTexture;
        activeCloud.offset.x = (activeCloud.offset.x + dt * 0.004) % 1;
        activeCloud.offset.y = (activeCloud.offset.y + dt * 0.0015) % 1;
      }
      (this.cloudMesh.material as THREE.MeshBasicMaterial).opacity = 0.2 + 0.45 * dayFactor;
      (this.stars.material as THREE.PointsMaterial).opacity = Math.max(0, (1 - dayFactor * 1.6) * 0.85);

      const sunPos = this.sunDirection.clone().multiplyScalar(430);
      this.sunSprite.position.copy(sunPos);
      this.sunSprite.visible = sunElevation > -0.05;

      const moonDir = this.sunDirection.clone().negate();
      this.moonSprite.position.copy(moonDir.multiplyScalar(430));
      this.moonSprite.visible = dayFactor < 0.65 && moonDir.y > 0;

      // Directional sun / moon lighting
      const activeLightDir = sunElevation >= 0 ? this.sunDirection : moonDir.clone().normalize();
      this.sunLight.position.set(
        focusCenter.x + activeLightDir.x * 75,
        focusCenter.y + Math.max(18, activeLightDir.y * 85),
        focusCenter.z + activeLightDir.z * 75,
      );
      this.sunLight.target.position.copy(focusCenter);

      if (settings.light_effect) {
        const sunColor = new THREE.Color(0xfff5e0)
          .lerp(new THREE.Color(0xffa968), twilight * 0.7)
          .lerp(new THREE.Color(0x7ca2dc), 1 - dayFactor);
        this.sunLight.color.copy(sunColor);
        this.sunLight.intensity = 0.45 + 1.25 * dayFactor;
        this.hemiLight.color.copy(horizonColor);
        this.hemiLight.groundColor.setHex(dayFactor > 0.3 ? 0x6f5e48 : 0x1b2230);
        this.hemiLight.intensity = 0.5 + 0.5 * dayFactor;
        this.ambientLight.intensity = 0.25 + 0.15 * dayFactor;
      } else {
        this.sunLight.color.setHex(0xffffff);
        this.sunLight.intensity = 0.6;
        this.hemiLight.intensity = 0.95;
        this.ambientLight.intensity = 0.65;
      }

      // Finer character lighting adds balanced soft fill/rim lighting so actors read clearly without harsh blotches
      this.rimLight.position.set(
        focusCenter.x - activeLightDir.x * 42,
        focusCenter.y + 22,
        focusCenter.z - activeLightDir.z * 42,
      );
      this.rimLight.color.copy(horizonColor);
      this.rimLight.intensity = settings.finer_character_lighting ? 0.62 : 0;

      // Lens flare when looking toward the sun
      const camForward = new THREE.Vector3(0, 0, -1).applyQuaternion(camera.quaternion);
      const facingSun = camForward.dot(this.sunDirection);
      const showFlare = settings.lens_flare && this.sunSprite.visible && facingSun > 0.55;
      for (const f of this.flareSprites) {
        f.sprite.visible = showFlare;
        if (showFlare) {
          const strength = Math.pow((facingSun - 0.55) / 0.45, 1.5) * dayFactor;
          const flarePos = this.sunDirection
            .clone()
            .lerp(camForward, f.offset)
            .normalize()
            .multiplyScalar(320);
          f.sprite.position.copy(flarePos);
          (f.sprite.material as THREE.SpriteMaterial).opacity = Math.min(0.75, strength * 0.8);
        }
      }
    }

    this.sunLight.castShadow = settings.shadow_detail === "detail";
    this.sunLight.shadow.camera.updateProjectionMatrix();
  }

  getCaveState(): boolean {
    return this.isCave;
  }

  dispose() {
    this.skyMesh.geometry.dispose();
    this.skyMaterial.dispose();
    this.cloudMesh.geometry.dispose();
    (this.cloudMesh.material as THREE.Material).dispose();
    this.cloudTexture.dispose();
    this.stars.geometry.dispose();
    (this.stars.material as THREE.Material).dispose();
    this.valleyMistMesh.geometry.dispose();
    this.valleyMistMat.dispose();
    this.caveEnvTarget?.dispose();
    this.outdoorEnvTarget?.dispose();
    this.scene.environment = null;
    for (const tex of this.flareTextures) tex.dispose();
    this.scene.remove(this.group, this.sunLight, this.sunLight.target, this.rimLight, this.caveHeroFill, this.hemiLight, this.ambientLight);
  }
}
